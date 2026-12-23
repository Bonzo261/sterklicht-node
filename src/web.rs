//! Webinterface: status, kanalen, testen, instellingen en systeem.
//!
//! Kleine HTTP-server zonder async-runtime (tiny_http), zodat hij licht
//! blijft op een Pi Zero W. De pagina vraagt de status een paar keer per
//! seconde op als JSON.

use std::io::Read;
use std::net::{Ipv4Addr, SocketAddr};
use std::process::Command;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Value};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::config::Config;
use crate::universe::{BronId, Toestand, KANALEN};
use crate::{bijwerken, configbestand, netwerk, piconnect, uitvoer, Gedeeld};

const INDEX: &str = include_str!("../static/index.html");
const CSS: &str = include_str!("../static/app.css");
const JS: &str = include_str!("../static/app.js");
const TAAL: &str = include_str!("../static/taal.js");
const LOGO: &[u8] = include_bytes!("../static/logo.png");
const ICOON: &[u8] = include_bytes!("../static/icon.png");
const MAX_BODY: u64 = 64 * 1024;

pub fn start(gedeeld: Arc<Gedeeld>) -> Result<(), String> {
    let adres = SocketAddr::from((Ipv4Addr::UNSPECIFIED, gedeeld.config.web.poort));
    let server = Arc::new(
        Server::http(adres)
            .map_err(|e| format!("webinterface kan niet starten op {adres}: {e}"))?,
    );
    log::info!("webinterface op poort {}", gedeeld.config.web.poort);
    // Twee werkers: één trage vraag (logboek) houdt de rest niet op.
    for i in 0..2 {
        let server = server.clone();
        let gedeeld = gedeeld.clone();
        thread::Builder::new()
            .name(format!("web-{i}"))
            .spawn(move || loop {
                match server.recv() {
                    Ok(verzoek) => behandel(verzoek, &gedeeld),
                    Err(e) => log::warn!("webinterface: {e}"),
                }
            })
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

type Antwoord = Response<std::io::Cursor<Vec<u8>>>;

fn kop(naam: &str, waarde: &str) -> Header {
    Header::from_bytes(naam.as_bytes(), waarde.as_bytes()).expect("geldige kop")
}

fn bestand(data: &[u8], soort: &str) -> Antwoord {
    Response::from_data(data.to_vec())
        .with_header(kop("Content-Type", soort))
        .with_header(kop("Cache-Control", "no-cache"))
}

fn als_json(v: &Value) -> Antwoord {
    Response::from_data(v.to_string().into_bytes())
        .with_header(kop("Content-Type", "application/json"))
        .with_header(kop("Cache-Control", "no-store"))
}

fn fout(code: u16, melding: &str) -> Antwoord {
    als_json(&json!({ "fout": melding })).with_status_code(code)
}

fn behandel(mut verzoek: Request, g: &Gedeeld) {
    if !toegestaan(&verzoek, &g.config.node.wachtwoord) {
        let antwoord = Response::from_string("Wachtwoord nodig / Password required")
            .with_status_code(401)
            .with_header(kop(
                "WWW-Authenticate",
                "Basic realm=\"Sterklicht node\", charset=\"UTF-8\"",
            ));
        let _ = verzoek.respond(antwoord);
        return;
    }
    let pad = verzoek.url().split('?').next().unwrap_or("/").to_string();
    if pad.starts_with("/api/") {
        *g.webverzoek.lock().unwrap() = Some(Instant::now());
    }
    let methode = verzoek.method().clone();
    let mut body = String::new();
    if methode == Method::Post
        && verzoek.as_reader().take(MAX_BODY).read_to_string(&mut body).is_err()
    {
        let _ = verzoek.respond(fout(400, "verzoek onleesbaar"));
        return;
    }
    let mut na_antwoord: Option<fn()> = None;
    let antwoord = match (&methode, pad.as_str()) {
        (Method::Get, "/") => bestand(INDEX.as_bytes(), "text/html; charset=utf-8"),
        (Method::Get, "/app.css") => bestand(CSS.as_bytes(), "text/css; charset=utf-8"),
        (Method::Get, "/app.js") => bestand(JS.as_bytes(), "text/javascript; charset=utf-8"),
        (Method::Get, "/taal.js") => bestand(TAAL.as_bytes(), "text/javascript; charset=utf-8"),
        (Method::Get, "/logo.png") => bestand(LOGO, "image/png"),
        (Method::Get, "/icon.png") => bestand(ICOON, "image/png"),
        (Method::Get, "/api/status") => als_json(&status(g)),
        (Method::Get, "/api/kanalen") => kanalen(g, verzoek.url()),
        (Method::Post, "/api/test") => test(g, &body),
        (Method::Get, "/api/config") => als_json(&config_json(g)),
        (Method::Post, "/api/config") => match bewaar_config(g, &body) {
            Ok(()) => {
                na_antwoord = Some(herstart_node);
                als_json(&json!({ "ok": true }))
            }
            Err(e) => fout(400, &e),
        },
        (Method::Get, "/api/adapters") => adapters(),
        (Method::Get, "/api/netwerk") => netwerk_status(),
        (Method::Get, "/api/netwerk/scan") => match netwerk::scan() {
            Ok(l) => als_json(&json!({ "netwerken": l })),
            Err(e) => fout(500, &e),
        },
        (Method::Post, p) if p.starts_with("/api/netwerk/") => netwerk_actie(g, p, &body),
        (Method::Get, "/api/bijwerken") => match bijwerken::overzicht() {
            Ok(o) => als_json(&json!(o)),
            Err(e) => fout(502, &e),
        },
        (Method::Post, "/api/bijwerken") => match bijwerken::start() {
            Ok(v) => als_json(&json!({ "ok": true, "versie": v })),
            Err(e) => fout(400, &e),
        },
        (Method::Get, "/api/piconnect") => als_json(&json!(piconnect::status(g))),
        (Method::Post, p) if p.starts_with("/api/piconnect/") => piconnect_actie(g, p),
        (Method::Get, "/api/systeem") => als_json(&systeem(g)),
        (Method::Get, "/api/logboek") => logboek(),
        (Method::Get, "/sterklicht-node.toml") => match std::fs::read(&g.config_pad) {
            Ok(data) => bestand(&data, "application/toml; charset=utf-8").with_header(kop(
                "Content-Disposition",
                "attachment; filename=\"sterklicht-node.toml\"",
            )),
            Err(_) => fout(404, "er is nog geen configbestand"),
        },
        (Method::Post, "/api/herstart") => {
            na_antwoord = Some(herstart_node);
            als_json(&json!({ "ok": true }))
        }
        (Method::Post, "/api/herstart-pi") => {
            na_antwoord = Some(herstart_pi);
            als_json(&json!({ "ok": true }))
        }
        _ => fout(404, "niet gevonden"),
    };
    let _ = verzoek.respond(antwoord);
    if let Some(actie) = na_antwoord {
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(400));
            actie();
        });
    }
}

/// De service start opnieuw doordat systemd hem na het stoppen weer opstart.
fn herstart_node() {
    log::info!("herstart op verzoek van de webinterface");
    crate::herstart();
}

fn herstart_pi() {
    log::info!("Pi herstart op verzoek van de webinterface");
    if let Err(e) = Command::new("systemctl").arg("reboot").status() {
        log::error!("herstarten lukt niet: {e}");
    }
}

fn toegestaan(verzoek: &Request, wachtwoord: &str) -> bool {
    if wachtwoord.is_empty() {
        return true;
    }
    verzoek
        .headers()
        .iter()
        .find(|h| h.field.equiv("Authorization"))
        .and_then(|h| h.value.as_str().strip_prefix("Basic ").map(str::to_string))
        .and_then(|b| base64_decode(b.trim()))
        .and_then(|d| String::from_utf8(d).ok())
        .and_then(|d| d.split_once(':').map(|(_, w)| w.to_string()))
        .is_some_and(|w| w == wachtwoord)
}

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let waarde = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let s = s.trim_end_matches('=').as_bytes();
    let mut uit = Vec::with_capacity(s.len() * 3 / 4);
    for blok in s.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in blok.iter().enumerate() {
            n |= waarde(c)? << (18 - 6 * i);
        }
        let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        match blok.len() {
            4 => uit.extend_from_slice(&bytes),
            3 => uit.extend_from_slice(&bytes[..2]),
            2 => uit.push(bytes[0]),
            _ => return None,
        }
    }
    Some(uit)
}

fn artnet_adres(port_address: u16) -> String {
    format!("{}:{}:{}", port_address >> 8, (port_address >> 4) & 0xf, port_address & 0xf)
}

fn bron_sleutel(id: &BronId) -> String {
    match id {
        BronId::ArtNet(ip) => format!("artnet-{ip}"),
        BronId::Sacn(cid) => format!("sacn-{:032x}", u128::from_be_bytes(*cid)),
    }
}

fn status(g: &Gedeeld) -> Value {
    let nu = Instant::now();
    let uitgangen: Vec<Value> = g
        .config
        .uitgangen
        .iter()
        .zip(&g.uitgangen)
        .map(|(cfg, u)| {
            let u = u.lock().unwrap();
            let toestand = match u.toestand(nu) {
                Toestand::Wacht => "wacht",
                Toestand::Ontvangt => "ontvangt",
                Toestand::Houdt => "houdt",
                Toestand::Blackout => "blackout",
            };
            let meetellend: Vec<_> = u.meetellend(nu).iter().map(|b| b.id).collect();
            let bronnen: Vec<Value> = u
                .bronnen
                .iter()
                .map(|b| {
                    json!({
                        "ip": b.ip.to_string(),
                        "protocol": b.id.protocol(),
                        // Uniek per bron: één IP kan Art-Net én sACN sturen.
                        "id": bron_sleutel(&b.id),
                        "naam": b.naam,
                        "prioriteit": b.prioriteit,
                        "telt_mee": meetellend.contains(&b.id),
                        "pakketten": b.pakketten,
                        "gemist": b.gemist,
                        "verkeerde_volgorde": b.verkeerde_volgorde,
                        "geleden_ms": nu.saturating_duration_since(b.laatst).as_millis() as u64,
                    })
                })
                .collect();
            json!({
                "universe": cfg.universe,
                "artnet": artnet_adres(cfg.port_address()),
                "toestand": toestand,
                "test": u.test_actief(nu),
                "merge": cfg.merge,
                "failsafe": cfg.failsafe,
                "adapter": u.adapter,
                "adapter_fout": u.adapter_fout,
                "verzendingen": u.verzendingen,
                "bronnen": bronnen,
            })
        })
        .collect();
    json!({
        "naam": g.config.node.naam,
        "versie": env!("CARGO_PKG_VERSION"),
        "looptijd_s": g.gestart.elapsed().as_secs(),
        "sacn": { "aan": g.config.sacn.aan, "fout": *g.sacn_fout.lock().unwrap() },
        "uitgangen": uitgangen,
    })
}

fn query_getal(url: &str, sleutel: &str) -> Option<usize> {
    url.split_once('?')?
        .1
        .split('&')
        .filter_map(|p| p.split_once('='))
        .find(|(k, _)| *k == sleutel)
        .and_then(|(_, v)| v.parse().ok())
}

fn kanalen(g: &Gedeeld, url: &str) -> Antwoord {
    let i = query_getal(url, "uitgang").unwrap_or(0);
    match g.uitgangen.get(i) {
        Some(u) => {
            let k = u.lock().unwrap().verstuurd;
            als_json(&json!({ "kanalen": k.to_vec() }))
        }
        None => fout(404, "deze uitgang bestaat niet"),
    }
}

#[derive(Deserialize)]
struct TestVerzoek {
    uitgang: usize,
    /// `null` stopt de testmodus.
    kanalen: Option<Vec<u8>>,
}

fn test(g: &Gedeeld, body: &str) -> Antwoord {
    let v: TestVerzoek = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => return fout(400, &format!("verzoek onleesbaar: {e}")),
    };
    let Some(u) = g.uitgangen.get(v.uitgang) else {
        return fout(404, "deze uitgang bestaat niet");
    };
    let kanalen = match v.kanalen {
        None => None,
        Some(k) if k.len() == KANALEN => {
            let mut a = [0u8; KANALEN];
            a.copy_from_slice(&k);
            Some(a)
        }
        Some(_) => return fout(400, "er moeten precies 512 kanalen in"),
    };
    u.lock().unwrap().zet_test(kanalen, Instant::now());
    als_json(&json!({ "ok": true }))
}

fn config_json(g: &Gedeeld) -> Value {
    let mut v = serde_json::to_value(&g.config).unwrap_or(Value::Null);
    v["heeft_wachtwoord"] = json!(!g.config.node.wachtwoord.is_empty());
    v["pad"] = json!(g.config_pad.display().to_string());
    v
}

#[derive(Deserialize)]
struct ConfigVerzoek {
    config: Config,
    /// Weglaten = huidig wachtwoord houden; leeg = wachtwoord weg.
    wachtwoord: Option<String>,
}

fn bewaar_config(g: &Gedeeld, body: &str) -> Result<(), String> {
    let v: ConfigVerzoek =
        serde_json::from_str(body).map_err(|e| format!("instellingen onleesbaar: {e}"))?;
    let mut c = v.config;
    c.node.wachtwoord = v.wachtwoord.unwrap_or_else(|| g.config.node.wachtwoord.clone());
    c.wifi = g.config.wifi.clone();
    c.pi_connect.auth_key = g.config.pi_connect.auth_key.clone();
    c.node.naam = c.node.naam.trim().to_string();
    c.controleer().map_err(|e| e.to_string())?;
    configbestand::schrijf(&g.config_pad, &c)?;
    log::info!("instellingen opgeslagen in {}", g.config_pad.display());
    Ok(())
}

fn netwerk_status() -> Antwoord {
    let aansluitingen = netwerk::aansluitingen();
    let verbindingen = netwerk::verbindingen();
    match (aansluitingen, verbindingen) {
        (Ok(a), Ok(v)) => {
            let hotspot =
                a.iter().any(|x| x.verbinding == netwerk::HOTSPOT && x.toestand == "connected");
            als_json(&json!({ "aansluitingen": a, "verbindingen": v, "hotspot": hotspot }))
        }
        (Err(e), _) | (_, Err(e)) => fout(500, &e),
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct NetwerkVerzoek {
    uuid: String,
    ssid: String,
    wachtwoord: String,
    nu_verbinden: bool,
    adres: String,
    gateway: String,
    dns: String,
    aan: bool,
}

fn netwerk_actie(g: &Gedeeld, pad: &str, body: &str) -> Antwoord {
    let v: NetwerkVerzoek = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => return fout(400, &format!("verzoek onleesbaar: {e}")),
    };
    let resultaat = match pad {
        "/api/netwerk/wifi" => netwerk::wifi_toevoegen(v.ssid.trim(), &v.wachtwoord).map(|uuid| {
            log::info!("netwerk: wifi '{}' toegevoegd via de webinterface", v.ssid.trim());
            if v.nu_verbinden {
                netwerk::verbind_later(uuid);
            }
        }),
        "/api/netwerk/ip" => {
            netwerk::zet_ip(&v.uuid, v.adres.trim(), v.gateway.trim(), v.dns.trim()).map(|()| {
                log::info!("netwerk: IP-instellingen van {} aangepast", v.uuid);
                if v.nu_verbinden {
                    netwerk::verbind_later(v.uuid.clone());
                }
            })
        }
        "/api/netwerk/verbinden" => {
            netwerk::verbind_later(v.uuid.clone());
            Ok(())
        }
        "/api/netwerk/verwijder" => netwerk::verwijder(&v.uuid),
        "/api/netwerk/hotspot" => {
            if v.aan {
                netwerk::start_hotspot(
                    &netwerk::hotspot_naam(&g.config.node.naam),
                    &g.config.netwerk.hotspot_wachtwoord,
                )
            } else {
                netwerk::stop_hotspot()
            }
        }
        _ => return fout(404, "niet gevonden"),
    };
    match resultaat {
        Ok(()) => als_json(&json!({ "ok": true })),
        Err(e) => fout(400, &e),
    }
}

fn piconnect_actie(g: &Gedeeld, pad: &str) -> Antwoord {
    let args: &[&str] = match pad {
        "/api/piconnect/koppelen" => {
            return match piconnect::koppelen(g) {
                Ok(link) => als_json(&json!({ "link": link })),
                Err(e) => fout(400, &e),
            }
        }
        "/api/piconnect/aan" => &["on"],
        "/api/piconnect/uit" => &["off"],
        "/api/piconnect/shell-aan" => &["shell", "on"],
        "/api/piconnect/shell-uit" => &["shell", "off"],
        "/api/piconnect/ontkoppelen" => &["signout"],
        _ => return fout(404, "niet gevonden"),
    };
    match piconnect::actie(g, args) {
        Ok(t) => als_json(&json!({ "ok": true, "uitvoer": t })),
        Err(e) => fout(400, &e),
    }
}

fn adapters() -> Antwoord {
    match uitvoer::zoek_adapters() {
        Ok(lijst) => als_json(&json!({
            "adapters": lijst.iter().map(|a| json!({
                "soort": a.soort,
                "usb_poort": a.usb_poort,
                "naam": format!("{} {}", a.fabrikant, a.product).trim().to_string(),
            })).collect::<Vec<_>>()
        })),
        Err(e) => als_json(&json!({ "adapters": [], "fout": e })),
    }
}

fn lees(pad: &str) -> Option<String> {
    std::fs::read_to_string(pad).ok().map(|s| s.trim_end_matches(['\0', '\n']).to_string())
}

fn systeem(g: &Gedeeld) -> Value {
    let temp = lees("/sys/class/thermal/thermal_zone0/temp")
        .and_then(|t| t.trim().parse::<f64>().ok())
        .map(|t| (t / 100.0).round() / 10.0);
    let belasting =
        lees("/proc/loadavg").map(|l| l.split(' ').take(3).collect::<Vec<_>>().join(" "));
    let meminfo = lees("/proc/meminfo").unwrap_or_default();
    let mem = |sleutel: &str| -> Option<u64> {
        meminfo
            .lines()
            .find(|l| l.starts_with(sleutel))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse().ok())
    };
    let ips: Vec<String> = Command::new("hostname")
        .arg("-I")
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout).split_whitespace().map(str::to_string).collect()
        })
        .unwrap_or_default();
    json!({
        "versie": env!("CARGO_PKG_VERSION"),
        "model": lees("/proc/device-tree/model"),
        "hostnaam": lees("/etc/hostname").map(|h| h.trim().to_string()),
        "ip": ips,
        "temperatuur_c": temp,
        "belasting": belasting,
        "geheugen_mb": mem("MemTotal:").map(|k| k / 1024),
        "geheugen_vrij_mb": mem("MemAvailable:").map(|k| k / 1024),
        "pi_uptime_s": lees("/proc/uptime")
            .and_then(|u| u.split('.').next().and_then(|s| s.parse::<u64>().ok())),
        "node_looptijd_s": g.gestart.elapsed().as_secs(),
        "config_pad": g.config_pad.display().to_string(),
    })
}

fn logboek() -> Antwoord {
    let uit = Command::new("journalctl")
        .args(["-u", "sterklicht-node", "-n", "200", "--no-pager", "-o", "short-iso"])
        .output();
    let tekst = match uit {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
        Ok(o) => String::from_utf8_lossy(&o.stderr).into_owned(),
        Err(e) => format!("journalctl niet beschikbaar: {e}"),
    };
    bestand(tekst.as_bytes(), "text/plain; charset=utf-8")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64() {
        assert_eq!(base64_decode("Ym9ubmU6Z2VoZWlt").unwrap(), b"bonne:geheim");
        assert_eq!(base64_decode("OmE=").unwrap(), b":a");
        assert_eq!(base64_decode("OmFi").unwrap(), b":ab");
        assert!(base64_decode("!!").is_none());
    }

    #[test]
    fn artnet_notatie() {
        assert_eq!(artnet_adres(0), "0:0:0");
        assert_eq!(artnet_adres(1), "0:0:1");
        assert_eq!(artnet_adres(0x0123), "1:2:3");
    }

    #[test]
    fn query() {
        assert_eq!(query_getal("/api/kanalen?uitgang=1", "uitgang"), Some(1));
        assert_eq!(query_getal("/api/kanalen", "uitgang"), None);
    }

    /// De Nederlandse teksten (sleutels) uit een lijst in taal.js.
    fn sleutels(lijst: &str) -> Vec<String> {
        let blok = TAAL.split_once(&format!("const {lijst} = {{")).unwrap().1;
        let blok = blok.split_once("\n};").unwrap().0;
        blok.lines()
            .filter_map(|r| r.strip_prefix("  \"")?.split_once("\":"))
            .map(|(k, _)| k.to_string())
            .collect()
    }

    /// Alles wat `t("…")` gebruikt moet een Engelse vertaling hebben.
    #[test]
    fn teksten_in_app_js_zijn_vertaald() {
        let en = sleutels("EN");
        let mut n = 0;
        for (i, _) in JS.match_indices("t(\"") {
            if JS[..i].ends_with(|c: char| c.is_alphanumeric() || c == '.' || c == '_') {
                continue;
            }
            let tekst = JS[i + 3..].split('"').next().unwrap();
            assert!(en.iter().any(|k| k == tekst), "geen Engels in taal.js voor: {tekst}");
            n += 1;
        }
        assert!(n > 80, "maar {n} teksten gevonden");
    }

    /// Ook de vaste teksten in index.html, behalve namen en losse tekens.
    #[test]
    fn teksten_in_index_html_zijn_vertaald() {
        let en = sleutels("EN");
        let zelfde = ["node", "%", "0–255", "‹ 16", "16 ›", "http://10.42.0.1", ".", "EN"];
        let body = INDEX.split_once("<body>").unwrap().1;
        let mut teksten: Vec<&str> = body
            .split('>')
            .filter_map(|d| d.split('<').next())
            .map(str::trim)
            .filter(|t| !t.is_empty() && *t != "connect.raspberrypi.com")
            .collect();
        teksten.extend(body.split("placeholder=\"").skip(1).filter_map(|d| d.split('"').next()));
        for tekst in teksten {
            assert!(
                zelfde.contains(&tekst) || en.iter().any(|k| k == tekst),
                "geen Engels in taal.js voor: {tekst}"
            );
        }
    }

    /// De foutmeldingen van de instellingen staan ook in de lijst van de node.
    #[test]
    fn meldingen_van_de_node_zijn_vertaald() {
        let en = sleutels("EN_NODE");
        for bron in [
            include_str!("bijwerken.rs"),
            include_str!("config.rs"),
            include_str!("netwerk.rs"),
            include_str!("piconnect.rs"),
        ] {
            let bron = bron.split("#[cfg(test)]").next().unwrap();
            for begin in ["Err(\"", "Err(ConfigFout(\"", "ok_or(\""] {
                for deel in bron.split(begin).skip(1) {
                    let tekst = deel.split('"').next().unwrap();
                    assert!(en.iter().any(|k| k == tekst), "geen Engels in taal.js voor: {tekst}");
                }
            }
        }
    }
}
