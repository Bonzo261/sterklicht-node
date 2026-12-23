//! Instellingen terugschrijven naar `sterklicht-node.toml`.
//!
//! Het bestand wordt bewerkt, niet opnieuw opgebouwd: uitleg en opmaak die
//! erin staan blijven bewaard. Bestaat het nog niet, dan wordt het
//! voorbeeldbestand als basis gebruikt.

use std::io::Write;
use std::path::{Path, PathBuf};

use toml_edit::{value, ArrayOfTables, DocumentMut, Item, Table, Value};

use crate::config::{Adapter, Config, Failsafe, Merge, Uitgang};

const VOORBEELD: &str = include_str!("../packaging/sterklicht-node.toml");

/// Waar een nieuw configbestand komt als er nog geen is.
pub fn standaard_pad() -> PathBuf {
    for map in ["/boot/firmware", "/boot"] {
        if Path::new(map).join("config.txt").is_file() {
            return Path::new(map).join("sterklicht-node.toml");
        }
    }
    PathBuf::from("/etc/sterklicht-node.toml")
}

/// Maakt de nieuwe tekst van het configbestand.
pub fn bewerk(bestaand: Option<&str>, c: &Config) -> Result<String, String> {
    let mut doc: DocumentMut = bestaand
        .unwrap_or(VOORBEELD)
        .parse()
        .map_err(|e| format!("configbestand onleesbaar: {e}"))?;

    let node = tabel(&mut doc, "node");
    zet(node, "naam", c.node.naam.as_str().into());
    if c.node.wachtwoord.is_empty() {
        node.remove("wachtwoord");
    } else {
        zet(node, "wachtwoord", c.node.wachtwoord.as_str().into());
    }

    let artnet = tabel(&mut doc, "artnet");
    zet(artnet, "luister_ip", c.artnet.luister_ip.as_str().into());
    zet(artnet, "bron_timeout_sec", getal(c.artnet.bron_timeout_sec));
    zet(artnet, "op_afstand_instellen", c.artnet.op_afstand_instellen.into());

    let sacn = tabel(&mut doc, "sacn");
    zet(sacn, "aan", c.sacn.aan.into());

    let web = tabel(&mut doc, "web");
    zet(web, "poort", i64::from(c.web.poort).into());

    let netwerk = tabel(&mut doc, "netwerk");
    zet(netwerk, "noodhotspot", c.netwerk.noodhotspot.into());
    zet(netwerk, "hotspot_wachtwoord", c.netwerk.hotspot_wachtwoord.as_str().into());

    let pc = tabel(&mut doc, "pi_connect");
    zet(pc, "aan", c.pi_connect.aan.into());
    zet(pc, "gebruiker", c.pi_connect.gebruiker.as_str().into());

    if !doc.get("uitgang").is_some_and(Item::is_array_of_tables) {
        doc.insert("uitgang", Item::ArrayOfTables(ArrayOfTables::new()));
    }
    let lijst = doc["uitgang"].as_array_of_tables_mut().expect("net gemaakt");
    while lijst.len() > c.uitgangen.len() {
        lijst.remove(lijst.len() - 1);
    }
    while lijst.len() < c.uitgangen.len() {
        lijst.push(Table::new());
    }
    for (t, u) in lijst.iter_mut().zip(&c.uitgangen) {
        zet_uitgang(t, u);
    }
    Ok(doc.to_string())
}

fn zet_uitgang(t: &mut Table, u: &Uitgang) {
    let adapter = match u.adapter {
        Adapter::Udmx => "udmx",
        Adapter::Mdmx => "mdmx",
        Adapter::Umx2 => "umx2",
        Adapter::Test => "test",
    };
    let merge = match u.merge {
        Merge::Htp => "htp",
        Merge::Ltp => "ltp",
    };
    let failsafe = match u.failsafe {
        Failsafe::Houden => "houden",
        Failsafe::Blackout => "blackout",
    };
    zet(t, "adapter", adapter.into());
    zet(t, "usb_poort", u.usb_poort.as_str().into());
    if matches!(u.adapter, Adapter::Mdmx | Adapter::Umx2) {
        zet(t, "aansluiting", i64::from(u.aansluiting).into());
    } else {
        t.remove("aansluiting");
    }
    zet(t, "universe", i64::from(u.universe).into());
    zet(t, "merge", merge.into());
    zet(t, "failsafe", failsafe.into());
    zet(t, "failsafe_na_sec", getal(u.failsafe_na_sec));
    zet(t, "verversing_hz", getal(u.verversing_hz));
}

fn tabel<'a>(doc: &'a mut DocumentMut, naam: &str) -> &'a mut Table {
    if !doc.get(naam).is_some_and(Item::is_table) {
        doc.insert(naam, Item::Table(Table::new()));
    }
    doc[naam].as_table_mut().expect("net gemaakt")
}

/// Hele getallen zonder ".0", zodat het bestand leesbaar blijft.
fn getal(x: f32) -> Value {
    if x.fract() == 0.0 && x.abs() < 1e9 {
        (x as i64).into()
    } else {
        f64::from(x).into()
    }
}

/// Zet een waarde en houdt het commentaar erachter.
fn zet(t: &mut Table, sleutel: &str, mut nieuw: Value) {
    match t.get_mut(sleutel).and_then(Item::as_value_mut) {
        Some(oud) => {
            let decor = oud.decor().clone();
            *nieuw.decor_mut() = decor;
            *oud = nieuw;
        }
        None => {
            t.insert(sleutel, value(nieuw));
        }
    }
}

/// Schrijft het bestand zo veilig mogelijk: eerst een kopie, dan hernoemen.
pub fn schrijf(pad: &Path, c: &Config) -> Result<(), String> {
    let bestaand = std::fs::read_to_string(pad).ok();
    let tekst = bewerk(bestaand.as_deref(), c)?;
    // Controle: wat we schrijven moet weer precies deze instellingen geven.
    let mut terug = Config::parse(&tekst).map_err(|e| format!("interne fout bij opslaan: {e}"))?;
    // [wifi] wordt hier niet aangeraakt; dat beheert de node zelf.
    terug.wifi = c.wifi.clone();
    terug.pi_connect.auth_key = c.pi_connect.auth_key.clone();
    if &terug != c {
        return Err("interne fout bij opslaan: bestand komt niet overeen".into());
    }
    schrijf_tekst(pad, &tekst)
}

fn schrijf_tekst(pad: &Path, tekst: &str) -> Result<(), String> {
    let tijdelijk = pad.with_extension("toml.nieuw");
    let mut f = std::fs::File::create(&tijdelijk)
        .map_err(|e| format!("{} niet te schrijven: {e}", tijdelijk.display()))?;
    f.write_all(tekst.as_bytes()).and_then(|_| f.sync_all()).map_err(|e| e.to_string())?;
    drop(f);
    std::fs::rename(&tijdelijk, pad)
        .map_err(|e| format!("{} niet te vervangen: {e}", pad.display()))
}

/// Maakt het wifi-wachtwoord in het bestand leeg, met een korte uitleg.
pub fn wis_wifi_wachtwoord(pad: &Path) -> Result<(), String> {
    let tekst = std::fs::read_to_string(pad).map_err(|e| e.to_string())?;
    let nieuw = zonder_wifi_wachtwoord(&tekst)?;
    if nieuw != tekst {
        schrijf_tekst(pad, &nieuw)?;
    }
    Ok(())
}

fn zonder_wifi_wachtwoord(tekst: &str) -> Result<String, String> {
    maak_leeg(tekst, "wifi", "wachtwoord", "opgeslagen op de Pi")
}

/// Haalt de (eenmalige) Pi Connect auth key uit het bestand.
pub fn wis_auth_key(pad: &Path) -> Result<(), String> {
    let tekst = std::fs::read_to_string(pad).map_err(|e| e.to_string())?;
    let nieuw = maak_leeg(&tekst, "pi_connect", "auth_key", "gebruikt")?;
    if nieuw != tekst {
        schrijf_tekst(pad, &nieuw)?;
    }
    Ok(())
}

fn maak_leeg(tekst: &str, tabel: &str, sleutel: &str, uitleg: &str) -> Result<String, String> {
    let mut doc: DocumentMut =
        tekst.parse().map_err(|e| format!("configbestand onleesbaar: {e}"))?;
    if let Some(t) = doc.get_mut(tabel).and_then(Item::as_table_mut) {
        if t.get(sleutel).and_then(Item::as_str).is_some_and(|w| !w.is_empty()) {
            let mut leeg = Value::from("");
            leeg.decor_mut().set_suffix(format!("  # {uitleg}"));
            t.insert(sleutel, value(leeg));
        }
    }
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn houdt_uitleg_en_past_waarden_aan() {
        let mut c = Config::parse(VOORBEELD).unwrap();
        c.node.naam = "Podium links".into();
        c.uitgangen[0].universe = 3;
        c.uitgangen[0].failsafe = Failsafe::Blackout;
        let tekst = bewerk(None, &c).unwrap();
        assert!(tekst.contains("# Universe zoals in Sterklicht"));
        assert!(tekst.contains("naam = \"Podium links\""));
        assert!(tekst.contains("universe = 3"));
        assert!(tekst.contains("failsafe_na_sec = 10\n"));
        assert_eq!(Config::parse(&tekst).unwrap(), c);
    }

    #[test]
    fn sacn_uitzetten_in_ouder_bestand() {
        let ouder = "[artnet]\nbron_timeout_sec = 10\n";
        let mut c = Config::parse(ouder).unwrap();
        assert!(c.sacn.aan, "zonder [sacn] staat het aan");
        c.sacn.aan = false;
        assert_eq!(Config::parse(&bewerk(Some(ouder), &c).unwrap()).unwrap(), c);
    }

    #[test]
    fn mdmx_met_twee_aansluitingen() {
        let mut c = Config::parse(VOORBEELD).unwrap();
        c.uitgangen[0].adapter = Adapter::Mdmx;
        let tweede =
            Uitgang { adapter: Adapter::Mdmx, aansluiting: 2, universe: 2, ..Uitgang::default() };
        c.uitgangen.push(tweede);
        let tekst = bewerk(None, &c).unwrap();
        assert!(tekst.contains("adapter = \"mdmx\""));
        assert!(tekst.contains("aansluiting = 2"));
        assert_eq!(Config::parse(&tekst).unwrap(), c);
        c.uitgangen.pop();
        c.uitgangen[0].adapter = Adapter::Udmx;
        let terug = bewerk(Some(&tekst), &c).unwrap();
        assert!(!terug.contains("\naansluiting"));
        assert_eq!(Config::parse(&terug).unwrap(), c);
    }

    #[test]
    fn tweede_uitgang_erbij_en_weer_weg() {
        let mut c = Config::parse(VOORBEELD).unwrap();
        c.uitgangen[0].usb_poort = "1-1.2".into();
        c.uitgangen.push(Uitgang { usb_poort: "1-1.3".into(), universe: 2, ..Uitgang::default() });
        let twee = bewerk(None, &c).unwrap();
        assert_eq!(Config::parse(&twee).unwrap().uitgangen.len(), 2);
        c.uitgangen.pop();
        let een = bewerk(Some(&twee), &c).unwrap();
        assert_eq!(Config::parse(&een).unwrap(), c);
    }

    #[test]
    fn wachtwoord_en_onbekende_onderdelen() {
        let bestaand = "[wifi]\nssid = \"Theater\"\n\n[node]\nnaam = \"x\"\n";
        let mut c = Config::parse(bestaand).unwrap();
        c.node.wachtwoord = "geheim".into();
        let tekst = bewerk(Some(bestaand), &c).unwrap();
        assert!(tekst.contains("ssid = \"Theater\""));
        assert_eq!(Config::parse(&tekst).unwrap().node.wachtwoord, "geheim");
        c.node.wachtwoord.clear();
        let zonder = bewerk(Some(&tekst), &c).unwrap();
        assert!(!zonder.contains("geheim"));
    }

    #[test]
    fn schrijft_bestand() {
        let map = std::env::temp_dir().join(format!("sterklicht-node-test-{}", std::process::id()));
        std::fs::create_dir_all(&map).unwrap();
        let pad = map.join("sterklicht-node.toml");
        let mut c = Config::default();
        c.uitgangen[0].verversing_hz = 30.5;
        schrijf(&pad, &c).unwrap();
        let mut terug = Config::lees(&pad).unwrap();
        assert_eq!(terug.wifi.land, "NL"); // uit het voorbeeldbestand
        terug.wifi = c.wifi.clone();
        assert_eq!(terug, c);
        std::fs::remove_dir_all(&map).unwrap();
    }

    #[test]
    fn wifi_wachtwoord_wissen() {
        let t = "[wifi]\nland = \"NL\"\nssid = \"Theater\"\nwachtwoord = \"geheim123\"\n";
        let n = zonder_wifi_wachtwoord(t).unwrap();
        assert!(n.contains("wachtwoord = \"\"  # opgeslagen op de Pi"));
        assert!(n.contains("ssid = \"Theater\""));
        assert_eq!(zonder_wifi_wachtwoord(&n).unwrap(), n);
    }

    #[test]
    fn wifi_blijft_staan_bij_opslaan() {
        let t = "[wifi]\nssid = \"Theater\"\nwachtwoord = \"geheim123\"\n";
        let mut c = Config::parse(t).unwrap();
        c.node.naam = "Nieuw".into();
        let n = bewerk(Some(t), &c).unwrap();
        assert!(n.contains("wachtwoord = \"geheim123\""));
    }
}
