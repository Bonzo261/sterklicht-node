//! Het configbestand `sterklicht-node.toml`.
//!
//! Het bestand staat bij voorkeur op de bootpartitie van de SD-kaart
//! (`/boot/firmware/sterklicht-node.toml`), zodat je het vanaf je pc kunt
//! bewerken. Onbekende onderdelen (zoals `[wifi]` en `[pi_connect]`, die de
//! eerste-start-stap gebruikt) worden hier genegeerd.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Plekken waar de node zoekt, in deze volgorde.
pub const STANDAARD_PADEN: &[&str] = &[
    "/boot/firmware/sterklicht-node.toml",
    "/boot/sterklicht-node.toml",
    "/etc/sterklicht-node.toml",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub node: Node,
    pub artnet: ArtNet,
    pub sacn: Sacn,
    pub web: Web,
    /// Wifi voor de eerste start; het wachtwoord wordt daarna uit het bestand gehaald.
    #[serde(skip_serializing)]
    pub wifi: Wifi,
    pub netwerk: Netwerk,
    pub pi_connect: PiConnect,
    #[serde(rename = "uitgang")]
    pub uitgangen: Vec<Uitgang>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            node: Node::default(),
            artnet: ArtNet::default(),
            sacn: Sacn::default(),
            web: Web::default(),
            wifi: Wifi::default(),
            netwerk: Netwerk::default(),
            pi_connect: PiConnect::default(),
            uitgangen: vec![Uitgang::default()],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Node {
    /// Naam van de node, zoals Sterklicht hem later laat zien.
    pub naam: String,
    /// Wachtwoord voor de webinterface; leeg = geen wachtwoord.
    #[serde(skip_serializing)]
    pub wachtwoord: String,
}

impl Default for Node {
    fn default() -> Self {
        Self { naam: "Sterklicht node".into(), wachtwoord: String::new() }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Wifi {
    /// Landcode voor de wifi-regels, zoals "NL".
    pub land: String,
    pub ssid: String,
    pub wachtwoord: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Netwerk {
    /// Eigen wifi-netwerk maken als de node nergens mee verbonden is.
    pub noodhotspot: bool,
    /// Wachtwoord van de noodhotspot (8 tot 63 tekens).
    pub hotspot_wachtwoord: String,
}

impl Default for Netwerk {
    fn default() -> Self {
        Self { noodhotspot: true, hotspot_wachtwoord: "sterklicht".into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PiConnect {
    /// Pi Connect (met remote shell) aanzetten bij het opstarten.
    pub aan: bool,
    /// Gebruiker waaronder Pi Connect draait; leeg = de eerste gewone gebruiker.
    pub gebruiker: String,
    /// Eenmalige sleutel (rpuak_…) om zonder inloggen te koppelen.
    #[serde(skip_serializing)]
    pub auth_key: String,
}

impl Default for PiConnect {
    fn default() -> Self {
        Self { aan: true, gebruiker: String::new(), auth_key: String::new() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Web {
    /// Poort van de webinterface; 0 = uit.
    pub poort: u16,
}

impl Default for Web {
    fn default() -> Self {
        Self { poort: 80 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ArtNet {
    /// IP-adres om op te luisteren; standaard alle netwerkkaarten. Geldt ook
    /// voor de multicast van sACN.
    pub luister_ip: String,
    /// Na zoveel seconden zonder pakketten telt een bron niet meer mee
    /// (Art-Net schrijft 10 seconden voor).
    pub bron_timeout_sec: f32,
    /// Naam en universes laten instellen vanaf de lichttafel (ArtAddress).
    pub op_afstand_instellen: bool,
}

impl Default for ArtNet {
    fn default() -> Self {
        Self { luister_ip: "0.0.0.0".into(), bron_timeout_sec: 10.0, op_afstand_instellen: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Sacn {
    /// Naast Art-Net ook sACN (E1.31) ontvangen.
    pub aan: bool,
}

impl Default for Sacn {
    fn default() -> Self {
        Self { aan: true }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Adapter {
    /// uDMX (anyma) en klonen, USB-ID 16c0:05dc.
    Udmx,
    /// Martin M-DMX en Obsidian NX-DMX (11be:f0aa, 11be:e1aa), twee aansluitingen.
    Mdmx,
    /// SandBox UMX2 (0547:535a), twee aansluitingen; firmware sbumx2.bix nodig.
    Umx2,
    /// Geen hardware: schrijft af en toe in het logboek wat er uit zou gaan.
    Test,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Merge {
    /// Hoogste waarde per kanaal wint.
    Htp,
    /// Laatst ontvangen bron wint.
    Ltp,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Failsafe {
    /// Laatste stand blijft staan.
    Houden,
    /// Alles naar 0.
    Blackout,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Uitgang {
    pub adapter: Adapter,
    /// USB-poort van de adapter, zoals `1-1.3` (zie `sterklicht-node adapters`).
    /// Leeg = de eerste die gevonden wordt. Nodig zodra er twee adapters zijn.
    pub usb_poort: String,
    /// Alleen M-DMX/NX-DMX: DMX-aansluiting 1 of 2 van het kastje.
    pub aansluiting: u8,
    /// Universe zoals in Sterklicht: 1 = Art-Net 0:0:0 = sACN 1.
    pub universe: u16,
    pub merge: Merge,
    pub failsafe: Failsafe,
    /// Na zoveel seconden zonder signaal gaat de failsafe in.
    pub failsafe_na_sec: f32,
    /// Hoe vaak per seconde de DMX naar de adapter gaat.
    pub verversing_hz: f32,
}

impl Default for Uitgang {
    fn default() -> Self {
        Self {
            adapter: Adapter::Udmx,
            usb_poort: String::new(),
            aansluiting: 1,
            universe: 1,
            merge: Merge::Htp,
            failsafe: Failsafe::Houden,
            failsafe_na_sec: 10.0,
            verversing_hz: 40.0,
        }
    }
}

impl Uitgang {
    /// Art-Net Port-Address (15 bits) bij deze universe.
    pub fn port_address(&self) -> u16 {
        self.universe.saturating_sub(1)
    }
}

#[derive(Debug)]
pub struct ConfigFout(pub String);

impl fmt::Display for ConfigFout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigFout {}

impl Config {
    pub fn parse(tekst: &str) -> Result<Self, ConfigFout> {
        let config: Config = toml::from_str(tekst).map_err(|e| ConfigFout(e.to_string()))?;
        config.controleer()?;
        Ok(config)
    }

    pub fn lees(pad: &Path) -> Result<Self, ConfigFout> {
        let tekst = std::fs::read_to_string(pad)
            .map_err(|e| ConfigFout(format!("{} niet te lezen: {e}", pad.display())))?;
        Self::parse(&tekst).map_err(|e| ConfigFout(format!("fout in {}: {e}", pad.display())))
    }

    /// Zoekt het configbestand op de standaardplekken.
    pub fn zoek() -> Option<PathBuf> {
        STANDAARD_PADEN.iter().map(PathBuf::from).find(|p| p.is_file())
    }

    pub fn controleer(&self) -> Result<(), ConfigFout> {
        if self.node.naam.trim().is_empty() {
            return Err(ConfigFout("de naam van de node is leeg".into()));
        }
        if !(8..=63).contains(&self.netwerk.hotspot_wachtwoord.len()) {
            return Err(ConfigFout("het hotspot-wachtwoord moet 8 t/m 63 tekens zijn".into()));
        }
        if self.node.naam.len() > 63 {
            return Err(ConfigFout("de naam van de node is te lang (hoogstens 63 tekens)".into()));
        }
        if self.uitgangen.is_empty() {
            return Err(ConfigFout("er staat geen [[uitgang]] in".into()));
        }
        for (i, u) in self.uitgangen.iter().enumerate() {
            let nr = i + 1;
            if !(1..=32768).contains(&u.universe) {
                return Err(ConfigFout(format!("uitgang {nr}: universe moet 1 t/m 32768 zijn")));
            }
            if !(1.0..=44.0).contains(&u.verversing_hz) {
                return Err(ConfigFout(format!("uitgang {nr}: verversing_hz moet 1 t/m 44 zijn")));
            }
            if matches!(u.adapter, Adapter::Mdmx | Adapter::Umx2)
                && !(1..=2).contains(&u.aansluiting)
            {
                return Err(ConfigFout(format!("uitgang {nr}: aansluiting moet 1 of 2 zijn")));
            }
            if u.failsafe_na_sec < 0.0 {
                return Err(ConfigFout(format!("uitgang {nr}: failsafe_na_sec kan niet negatief")));
            }
        }
        for (i, a) in self.uitgangen.iter().enumerate() {
            for b in &self.uitgangen[i + 1..] {
                if a.adapter == Adapter::Udmx
                    && b.adapter == Adapter::Udmx
                    && (a.usb_poort.is_empty()
                        || b.usb_poort.is_empty()
                        || crate::uitvoer::zelfde_poort(&a.usb_poort, &b.usb_poort))
                {
                    return Err(ConfigFout(
                        "bij twee uDMX-uitgangen moet elk een eigen usb_poort hebben".into(),
                    ));
                }
                let zelfde_kastje = a.usb_poort.is_empty() && b.usb_poort.is_empty()
                    || crate::uitvoer::zelfde_poort(&a.usb_poort, &b.usb_poort);
                if matches!(a.adapter, Adapter::Mdmx | Adapter::Umx2)
                    && a.adapter == b.adapter
                    && zelfde_kastje
                    && a.aansluiting == b.aansluiting
                {
                    return Err(ConfigFout(format!(
                        "twee uitgangen gebruiken dezelfde aansluiting {} van hetzelfde kastje",
                        a.aansluiting
                    )));
                }
            }
        }
        if self.artnet.luister_ip.parse::<std::net::Ipv4Addr>().is_err() {
            return Err(ConfigFout(format!(
                "luister_ip '{}' is geen IPv4-adres",
                self.artnet.luister_ip
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leeg_bestand_geeft_standaard() {
        let c = Config::parse("").unwrap();
        assert_eq!(c, Config::default());
        assert_eq!(c.uitgangen[0].port_address(), 0);
    }

    #[test]
    fn voorbeeldbestand_klopt() {
        let c = Config::parse(include_str!("../packaging/sterklicht-node.toml")).unwrap();
        assert_eq!(c.uitgangen.len(), 1);
        assert_eq!(c.uitgangen[0].universe, 1);
    }

    #[test]
    fn twee_universes() {
        let c = Config::parse(
            r#"
            [node]
            naam = "Podium"
            [[uitgang]]
            usb_poort = "1-1.2"
            universe = 1
            [[uitgang]]
            usb_poort = "1-1.3"
            universe = 2
            merge = "ltp"
            failsafe = "blackout"
            "#,
        )
        .unwrap();
        assert_eq!(c.node.naam, "Podium");
        assert_eq!(c.uitgangen[1].port_address(), 1);
        assert_eq!(c.uitgangen[1].merge, Merge::Ltp);
        assert_eq!(c.uitgangen[1].failsafe, Failsafe::Blackout);
    }

    #[test]
    fn mdmx_aansluitingen() {
        let mut c = Config::default();
        let mut a = Uitgang { adapter: Adapter::Mdmx, ..Default::default() };
        let mut b = Uitgang { adapter: Adapter::Mdmx, universe: 2, ..Default::default() };
        c.uitgangen = vec![a.clone(), b.clone()];
        assert!(c.controleer().is_err());
        b.aansluiting = 2;
        c.uitgangen = vec![a.clone(), b.clone()];
        assert!(c.controleer().is_ok());
        a.aansluiting = 3;
        c.uitgangen = vec![a, b];
        assert!(c.controleer().is_err());
    }

    #[test]
    fn twee_udmx_zonder_poort_mag_niet() {
        let fout = Config::parse("[[uitgang]]\nuniverse = 1\n[[uitgang]]\nuniverse = 2\n");
        assert!(fout.is_err());
    }

    #[test]
    fn wifi_onderdeel() {
        let c = Config::parse("[wifi]\nland = \"NL\"\nssid = \"x\"\nwachtwoord = \"12345678\"\n")
            .unwrap();
        assert_eq!(c.wifi.ssid, "x");
        assert!(c.netwerk.noodhotspot);
        assert!(Config::parse("[netwerk]\nhotspot_wachtwoord = \"kort\"\n").is_err());
    }

    #[test]
    fn foute_waarde_geeft_fout() {
        assert!(Config::parse("[[uitgang]]\nmerge = \"gemiddeld\"\n").is_err());
        assert!(Config::parse("[[uitgang]]\nuniverse = 0\n").is_err());
    }
}
