//! Bijwerken naar de nieuwste release op GitHub, vanuit de webinterface.
//!
//! Het .deb-pakket wordt gedownload en met apt geïnstalleerd. Dat gebeurt
//! via `systemd-run`, buiten deze service: apt herstart de service tijdens
//! het installeren, en dan mag apt zelf niet mee gestopt worden.

use std::process::Command;
use std::sync::Mutex;

use serde::Serialize;

const RELEASES: &str = "https://api.github.com/repos/Bonzo261/sterklicht-node/releases/latest";
const MAP: &str = "/var/cache/sterklicht-node";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Release {
    pub versie: String,
    pub pakket: String,
    pub url: String,
    pub notities: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Overzicht {
    pub huidig: String,
    pub nieuwst: Option<Release>,
    pub beschikbaar: bool,
    pub bezig: Option<String>,
}

static BEZIG: Mutex<Option<String>> = Mutex::new(None);

/// Vergelijkt versies als "0.10.1" > "0.9.3".
pub fn nieuwer(a: &str, b: &str) -> bool {
    let delen = |v: &str| -> Vec<u64> {
        v.trim_start_matches('v').split(['.', '-']).map(|d| d.parse().unwrap_or(0)).collect()
    };
    delen(a) > delen(b)
}

fn architectuur() -> String {
    Command::new("dpkg")
        .arg("--print-architecture")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|a| !a.is_empty())
        .unwrap_or_else(|| if cfg!(target_arch = "aarch64") { "arm64" } else { "armhf" }.into())
}

/// Haalt een adres op met curl (of wget als curl er niet is).
fn haal(url: &str) -> Result<String, String> {
    let curl = Command::new("curl")
        .args(["-fsSL", "--max-time", "20", "-H", "Accept: application/vnd.github+json", url])
        .output();
    let uit = match curl {
        Ok(o) => o,
        Err(_) => Command::new("wget")
            .args(["-q", "-T", "20", "-O", "-", url])
            .output()
            .map_err(|e| format!("curl en wget niet beschikbaar: {e}"))?,
    };
    if uit.status.success() {
        Ok(String::from_utf8_lossy(&uit.stdout).into_owned())
    } else {
        Err("GitHub niet bereikbaar. Heeft de Pi internet?".into())
    }
}

/// Leest het antwoord van de GitHub-API en kiest het pakket voor `arch`.
pub fn lees_release(json: &str, arch: &str) -> Result<Release, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("antwoord van GitHub onleesbaar: {e}"))?;
    let versie = v["tag_name"].as_str().ok_or("geen release gevonden")?.trim_start_matches('v');
    let achter = format!("_{arch}.deb");
    let asset = v["assets"]
        .as_array()
        .and_then(|l| l.iter().find(|a| a["name"].as_str().is_some_and(|n| n.ends_with(&achter))))
        .ok_or_else(|| format!("de release heeft (nog) geen pakket voor {arch}"))?;
    Ok(Release {
        versie: versie.to_string(),
        pakket: asset["name"].as_str().unwrap_or_default().to_string(),
        url: asset["browser_download_url"].as_str().unwrap_or_default().to_string(),
        notities: v["body"].as_str().unwrap_or_default().chars().take(2000).collect(),
    })
}

pub fn overzicht() -> Result<Overzicht, String> {
    let huidig = env!("CARGO_PKG_VERSION").to_string();
    let bezig = BEZIG.lock().unwrap().clone();
    let nieuwst = lees_release(&haal(RELEASES)?, &architectuur())?;
    let beschikbaar = nieuwer(&nieuwst.versie, &huidig);
    Ok(Overzicht { huidig, nieuwst: Some(nieuwst), beschikbaar, bezig })
}

/// Start het bijwerken op de achtergrond. De service herstart daarna vanzelf.
pub fn start() -> Result<String, String> {
    let mut bezig = BEZIG.lock().unwrap();
    if bezig.is_some() {
        return Err("bijwerken is al bezig".into());
    }
    let release = lees_release(&haal(RELEASES)?, &architectuur())?;
    if !nieuwer(&release.versie, env!("CARGO_PKG_VERSION")) {
        return Err(format!("versie {} is al de nieuwste", env!("CARGO_PKG_VERSION")));
    }
    if !release.url.starts_with("https://github.com/") || release.pakket.contains('/') {
        return Err("onverwacht downloadadres".into());
    }
    *bezig = Some(format!("Versie {} downloaden…", release.versie));
    drop(bezig);
    let versie = release.versie.clone();
    std::thread::spawn(move || {
        if let Err(e) = installeer(&release) {
            log::warn!("bijwerken mislukt: {e}");
            *BEZIG.lock().unwrap() = Some(format!("Mislukt: {e}"));
            std::thread::sleep(std::time::Duration::from_secs(60));
            *BEZIG.lock().unwrap() = None;
        }
    });
    Ok(versie)
}

fn installeer(r: &Release) -> Result<(), String> {
    std::fs::create_dir_all(MAP).map_err(|e| format!("{MAP}: {e}"))?;
    let pad = format!("{MAP}/{}", r.pakket);
    log::info!("bijwerken: {} downloaden", r.url);
    let ok = Command::new("curl")
        .args(["-fsSL", "--max-time", "300", "-o", &pad, &r.url])
        .status()
        .or_else(|_| Command::new("wget").args(["-q", "-T", "300", "-O", &pad, &r.url]).status())
        .map_err(|e| e.to_string())?;
    if !ok.success() {
        return Err("downloaden mislukt".into());
    }
    *BEZIG.lock().unwrap() = Some(format!("Versie {} installeren…", r.versie));
    log::info!("bijwerken: {} installeren", r.pakket);
    let ok = Command::new("systemd-run")
        .args([
            "--unit",
            "sterklicht-node-bijwerken",
            "--collect",
            "--quiet",
            "--setenv=DEBIAN_FRONTEND=noninteractive",
            "apt-get",
            "install",
            "-y",
            "--allow-downgrades",
            &pad,
        ])
        .status()
        .map_err(|e| format!("systemd-run: {e}"))?;
    if ok.success() {
        Ok(())
    } else {
        Err("installeren kon niet starten".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versies_vergelijken() {
        assert!(nieuwer("0.4.0", "0.3.0"));
        assert!(nieuwer("v0.10.0", "0.9.9"));
        assert!(nieuwer("1.0.0", "0.99.0"));
        assert!(!nieuwer("0.3.0", "0.3.0"));
        assert!(!nieuwer("0.2.9", "0.3.0"));
    }

    #[test]
    fn release_lezen() {
        let json = r#"{"tag_name":"v0.4.0","body":"Wat is nieuw","assets":[
            {"name":"sterklicht-node_0.4.0-1_arm64.deb","browser_download_url":"https://github.com/Bonzo261/sterklicht-node/releases/download/v0.4.0/sterklicht-node_0.4.0-1_arm64.deb"},
            {"name":"sterklicht-node_0.4.0-1_armhf.deb","browser_download_url":"https://github.com/Bonzo261/sterklicht-node/releases/download/v0.4.0/sterklicht-node_0.4.0-1_armhf.deb"}]}"#;
        let r = lees_release(json, "armhf").unwrap();
        assert_eq!(r.versie, "0.4.0");
        assert_eq!(r.pakket, "sterklicht-node_0.4.0-1_armhf.deb");
        assert!(r.url.ends_with("_armhf.deb"));
        assert_eq!(r.notities, "Wat is nieuw");
        assert!(lees_release(json, "amd64").is_err());
        assert!(lees_release("{}", "armhf").is_err());
    }
}
