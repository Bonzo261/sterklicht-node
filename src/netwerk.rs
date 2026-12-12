//! Netwerk beheren via NetworkManager (`nmcli`), zoals Raspberry Pi OS dat
//! sinds Bookworm gebruikt.
//!
//! - status van wifi en ethernet, met IP-adressen;
//! - wifi zoeken, toevoegen, verbinden en verwijderen;
//! - per verbinding DHCP of een vast IP-adres;
//! - wifi uit het configbestand overnemen bij het opstarten;
//! - een noodhotspot als de node nergens mee verbonden is.

use std::process::Command;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::Gedeeld;

/// Naam van het hotspotprofiel in NetworkManager.
pub const HOTSPOT: &str = "sterklicht-hotspot";

fn nmcli(args: &[&str]) -> Result<String, String> {
    let uit = Command::new("nmcli")
        .args(args)
        .output()
        .map_err(|e| format!("nmcli niet beschikbaar ({e}); is NetworkManager geïnstalleerd?"))?;
    if uit.status.success() {
        Ok(String::from_utf8_lossy(&uit.stdout).into_owned())
    } else {
        let fout = String::from_utf8_lossy(&uit.stderr).trim().to_string();
        Err(fout.strip_prefix("Error: ").unwrap_or(&fout).to_string())
    }
}

/// Splitst een regel uit `nmcli -t`: velden met `:`, waarbij `\:` en `\\`
/// letterlijke tekens zijn.
pub fn velden(regel: &str) -> Vec<String> {
    let mut uit = vec![String::new()];
    let mut tekens = regel.chars();
    while let Some(c) = tekens.next() {
        match c {
            '\\' => {
                if let Some(volgende) = tekens.next() {
                    uit.last_mut().unwrap().push(volgende);
                }
            }
            ':' => uit.push(String::new()),
            _ => uit.last_mut().unwrap().push(c),
        }
    }
    uit
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Aansluiting {
    pub naam: String,
    /// "wifi" of "ethernet".
    pub soort: String,
    /// "connected", "disconnected", "unavailable", …
    pub toestand: String,
    pub verbinding: String,
    pub ip: Vec<String>,
    pub gateway: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Verbinding {
    pub naam: String,
    pub uuid: String,
    /// "wifi" of "ethernet".
    pub soort: String,
    pub actief_op: String,
    pub automatisch: bool,
    pub ssid: String,
    /// "auto" (DHCP), "manual" (vast) of iets anders (zoals "shared" voor de hotspot).
    pub methode: String,
    pub adressen: String,
    pub gateway: String,
    pub dns: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct WifiNetwerk {
    pub ssid: String,
    pub signaal: u8,
    pub beveiliging: String,
    pub in_gebruik: bool,
}

fn soort(nm: &str) -> Option<&'static str> {
    match nm {
        "wifi" | "802-11-wireless" => Some("wifi"),
        "ethernet" | "802-3-ethernet" => Some("ethernet"),
        _ => None,
    }
}

/// Leest `nmcli -t -f DEVICE,TYPE,STATE,CONNECTION device status`.
pub fn lees_apparaten(tekst: &str) -> Vec<Aansluiting> {
    tekst
        .lines()
        .filter_map(|r| {
            let v = velden(r);
            let s = soort(v.get(1)?)?;
            if v[0].starts_with("p2p") {
                return None;
            }
            Some(Aansluiting {
                naam: v[0].clone(),
                soort: s.into(),
                toestand: v.get(2).cloned().unwrap_or_default(),
                verbinding: v.get(3).cloned().unwrap_or_default(),
                ip: Vec::new(),
                gateway: String::new(),
            })
        })
        .collect()
}

/// Leest `nmcli -t -f IP4.ADDRESS,IP4.GATEWAY device show DEV`.
pub fn lees_ip(tekst: &str) -> (Vec<String>, String) {
    let mut ip = Vec::new();
    let mut gateway = String::new();
    for r in tekst.lines() {
        let Some((k, w)) = r.split_once(':') else { continue };
        if k.starts_with("IP4.ADDRESS") && !w.is_empty() {
            ip.push(w.to_string());
        } else if k == "IP4.GATEWAY" && w != "--" {
            gateway = w.to_string();
        }
    }
    (ip, gateway)
}

/// Leest `nmcli -t -f NAME,UUID,TYPE,DEVICE,AUTOCONNECT connection show`.
pub fn lees_verbindingen(tekst: &str) -> Vec<Verbinding> {
    tekst
        .lines()
        .filter_map(|r| {
            let v = velden(r);
            let s = soort(v.get(2)?)?;
            Some(Verbinding {
                naam: v[0].clone(),
                uuid: v.get(1)?.clone(),
                soort: s.into(),
                actief_op: v.get(3).cloned().unwrap_or_default(),
                automatisch: v.get(4).is_some_and(|a| a == "yes"),
                ssid: String::new(),
                methode: String::new(),
                adressen: String::new(),
                gateway: String::new(),
                dns: String::new(),
            })
        })
        .collect()
}

/// Leest `nmcli -t -f ipv4.method,ipv4.addresses,… connection show UUID`.
pub fn lees_instellingen(tekst: &str, v: &mut Verbinding) {
    for r in tekst.lines() {
        let Some((k, w)) = r.split_once(':') else { continue };
        let w = if w == "--" { "" } else { w };
        match k {
            "ipv4.method" => v.methode = w.into(),
            "ipv4.addresses" => v.adressen = w.into(),
            "ipv4.gateway" => v.gateway = w.into(),
            "ipv4.dns" => v.dns = w.into(),
            "802-11-wireless.ssid" => v.ssid = w.into(),
            _ => {}
        }
    }
}

/// Leest `nmcli -t -f IN-USE,SSID,SIGNAL,SECURITY device wifi list`; per
/// netwerknaam alleen het sterkste signaal, sterkste bovenaan.
pub fn lees_scan(tekst: &str) -> Vec<WifiNetwerk> {
    let mut lijst: Vec<WifiNetwerk> = Vec::new();
    for r in tekst.lines() {
        let v = velden(r);
        if v.len() < 4 || v[1].is_empty() {
            continue;
        }
        let n = WifiNetwerk {
            ssid: v[1].clone(),
            signaal: v[2].parse().unwrap_or(0),
            beveiliging: if v[3] == "--" { String::new() } else { v[3].clone() },
            in_gebruik: v[0] == "*",
        };
        match lijst.iter_mut().find(|b| b.ssid == n.ssid) {
            Some(b) => {
                b.in_gebruik |= n.in_gebruik;
                if n.signaal > b.signaal {
                    b.signaal = n.signaal;
                    b.beveiliging = n.beveiliging;
                }
            }
            None => lijst.push(n),
        }
    }
    lijst.sort_by_key(|n| std::cmp::Reverse(n.signaal));
    lijst
}

pub fn aansluitingen() -> Result<Vec<Aansluiting>, String> {
    let mut lijst =
        lees_apparaten(&nmcli(&["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device", "status"])?);
    for a in &mut lijst {
        if let Ok(t) = nmcli(&["-t", "-f", "IP4.ADDRESS,IP4.GATEWAY", "device", "show", &a.naam]) {
            (a.ip, a.gateway) = lees_ip(&t);
        }
    }
    Ok(lijst)
}

pub fn verbindingen() -> Result<Vec<Verbinding>, String> {
    let mut lijst = lees_verbindingen(&nmcli(&[
        "-t",
        "-f",
        "NAME,UUID,TYPE,DEVICE,AUTOCONNECT",
        "connection",
        "show",
    ])?);
    for v in &mut lijst {
        let velden = if v.soort == "wifi" {
            "ipv4.method,ipv4.addresses,ipv4.gateway,ipv4.dns,802-11-wireless.ssid"
        } else {
            "ipv4.method,ipv4.addresses,ipv4.gateway,ipv4.dns"
        };
        if let Ok(t) = nmcli(&["-t", "-f", velden, "connection", "show", &v.uuid]) {
            lees_instellingen(&t, v);
        }
    }
    Ok(lijst)
}

pub fn scan() -> Result<Vec<WifiNetwerk>, String> {
    let t = nmcli(&[
        "-t",
        "-f",
        "IN-USE,SSID,SIGNAL,SECURITY",
        "device",
        "wifi",
        "list",
        "--rescan",
        "yes",
    ])
    .or_else(|_| nmcli(&["-t", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "device", "wifi", "list"]))?;
    Ok(lees_scan(&t))
}

fn wifi_apparaat() -> Option<String> {
    aansluitingen().ok()?.into_iter().find(|a| a.soort == "wifi").map(|a| a.naam)
}

fn uuid_van_ssid(ssid: &str) -> Option<String> {
    verbindingen().ok()?.into_iter().find(|v| v.soort == "wifi" && v.ssid == ssid).map(|v| v.uuid)
}

/// Voegt een wifi-netwerk toe (of werkt het bij) en geeft de UUID terug.
pub fn wifi_toevoegen(ssid: &str, wachtwoord: &str) -> Result<String, String> {
    if ssid.is_empty() || ssid.len() > 32 {
        return Err("de netwerknaam moet 1 t/m 32 tekens zijn".into());
    }
    if !wachtwoord.is_empty() && !(8..=63).contains(&wachtwoord.len()) {
        return Err("een wifi-wachtwoord is 8 t/m 63 tekens".into());
    }
    // Het oude profiel pas weghalen als het nieuwe er staat: mislukt het
    // toevoegen, dan blijft het netwerk bekend.
    let oud = uuid_van_ssid(ssid);
    let ifname = wifi_apparaat().unwrap_or_else(|| "wlan0".into());
    let mut args = vec![
        "connection",
        "add",
        "type",
        "wifi",
        "ifname",
        &ifname,
        "con-name",
        ssid,
        "ssid",
        ssid,
        "connection.autoconnect",
        "yes",
    ];
    if !wachtwoord.is_empty() {
        args.extend(["wifi-sec.key-mgmt", "wpa-psk", "wifi-sec.psk", wachtwoord]);
    }
    let uit = nmcli(&args)?;
    let nieuw = uuid_uit_melding(&uit)
        .or_else(|| uuid_van_ssid(ssid))
        .ok_or_else(|| "netwerk toegevoegd, maar niet teruggevonden".to_string())?;
    if let Some(oud) = oud.filter(|o| *o != nieuw) {
        let _ = nmcli(&["connection", "delete", "uuid", &oud]);
    }
    Ok(nieuw)
}

/// "Connection 'Theater' (6b0d…) successfully added." → de UUID.
fn uuid_uit_melding(tekst: &str) -> Option<String> {
    let begin = tekst.rfind('(')? + 1;
    let eind = begin + tekst[begin..].find(')')?;
    let uuid = &tekst[begin..eind];
    (uuid.len() == 36 && uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
        .then(|| uuid.to_string())
}

/// Zet een verbinding aan. Op de achtergrond, omdat de webinterface zelf
/// over deze verbinding kan lopen.
pub fn verbind_later(uuid: String) {
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(800));
        match nmcli(&["connection", "up", "uuid", &uuid]) {
            Ok(_) => log::info!("netwerk: verbinding {uuid} actief"),
            Err(e) => log::warn!("netwerk: verbinden mislukt: {e}"),
        }
    });
}

pub fn verwijder(uuid: &str) -> Result<(), String> {
    nmcli(&["connection", "delete", "uuid", uuid]).map(|_| ())
}

/// DHCP (`adres` leeg) of een vast adres zoals `2.0.0.10/8`.
pub fn zet_ip(uuid: &str, adres: &str, gateway: &str, dns: &str) -> Result<(), String> {
    if adres.is_empty() {
        nmcli(&[
            "connection",
            "modify",
            "uuid",
            uuid,
            "ipv4.method",
            "auto",
            "ipv4.addresses",
            "",
            "ipv4.gateway",
            "",
            "ipv4.dns",
            "",
        ])?;
    } else {
        controleer_adres(adres)?;
        if !gateway.is_empty() && gateway.parse::<std::net::Ipv4Addr>().is_err() {
            return Err(format!("gateway '{gateway}' is geen IPv4-adres"));
        }
        let dns = dns.replace(' ', ",");
        nmcli(&[
            "connection",
            "modify",
            "uuid",
            uuid,
            "ipv4.method",
            "manual",
            "ipv4.addresses",
            adres,
            "ipv4.gateway",
            gateway,
            "ipv4.dns",
            &dns,
        ])?;
    }
    Ok(())
}

/// `2.0.0.10/8`: IPv4-adres met netmasker-lengte.
pub fn controleer_adres(adres: &str) -> Result<(), String> {
    let (ip, lengte) =
        adres.split_once('/').ok_or("schrijf het adres als IP/lengte, bijvoorbeeld 2.0.0.10/8")?;
    ip.parse::<std::net::Ipv4Addr>().map_err(|_| format!("'{ip}' is geen IPv4-adres"))?;
    match lengte.parse::<u8>() {
        Ok(1..=32) => Ok(()),
        _ => Err(format!("'/{lengte}' is geen geldige netmasker-lengte (1-32)")),
    }
}

/// Netwerknaam van de hotspot: de naam van de node.
pub fn hotspot_naam(node_naam: &str) -> String {
    let naam: String = node_naam.chars().filter(|c| !c.is_control()).collect();
    let mut naam = naam.trim().to_string();
    while naam.len() > 32 {
        naam.pop();
    }
    if naam.is_empty() {
        "Sterklicht node".into()
    } else {
        naam
    }
}

pub fn start_hotspot(ssid: &str, wachtwoord: &str) -> Result<(), String> {
    let ifname = wifi_apparaat().ok_or("deze Pi heeft geen wifi")?;
    nmcli(&[
        "device", "wifi", "hotspot", "ifname", &ifname, "con-name", HOTSPOT, "ssid", ssid,
        "password", wachtwoord,
    ])?;
    // Nooit vanzelf opstarten: na een herstart gaat het eigen wifi voor.
    // PMF uit: met de wifi-chip van de Pi kunnen veel telefoons anders niet
    // verbinden met de hotspot.
    nmcli(&[
        "connection",
        "modify",
        HOTSPOT,
        "connection.autoconnect",
        "no",
        "802-11-wireless-security.pmf",
        "disable",
    ])?;
    nmcli(&["connection", "up", HOTSPOT]).map(|_| ())
}

/// Probeert de bekende netwerken één voor één actief. NetworkManager geeft
/// het na een paar mislukte pogingen zelf op (tot een herstart), dus hierop
/// wachten is niet genoeg.
fn probeer_bekende() -> bool {
    let Ok(lijst) = verbindingen() else { return false };
    for v in lijst.iter().filter(|v| v.naam != HOTSPOT && v.automatisch && v.methode != "shared") {
        log::info!("netwerk: probeer '{}'", v.naam);
        match nmcli(&["--wait", "30", "connection", "up", "uuid", &v.uuid]) {
            Ok(_) => {
                log::info!("netwerk: weer verbonden via '{}'", v.naam);
                return true;
            }
            Err(e) => log::info!("netwerk: '{}' lukt niet: {e}", v.naam),
        }
    }
    false
}

pub fn stop_hotspot() -> Result<(), String> {
    nmcli(&["connection", "down", HOTSPOT]).map(|_| ())
}

/// Is er een echte netwerkverbinding (niet de hotspot)?
fn verbonden(lijst: &[Aansluiting]) -> bool {
    lijst.iter().any(|a| a.toestand == "connected" && a.verbinding != HOTSPOT)
}

/// Neemt `[wifi]` uit het configbestand over in NetworkManager, als dat
/// netwerk er nog niet is. Daarna wordt het wachtwoord in het bestand
/// leeggemaakt: het staat dan veilig op de Pi.
pub fn wifi_uit_config(g: &Gedeeld) {
    let w = &g.config.wifi;
    if !w.land.is_empty() {
        zet_land(&w.land);
    }
    if w.ssid.is_empty() {
        return;
    }
    // Zonder wachtwoord niets doen: dat is meestal een eerder overgenomen
    // netwerk waarvan het wachtwoord al uit het bestand is gehaald.
    if w.wachtwoord.is_empty() {
        return;
    }
    if let Some(uuid) = uuid_van_ssid(&w.ssid) {
        // Bekend netwerk met een (nieuw) wachtwoord in het bestand: alleen het
        // wachtwoord bijwerken, het profiel blijft staan.
        match nmcli(&[
            "connection",
            "modify",
            "uuid",
            &uuid,
            "wifi-sec.key-mgmt",
            "wpa-psk",
            "wifi-sec.psk",
            &w.wachtwoord,
        ]) {
            Ok(_) => {
                log::info!("netwerk: wachtwoord van '{}' uit het configbestand bijgewerkt", w.ssid)
            }
            Err(e) => log::warn!("netwerk: wachtwoord van '{}' bijwerken mislukt: {e}", w.ssid),
        }
    } else {
        match wifi_toevoegen(&w.ssid, &w.wachtwoord) {
            Ok(_) => log::info!("netwerk: wifi '{}' uit het configbestand toegevoegd", w.ssid),
            Err(e) => {
                log::warn!("netwerk: wifi '{}' toevoegen mislukt: {e}", w.ssid);
                return;
            }
        }
    }
    if let Err(e) = crate::configbestand::wis_wifi_wachtwoord(&g.config_pad) {
        log::warn!("wifi-wachtwoord niet uit het configbestand te halen: {e}");
    }
}

fn zet_land(land: &str) {
    let land = land.trim().to_uppercase();
    if land.len() != 2 || !land.chars().all(|c| c.is_ascii_alphabetic()) {
        log::warn!("netwerk: land '{land}' is geen landcode zoals NL");
        return;
    }
    let huidig = Command::new("raspi-config")
        .args(["nonint", "get_wifi_country"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    if huidig.as_deref() == Some(land.as_str()) {
        return;
    }
    match Command::new("raspi-config").args(["nonint", "do_wifi_country", &land]).status() {
        Ok(s) if s.success() => log::info!("netwerk: wifi-land ingesteld op {land}"),
        _ => {
            let _ = Command::new("iw").args(["reg", "set", &land]).status();
        }
    }
}

/// Houdt de verbinding in de gaten en zet de noodhotspot aan als de node
/// anderhalve minuut nergens mee verbonden is. Staat de hotspot aan en wordt
/// hij een paar minuten niet gebruikt, dan probeert de node de bekende
/// netwerken opnieuw.
pub fn start_wachter(g: Arc<Gedeeld>) {
    if !g.config.netwerk.noodhotspot {
        return;
    }
    thread::Builder::new()
        .name("netwerk".into())
        .spawn(move || {
            let mut los_sinds: Option<Instant> = None;
            let mut hotspot_sinds: Option<Instant> = None;
            loop {
                thread::sleep(Duration::from_secs(10));
                let Ok(lijst) = aansluitingen() else { continue };
                let nu = Instant::now();
                let hotspot = lijst.iter().any(|a| a.verbinding == HOTSPOT && a.toestand == "connected");
                if verbonden(&lijst) {
                    los_sinds = None;
                    if hotspot {
                        log::info!("netwerk: verbonden, noodhotspot uit");
                        let _ = stop_hotspot();
                    }
                    hotspot_sinds = None;
                    continue;
                }
                if hotspot {
                    let sinds = *hotspot_sinds.get_or_insert(nu);
                    let in_gebruik = g.laatste_webverzoek().is_some_and(|t| nu.duration_since(t) < Duration::from_secs(120));
                    if nu.duration_since(sinds) > Duration::from_secs(300) && !in_gebruik {
                        log::info!("netwerk: noodhotspot even uit om bekende netwerken te proberen");
                        let _ = stop_hotspot();
                        thread::sleep(Duration::from_secs(5));
                        probeer_bekende();
                        hotspot_sinds = None;
                        // Lukt het niet, dan gaat de hotspot meteen weer aan.
                        los_sinds = Instant::now().checked_sub(Duration::from_secs(90));
                    }
                    continue;
                }
                let sinds = *los_sinds.get_or_insert(nu);
                if nu.duration_since(sinds) >= Duration::from_secs(45)
                    && nu.duration_since(sinds) < Duration::from_secs(55)
                {
                    // Halverwege zelf een duwtje geven, voor als NetworkManager opgaf.
                    if probeer_bekende() {
                        los_sinds = None;
                        continue;
                    }
                }
                if nu.duration_since(sinds) >= Duration::from_secs(90) {
                    let ssid = hotspot_naam(&g.config.node.naam);
                    match start_hotspot(&ssid, &g.config.netwerk.hotspot_wachtwoord) {
                        Ok(()) => {
                            log::warn!("netwerk: geen verbinding, noodhotspot '{ssid}' aan (http://10.42.0.1)");
                            hotspot_sinds = Some(nu);
                        }
                        Err(e) => log::warn!("netwerk: noodhotspot starten mislukt: {e}"),
                    }
                    los_sinds = None;
                }
            }
        })
        .expect("netwerkwachter starten");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn velden_met_escapes() {
        assert_eq!(velden(r"a:b\:c:d\\e"), vec!["a", "b:c", r"d\e"]);
        assert_eq!(velden("x::"), vec!["x", "", ""]);
    }

    #[test]
    fn apparaten() {
        let t = "wlan0:wifi:connected:Thuis\neth0:ethernet:unavailable:\nlo:loopback:connected (externally):lo\np2p-dev-wlan0:wifi-p2p:disconnected:\n";
        let l = lees_apparaten(t);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].naam, "wlan0");
        assert_eq!(l[0].verbinding, "Thuis");
        assert_eq!(l[1].soort, "ethernet");
    }

    #[test]
    fn ip_adressen() {
        let t = "IP4.ADDRESS[1]:10.0.0.97/24\nIP4.ADDRESS[2]:2.0.0.10/8\nIP4.GATEWAY:10.0.0.1\n";
        let (ip, gw) = lees_ip(t);
        assert_eq!(ip, vec!["10.0.0.97/24", "2.0.0.10/8"]);
        assert_eq!(gw, "10.0.0.1");
        assert_eq!(lees_ip("IP4.GATEWAY:--\n").1, "");
    }

    #[test]
    fn verbindingen_en_instellingen() {
        let t = "preconfigured:1111-2222:802-11-wireless:wlan0:yes\nWired connection 1:3333:802-3-ethernet::yes\nlo:4444:loopback:lo:no\n";
        let mut l = lees_verbindingen(t);
        assert_eq!(l.len(), 2);
        assert!(l[0].automatisch);
        assert_eq!(l[0].actief_op, "wlan0");
        lees_instellingen(
            "ipv4.method:manual\nipv4.addresses:2.0.0.10/8\nipv4.gateway:--\nipv4.dns:\n802-11-wireless.ssid:Theater\n",
            &mut l[0],
        );
        assert_eq!(l[0].methode, "manual");
        assert_eq!(l[0].adressen, "2.0.0.10/8");
        assert_eq!(l[0].gateway, "");
        assert_eq!(l[0].ssid, "Theater");
    }

    #[test]
    fn scan_ontdubbelt_en_sorteert() {
        let t = " :Theater:40:WPA2\n*:Thuis:70:WPA2\n :Theater:80:WPA2 WPA3\n ::30:WPA2\n :Gast:20:--\n";
        let l = lees_scan(t);
        assert_eq!(
            l.iter().map(|n| n.ssid.as_str()).collect::<Vec<_>>(),
            ["Theater", "Thuis", "Gast"]
        );
        assert_eq!(l[0].signaal, 80);
        assert!(l[1].in_gebruik);
        assert_eq!(l[2].beveiliging, "");
    }

    #[test]
    fn adres_controle() {
        assert!(controleer_adres("2.0.0.10/8").is_ok());
        assert!(controleer_adres("2.0.0.10").is_err());
        assert!(controleer_adres("2.0.0.300/8").is_err());
        assert!(controleer_adres("2.0.0.10/33").is_err());
    }

    #[test]
    fn uuid_uit_nmcli_melding() {
        let m = "Connection 'Theater' (6b0d3a5e-1f2c-4a7b-9e0d-123456789abc) successfully added.\n";
        assert_eq!(uuid_uit_melding(m).as_deref(), Some("6b0d3a5e-1f2c-4a7b-9e0d-123456789abc"));
        assert_eq!(uuid_uit_melding("ok"), None);
    }

    #[test]
    fn hotspotnaam() {
        assert_eq!(hotspot_naam("  Podium links "), "Podium links");
        assert_eq!(hotspot_naam(""), "Sterklicht node");
        assert_eq!(hotspot_naam(&"x".repeat(40)).len(), 32);
    }
}
