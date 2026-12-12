//! Raspberry Pi Connect: op afstand bij de Pi (remote shell), ook buiten het
//! eigen netwerk.
//!
//! `rpi-connect` draait als gewone gebruiker (niet als root), als systemd-
//! gebruikersservice. De node draait als root en roept het daarom aan via
//! `runuser` als de gebruiker uit de config, of de eerste gewone gebruiker.
//! Met "linger" blijft de client draaien zonder dat iemand ingelogd is.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::Gedeeld;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gebruiker {
    pub naam: String,
    pub uid: u32,
    pub gid: u32,
    pub thuis: PathBuf,
}

/// Leest `/etc/passwd` en kiest `gewenst`, of de eerste gewone gebruiker
/// (UID 1000 of hoger, met een map in /home).
pub fn kies_gebruiker(passwd: &str, gewenst: &str) -> Option<Gebruiker> {
    passwd
        .lines()
        .filter_map(|r| {
            let v: Vec<&str> = r.split(':').collect();
            if v.len() < 7 {
                return None;
            }
            Some(Gebruiker {
                naam: v[0].to_string(),
                uid: v[2].parse().ok()?,
                gid: v[3].parse().ok()?,
                thuis: PathBuf::from(v[5]),
            })
        })
        .find(|g| {
            if gewenst.is_empty() {
                (1000..60000).contains(&g.uid) && g.thuis.starts_with("/home")
            } else {
                g.naam == gewenst
            }
        })
}

fn gebruiker(g: &Gedeeld) -> Result<Gebruiker, String> {
    let passwd = std::fs::read_to_string("/etc/passwd").map_err(|e| e.to_string())?;
    let gewenst = g.config.pi_connect.gebruiker.trim();
    kies_gebruiker(&passwd, gewenst).ok_or_else(|| {
        if gewenst.is_empty() {
            "geen gewone gebruiker gevonden op deze Pi".into()
        } else {
            format!("gebruiker '{gewenst}' bestaat niet op deze Pi")
        }
    })
}

fn als_gebruiker(gb: &Gebruiker, args: &[&str]) -> Command {
    let mut c = Command::new("runuser");
    c.args(["-u", &gb.naam, "--", "rpi-connect"])
        .args(args)
        .env("HOME", &gb.thuis)
        .env("XDG_RUNTIME_DIR", format!("/run/user/{}", gb.uid))
        .env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path=/run/user/{}/bus", gb.uid))
        .current_dir(&gb.thuis);
    c
}

fn rpi_connect(gb: &Gebruiker, args: &[&str]) -> Result<String, String> {
    let uit = als_gebruiker(gb, args)
        .output()
        .map_err(|e| format!("rpi-connect niet te starten: {e}"))?;
    let tekst =
        format!("{}{}", String::from_utf8_lossy(&uit.stdout), String::from_utf8_lossy(&uit.stderr))
            .trim()
            .to_string();
    if uit.status.success() {
        Ok(tekst)
    } else {
        Err(if tekst.is_empty() { "rpi-connect gaf een fout".into() } else { tekst })
    }
}

pub fn geinstalleerd() -> bool {
    let pad = std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into());
    pad.split(':').any(|map| std::path::Path::new(map).join("rpi-connect").is_file())
}

/// Zorgt dat de gebruikersservices ook draaien zonder ingelogde gebruiker.
fn zet_linger(gb: &Gebruiker) {
    if std::path::Path::new("/var/lib/systemd/linger").join(&gb.naam).exists() {
        return;
    }
    match Command::new("loginctl").args(["enable-linger", &gb.naam]).status() {
        Ok(s) if s.success() => {
            log::info!("Pi Connect: linger aan voor {}", gb.naam);
            // Even wachten tot de gebruikersservices draaien.
            thread::sleep(Duration::from_secs(3));
        }
        _ => log::warn!("Pi Connect: 'loginctl enable-linger {}' lukt niet", gb.naam),
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Status {
    pub geinstalleerd: bool,
    pub gebruiker: String,
    pub ingelogd: Option<bool>,
    /// De regels van `rpi-connect status`, als (sleutel, waarde).
    pub regels: Vec<(String, String)>,
    pub fout: Option<String>,
    /// Inloglink die nu openstaat, als het koppelen bezig is.
    pub inloglink: Option<String>,
}

/// Leest `rpi-connect status`: regels als "Signed in: yes".
pub fn lees_status(tekst: &str) -> Vec<(String, String)> {
    tekst
        .lines()
        .filter_map(|r| r.split_once(':'))
        .map(|(k, w)| (k.trim().to_string(), w.trim().to_string()))
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

/// Haalt de inloglink uit de uitvoer van `rpi-connect signin`.
pub fn zoek_link(regel: &str) -> Option<String> {
    let begin = regel.find("https://")?;
    let link: String = regel[begin..].chars().take_while(|c| !c.is_whitespace()).collect();
    Some(link.trim_end_matches(['.', ',', ')']).to_string())
}

/// Inloglink van een lopende `rpi-connect signin`, met het moment van starten.
static INLOGGEN: Mutex<Option<(String, Instant)>> = Mutex::new(None);
const INLOG_GELDIG: Duration = Duration::from_secs(600);

pub fn status(g: &Gedeeld) -> Status {
    let mut s = Status { geinstalleerd: geinstalleerd(), ..Status::default() };
    if !s.geinstalleerd {
        s.fout =
            Some("rpi-connect is niet geïnstalleerd (sudo apt install rpi-connect-lite)".into());
        return s;
    }
    let gb = match gebruiker(g) {
        Ok(gb) => gb,
        Err(e) => {
            s.fout = Some(e);
            return s;
        }
    };
    s.gebruiker = gb.naam.clone();
    match rpi_connect(&gb, &["status"]) {
        Ok(t) => {
            s.regels = lees_status(&t);
            s.ingelogd = s
                .regels
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("Signed in"))
                .map(|(_, w)| w.to_lowercase().starts_with("yes"));
        }
        Err(e) => s.fout = Some(e),
    }
    let mut inloggen = INLOGGEN.lock().unwrap();
    if s.ingelogd == Some(true) {
        *inloggen = None;
    }
    s.inloglink =
        inloggen.as_ref().filter(|(_, t)| t.elapsed() < INLOG_GELDIG).map(|(l, _)| l.clone());
    s
}

/// Start `rpi-connect signin` en geeft de inloglink terug. Het proces blijft
/// op de achtergrond wachten tot iemand de link opent en bevestigt.
pub fn koppelen(g: &Gedeeld) -> Result<String, String> {
    if let Some((link, t)) = INLOGGEN.lock().unwrap().as_ref() {
        if t.elapsed() < INLOG_GELDIG {
            return Ok(link.clone());
        }
    }
    let gb = gebruiker(g)?;
    zet_linger(&gb);
    let _ = rpi_connect(&gb, &["on"]);
    let mut kind = als_gebruiker(&gb, &["signin"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("rpi-connect signin niet te starten: {e}"))?;
    let stdout = kind.stdout.take().ok_or("geen uitvoer van rpi-connect")?;
    let stderr = kind.stderr.take().ok_or("geen uitvoer van rpi-connect")?;
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    for bron in [Box::new(stdout) as Box<dyn std::io::Read + Send>, Box::new(stderr)] {
        let tx = tx.clone();
        thread::spawn(move || {
            for regel in BufReader::new(bron).lines().map_while(Result::ok) {
                log::info!("Pi Connect: {regel}");
                let _ = tx.send(regel);
            }
        });
    }
    drop(tx);
    let einde = Instant::now() + Duration::from_secs(20);
    let mut laatste = String::new();
    let link = loop {
        let rest = einde.saturating_duration_since(Instant::now());
        match rx.recv_timeout(rest) {
            Ok(regel) => {
                if let Some(l) = zoek_link(&regel) {
                    break Some(l);
                }
                laatste = regel;
            }
            Err(_) => break None,
        }
    };
    let Some(link) = link else {
        let _ = kind.kill();
        let _ = kind.wait();
        return Err(if laatste.is_empty() {
            "rpi-connect gaf geen inloglink".into()
        } else {
            laatste
        });
    };
    *INLOGGEN.lock().unwrap() = Some((link.clone(), Instant::now()));
    thread::spawn(move || {
        let start = Instant::now();
        loop {
            match kind.try_wait() {
                Ok(Some(_)) | Err(_) => break,
                Ok(None) if start.elapsed() > INLOG_GELDIG => {
                    let _ = kind.kill();
                    let _ = kind.wait();
                    break;
                }
                Ok(None) => thread::sleep(Duration::from_secs(1)),
            }
        }
        *INLOGGEN.lock().unwrap() = None;
    });
    Ok(link)
}

pub fn actie(g: &Gedeeld, args: &[&str]) -> Result<String, String> {
    let gb = gebruiker(g)?;
    if args.first() == Some(&"on") {
        zet_linger(&gb);
    }
    rpi_connect(&gb, args)
}

/// Bij het opstarten: Pi Connect aan (met remote shell), en een auth key uit
/// het configbestand gebruiken om de Pi zonder inloggen te koppelen.
pub fn bij_opstarten(g: &Gedeeld) {
    let pc = &g.config.pi_connect;
    if !pc.aan || !geinstalleerd() {
        if pc.aan && !pc.auth_key.is_empty() {
            log::warn!("Pi Connect: rpi-connect is niet geïnstalleerd");
        }
        return;
    }
    let gb = match gebruiker(g) {
        Ok(gb) => gb,
        Err(e) => {
            log::warn!("Pi Connect: {e}");
            return;
        }
    };
    zet_linger(&gb);
    // De gebruikersservice kan na het opstarten nog even nodig hebben.
    for poging in 0..6 {
        match rpi_connect(&gb, &["on"]) {
            Ok(_) => break,
            Err(e) if poging == 5 => log::warn!("Pi Connect: aanzetten lukt niet: {e}"),
            Err(_) => thread::sleep(Duration::from_secs(5)),
        }
    }
    let _ = rpi_connect(&gb, &["shell", "on"]);
    let key = pc.auth_key.trim();
    if key.is_empty() {
        return;
    }
    let ingelogd = rpi_connect(&gb, &["status"]).is_ok_and(|t| {
        lees_status(&t).iter().any(|(k, w)| {
            k.eq_ignore_ascii_case("Signed in") && w.to_lowercase().starts_with("yes")
        })
    });
    if !ingelogd {
        match koppel_met_key(&gb, key) {
            Ok(()) => log::info!("Pi Connect: gekoppeld met de auth key uit het configbestand"),
            Err(e) => log::warn!("Pi Connect: koppelen met auth key mislukt: {e}"),
        }
    }
    // Een auth key werkt maar één keer: uit het bestand halen.
    if let Err(e) = crate::configbestand::wis_auth_key(&g.config_pad) {
        log::warn!("auth key niet uit het configbestand te halen: {e}");
    }
}

fn koppel_met_key(gb: &Gebruiker, key: &str) -> Result<(), String> {
    use std::os::unix::fs::{chown, PermissionsExt};
    if !key.starts_with("rpuak_") {
        return Err("een auth key begint met rpuak_".into());
    }
    let map = gb.thuis.join(".config/com.raspberrypi.connect");
    std::fs::create_dir_all(&map).map_err(|e| e.to_string())?;
    for m in [gb.thuis.join(".config"), map.clone()] {
        let _ = chown(&m, Some(gb.uid), Some(gb.gid));
    }
    let bestand = map.join("auth.key");
    std::fs::write(&bestand, key).map_err(|e| e.to_string())?;
    let _ = std::fs::set_permissions(&bestand, std::fs::Permissions::from_mode(0o600));
    chown(&bestand, Some(gb.uid), Some(gb.gid)).map_err(|e| e.to_string())?;
    let arg = format!("--auth-key=@{}", bestand.display());
    let resultaat = rpi_connect(gb, &["signin", &arg]).map(|_| ());
    let _ = std::fs::remove_file(&bestand);
    resultaat
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWD: &str = "root:x:0:0:root:/root:/bin/bash\n\
        daemon:x:1:1:daemon:/usr/sbin:/usr/sbin/nologin\n\
        nobody:x:65534:65534:nobody:/nonexistent:/usr/sbin/nologin\n\
        bonne:x:1000:1000:,,,:/home/bonne:/bin/bash\n\
        gast:x:1001:1001:,,,:/home/gast:/bin/bash\n";

    #[test]
    fn eerste_gewone_gebruiker() {
        let g = kies_gebruiker(PASSWD, "").unwrap();
        assert_eq!(g.naam, "bonne");
        assert_eq!(g.uid, 1000);
        assert_eq!(g.thuis, PathBuf::from("/home/bonne"));
        assert_eq!(kies_gebruiker(PASSWD, "gast").unwrap().uid, 1001);
        assert!(kies_gebruiker(PASSWD, "piet").is_none());
        assert!(kies_gebruiker("root:x:0:0::/root:/bin/sh\n", "").is_none());
    }

    #[test]
    fn status_lezen() {
        let t = "Signed in: yes\nSubscribed to events: yes\nScreen sharing: unavailable\nRemote shell: allowed - 0 sessions active\n";
        let r = lees_status(t);
        assert_eq!(r.len(), 4);
        assert_eq!(r[0], ("Signed in".into(), "yes".into()));
        assert_eq!(r[3].1, "allowed - 0 sessions active");
    }

    #[test]
    fn link_vinden() {
        assert_eq!(
            zoek_link(
                "Complete sign in by visiting https://connect.raspberrypi.com/verify/ABCD-1234"
            )
            .as_deref(),
            Some("https://connect.raspberrypi.com/verify/ABCD-1234")
        );
        assert_eq!(
            zoek_link("visit https://connect.raspberrypi.com/verify/AB-12.").as_deref(),
            Some("https://connect.raspberrypi.com/verify/AB-12")
        );
        assert_eq!(zoek_link("Waiting..."), None);
    }
}
