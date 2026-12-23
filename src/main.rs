//! Sterklicht node: ontvangt Art-Net en sACN en stuurt DMX uit via een USB-adapter.

mod artnet;
mod artnet_node;
mod bijwerken;
mod config;
mod configbestand;
mod netwerk;
mod piconnect;
mod sacn;
mod sandbox;
mod uitvoer;
mod universe;
mod web;

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use config::{Adapter, Config, Uitgang};
use uitvoer::Apparaat;
use universe::{Ontvangst, Toestand, Universe, KANALEN};

const HULP: &str = "\
sterklicht-node: Art-Net en sACN naar DMX via een USB-adapter (uDMX, M-DMX/NX-DMX, SandBox UMX2)

Gebruik:
  sterklicht-node [--config PAD]      node starten
  sterklicht-node adapters            aangesloten adapters tonen
  sterklicht-node test [--usb-poort P] KANAAL=WAARDE ...
                                      kanalen direct zetten, bijv. 1=255 2=128
                                      (stop eerst de service)
  sterklicht-node --versie

Zonder --config zoekt de node in:
  /boot/firmware/sterklicht-node.toml, /boot/sterklicht-node.toml,
  /etc/sterklicht-node.toml
";

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .format_timestamp(None)
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let resultaat = match args.first().map(String::as_str) {
        Some("adapters") => toon_adapters(),
        Some("test") => test(&args[1..]),
        Some("--versie" | "-V") => {
            println!("sterklicht-node {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("--help" | "-h" | "help") => {
            print!("{HULP}");
            Ok(())
        }
        _ => start(&args),
    };
    match resultaat {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn toon_adapters() -> Result<(), String> {
    let lijst = uitvoer::zoek_adapters()?;
    if lijst.is_empty() {
        println!("Geen adapter gevonden.");
    }
    for a in lijst {
        let soort = match a.soort {
            Adapter::Udmx => "udmx",
            Adapter::Mdmx => "mdmx",
            Adapter::Umx2 => "umx2",
            Adapter::Test => "test",
        };
        println!(
            "adapter = \"{soort}\"  usb_poort = \"{}\"   {} {} {}",
            a.usb_poort,
            a.fabrikant,
            a.product,
            if a.serienummer.is_empty() {
                String::new()
            } else {
                format!("serienummer {}", a.serienummer)
            }
        );
        if matches!(a.soort, Adapter::Mdmx | Adapter::Umx2) {
            match a.endpoints() {
                Ok(eps) => eps.iter().for_each(|e| println!("    {e}")),
                Err(e) => println!("    endpoints niet te lezen: {e} (probeer met sudo)"),
            }
        }
    }
    Ok(())
}

fn test(args: &[String]) -> Result<(), String> {
    let mut poort = String::new();
    let mut soort: Option<Adapter> = None;
    let mut aansluiting = 1u8;
    let mut kanalen = [0u8; KANALEN];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--usb-poort" => {
                poort = it.next().ok_or("--usb-poort zonder waarde")?.clone();
                continue;
            }
            "--adapter" => {
                soort = Some(match it.next().map(String::as_str) {
                    Some("udmx") => Adapter::Udmx,
                    Some("mdmx") => Adapter::Mdmx,
                    Some("umx2") => Adapter::Umx2,
                    _ => return Err("--adapter: udmx, mdmx of umx2".into()),
                });
                continue;
            }
            "--init" => continue, // gebeurt nu altijd
            "--firmware" => {
                sandbox::zet_firmware_bestand(it.next().ok_or("--firmware zonder bestand")?.into());
                continue;
            }
            "--aansluiting" => {
                aansluiting = match it.next().map(String::as_str) {
                    Some("1") => 1,
                    Some("2") => 2,
                    _ => return Err("--aansluiting: 1 of 2".into()),
                };
                continue;
            }
            _ => {}
        }
        let (k, w) = a.split_once('=').ok_or_else(|| format!("'{a}': gebruik KANAAL=WAARDE"))?;
        let k: usize = k.parse().map_err(|_| format!("'{k}' is geen kanaal"))?;
        let w: u8 = w.parse().map_err(|_| format!("'{w}' is geen waarde 0-255"))?;
        if !(1..=KANALEN).contains(&k) {
            return Err(format!("kanaal {k} bestaat niet (1-512)"));
        }
        kanalen[k - 1] = w;
    }
    let soort = match soort {
        Some(s) => s,
        None => {
            let lijst = uitvoer::zoek_adapters()?;
            lijst.first().map(|a| a.soort).unwrap_or(Adapter::Udmx)
        }
    };
    if matches!(soort, Adapter::Mdmx | Adapter::Umx2) {
        let mut m: Box<dyn Apparaat> = if soort == Adapter::Umx2 {
            Box::new(sandbox::Umx2::open(&poort, aansluiting)?)
        } else {
            Box::new(uitvoer::Mdmx::open(&poort, aansluiting)?)
        };
        println!("Stuurt naar {} (40 keer per seconde). Stoppen met Ctrl+C.", m.beschrijving());
        let (mut goed, mut fout) = (0u64, 0u64);
        loop {
            match m.stuur(&kanalen) {
                Ok(()) => goed += 1,
                Err(e) => {
                    fout += 1;
                    if fout <= 3 || fout.is_multiple_of(50) {
                        println!("fout {fout}: {e}");
                    }
                }
            }
            if (goed + fout).is_multiple_of(200) {
                println!("{goed} blokken verstuurd, {fout} mislukt");
            }
            thread::sleep(Duration::from_millis(25));
        }
    }
    let mut udmx = uitvoer::Udmx::open(&poort)?;
    udmx.stuur(&kanalen)?;
    println!("Verstuurd naar {}. De adapter houdt deze stand vast.", udmx.beschrijving());
    Ok(())
}

/// Wat de webinterface van de draaiende node nodig heeft.
pub struct Gedeeld {
    pub config: Config,
    /// Waar instellingen worden opgeslagen.
    pub config_pad: PathBuf,
    pub uitgangen: Vec<Arc<Mutex<Universe>>>,
    pub gestart: Instant,
    /// Wanneer de webinterface voor het laatst iets vroeg.
    pub webverzoek: Mutex<Option<Instant>>,
    /// Waarom sACN niet ontvangen kan worden, of `None`.
    pub sacn_fout: Mutex<Option<String>>,
}

impl Gedeeld {
    pub fn laatste_webverzoek(&self) -> Option<Instant> {
        *self.webverzoek.lock().unwrap()
    }
}

fn lees_config(args: &[String]) -> Result<(Config, PathBuf), String> {
    let pad = match args {
        [] => Config::zoek(),
        [vlag, pad] if vlag == "--config" => Some(PathBuf::from(pad)),
        _ => return Err(format!("onbekende opties: {}\n\n{HULP}", args.join(" "))),
    };
    match pad {
        Some(p) => {
            let c = Config::lees(&p).map_err(|e| e.to_string())?;
            log::info!("instellingen gelezen uit {}", p.display());
            Ok((c, p))
        }
        None => {
            log::warn!("geen configbestand gevonden, standaard: universe 1 op de eerste uDMX");
            Ok((Config::default(), configbestand::standaard_pad()))
        }
    }
}

struct Uitgangslot {
    port_address: u16,
    universe: Arc<Mutex<Universe>>,
}

fn start(args: &[String]) -> Result<(), String> {
    let (config, config_pad) = lees_config(args)?;
    if let Some(map) = config_pad.parent() {
        sandbox::zet_firmware_mappen(vec![map.to_path_buf()]);
    }
    log::info!("{} (sterklicht-node {})", config.node.naam, env!("CARGO_PKG_VERSION"));
    let bron_timeout = Duration::from_secs_f32(config.artnet.bron_timeout_sec.max(1.0));

    let mut sloten = Vec::new();
    let mut alle = Vec::new();
    for u in &config.uitgangen {
        let universe = Arc::new(Mutex::new(Universe::new(u, bron_timeout)));
        sloten.push(Uitgangslot { port_address: u.port_address(), universe: universe.clone() });
        alle.push(universe.clone());
        let u = u.clone();
        thread::Builder::new()
            .name(format!("uitgang-{}", u.universe))
            .spawn(move || uitgang_lus(u, universe))
            .map_err(|e| e.to_string())?;
    }

    let gedeeld = Arc::new(Gedeeld {
        config: config.clone(),
        config_pad,
        uitgangen: alle,
        gestart: Instant::now(),
        webverzoek: Mutex::new(None),
        sacn_fout: Mutex::new(None),
    });
    if Path::new("/run/NetworkManager").exists() || std::env::var_os("STERKLICHT_NETWERK").is_some()
    {
        let g = gedeeld.clone();
        thread::spawn(move || netwerk::wifi_uit_config(&g));
        netwerk::start_wachter(gedeeld.clone());
        let g = gedeeld.clone();
        thread::spawn(move || piconnect::bij_opstarten(&g));
    } else {
        log::info!("geen NetworkManager gevonden; netwerkbeheer staat uit");
    }
    if config.web.poort != 0 {
        web::start(gedeeld.clone())?;
    }

    if config.sacn.aan {
        sacn::start(gedeeld.clone())?;
    }

    let ip: Ipv4Addr = config.artnet.luister_ip.parse().map_err(|_| "ongeldig luister_ip")?;
    let socket = UdpSocket::bind(SocketAddr::new(IpAddr::V4(ip), artnet::ARTNET_PORT))
        .map_err(|e| format!("kan niet luisteren op {ip}:{}: {e}", artnet::ARTNET_PORT))?;
    socket.set_read_timeout(Some(Duration::from_millis(250))).map_err(|e| e.to_string())?;
    log::info!("luistert naar Art-Net op {ip}:{}", artnet::ARTNET_PORT);
    ontvang_lus(&socket, &sloten, &gedeeld);
    Ok(())
}

/// Start de node opnieuw met dezelfde opties: het programma vervangt zich
/// door een verse kopie van zichzelf (sockets gaan dicht, instellingen
/// worden opnieuw gelezen). Lukt dat niet, dan stopt het en start systemd
/// het opnieuw.
pub fn herstart() -> ! {
    use std::os::unix::process::CommandExt;
    log::info!("node herstart");
    if let Ok(exe) = std::env::current_exe() {
        let pad = exe.to_string_lossy().trim_end_matches(" (deleted)").to_string();
        let fout = std::process::Command::new(pad).args(std::env::args_os().skip(1)).exec();
        log::warn!("herstarten via exec lukt niet: {fout}");
    }
    std::process::exit(0)
}

fn uitgang_status(g: &Gedeeld, nu: Instant) -> (Vec<artnet_node::UitgangStatus>, String) {
    let mut melding = String::new();
    let mut signaal = "";
    let status = g
        .uitgangen
        .iter()
        .zip(&g.config.uitgangen)
        .map(|(u, cfg)| {
            let u = u.lock().unwrap();
            let toestand = u.toestand(nu);
            let test = u.test_actief(nu);
            if melding.is_empty() {
                melding = if u.adapter.is_none() {
                    format!("U{}: geen adapter", cfg.universe)
                } else if test {
                    format!("U{}: testen", cfg.universe)
                } else {
                    match toestand {
                        Toestand::Ontvangt => {
                            signaal = match (signaal, u.signaal()) {
                                ("", s) => s,
                                (a, b) if a == b => a,
                                _ => "Art-Net en sACN",
                            };
                            String::new()
                        }
                        Toestand::Wacht => format!("U{}: wacht op signaal", cfg.universe),
                        Toestand::Houdt | Toestand::Blackout => {
                            format!("U{}: signaal weg", cfg.universe)
                        }
                    }
                };
            }
            artnet_node::UitgangStatus {
                actief: test || toestand == Toestand::Ontvangt,
                merge_actief: u.meetellend(nu).len() > 1,
            }
        })
        .collect();
    if melding.is_empty() {
        melding = format!("Ontvangt {signaal}");
    }
    (status, melding)
}

fn stuur_antwoorden(
    socket: &UdpSocket,
    naar: SocketAddr,
    config: &Config,
    g: &Gedeeld,
    teller: u16,
) {
    let (status, melding) = uitgang_status(g, Instant::now());
    let antwoorden = artnet_node::bouw_antwoorden(&artnet_node::Antwoordgegevens {
        config,
        status: &status,
        ip: artnet_node::eigen_ip(naar.ip()),
        mac: artnet_node::mac_adres(),
        teller,
        melding: &melding,
    });
    let mut doelen = vec![SocketAddr::new(naar.ip(), artnet::ARTNET_PORT)];
    if naar.port() != artnet::ARTNET_PORT {
        doelen.push(naar);
    }
    for a in &antwoorden {
        for d in &doelen {
            if let Err(e) = socket.send_to(a, d) {
                log::debug!("ArtPollReply naar {d}: {e}");
            }
        }
    }
}

fn verwerk_address(socket: &UdpSocket, van: SocketAddr, pakket: &[u8], g: &Gedeeld, teller: u16) {
    if !g.config.artnet.op_afstand_instellen {
        log::info!("ArtAddress van {} genegeerd (op_afstand_instellen = false)", van.ip());
        stuur_antwoorden(socket, van, &g.config, g, teller);
        return;
    }
    let Some(nieuw) = artnet_node::pas_address_toe(pakket, &g.config) else {
        stuur_antwoorden(socket, van, &g.config, g, teller);
        return;
    };
    if let Err(e) = nieuw.controleer() {
        log::warn!("ArtAddress van {} niet uitgevoerd: {e}", van.ip());
        stuur_antwoorden(socket, van, &g.config, g, teller);
        return;
    }
    match configbestand::schrijf(&g.config_pad, &nieuw) {
        Ok(()) => {
            log::info!(
                "ingesteld via Art-Net door {}: naam '{}', universes {:?}",
                van.ip(),
                nieuw.node.naam,
                nieuw.uitgangen.iter().map(|u| u.universe).collect::<Vec<_>>()
            );
            stuur_antwoorden(socket, van, &nieuw, g, teller);
            herstart();
        }
        Err(e) => {
            log::warn!("ArtAddress van {}: opslaan mislukt: {e}", van.ip());
            stuur_antwoorden(socket, van, &g.config, g, teller);
        }
    }
}

fn ontvang_lus(socket: &UdpSocket, sloten: &[Uitgangslot], g: &Gedeeld) {
    let mut teller: u16 = 0;
    let mut buf = [0u8; 1024];
    let mut geweigerd: HashSet<(IpAddr, u16)> = HashSet::new();
    let mut vorige_opruiming = Instant::now();
    loop {
        if let Ok((n, van)) = socket.recv_from(&mut buf) {
            match artnet::lees(&buf[..n]) {
                Some(artnet::Pakket::Poll) => {
                    teller = teller.wrapping_add(1);
                    stuur_antwoorden(socket, van, &g.config, g, teller);
                }
                Some(artnet::Pakket::Address) => {
                    teller = teller.wrapping_add(1);
                    verwerk_address(socket, van, &buf[..n], g, teller);
                }
                _ => {}
            }
            if let Some(artnet::Pakket::Dmx(dmx)) = artnet::lees(&buf[..n]) {
                let nu = Instant::now();
                for slot in sloten.iter().filter(|s| s.port_address == dmx.port_address) {
                    let mut u = slot.universe.lock().unwrap();
                    let uni = slot.port_address + 1;
                    match u.ontvang(van.ip(), dmx.sequence, dmx.data, nu) {
                        Ontvangst::NieuweBron => {
                            log::info!("universe {uni}: nieuwe Art-Net-bron {}", van.ip());
                            geweigerd.remove(&(van.ip(), uni));
                        }
                        Ontvangst::TeVeelBronnen => {
                            if geweigerd.insert((van.ip(), uni)) {
                                log::warn!(
                                    "universe {uni}: bron {} genegeerd, er sturen al twee bronnen",
                                    van.ip()
                                );
                            }
                        }
                        Ontvangst::Gebruikt | Ontvangst::TeLaat | Ontvangst::Gestopt => {}
                    }
                }
            }
        }
        let nu = Instant::now();
        if nu.duration_since(vorige_opruiming) >= Duration::from_secs(1) {
            vorige_opruiming = nu;
            for slot in sloten {
                for b in slot.universe.lock().unwrap().ruim_op(nu) {
                    log::info!(
                        "universe {}: {}-bron {} stuurt niet meer",
                        slot.port_address + 1,
                        b.id.protocol(),
                        b.ip
                    );
                }
            }
        }
    }
}

fn open_apparaat(u: &Uitgang) -> Result<Box<dyn Apparaat>, String> {
    Ok(match u.adapter {
        Adapter::Udmx => Box::new(uitvoer::Udmx::open(&u.usb_poort)?),
        Adapter::Mdmx => Box::new(uitvoer::Mdmx::open(&u.usb_poort, u.aansluiting)?),
        Adapter::Umx2 => Box::new(sandbox::Umx2::open(&u.usb_poort, u.aansluiting)?),
        Adapter::Test => Box::new(uitvoer::TestApparaat::new(u.universe)),
    })
}

/// Stuurt de universe met vaste verversing naar de adapter. Een uDMX houdt
/// zelf de laatste stand vast, dus alleen bij een wijziging (en eens per
/// seconde ter controle) gaat er iets over USB. Een M-DMX wil een doorlopende
/// stroom en krijgt elke verversing. Valt de adapter weg, dan
/// probeert de lus hem elke twee seconden opnieuw te openen.
fn uitgang_lus(u: Uitgang, universe: Arc<Mutex<Universe>>) {
    let periode = Duration::from_secs_f32(1.0 / u.verversing_hz);
    let mut apparaat: Option<Box<dyn Apparaat>> = None;
    let mut laatste_poging: Option<Instant> = None;
    let mut fout_gemeld = false;
    let mut vorige: Option<[u8; KANALEN]> = None;
    let mut vorige_verzending = Instant::now();
    let mut vorige_toestand = Toestand::Wacht;

    loop {
        let start = Instant::now();
        if apparaat.is_none()
            && laatste_poging.is_none_or(|t| start.duration_since(t) >= Duration::from_secs(2))
        {
            laatste_poging = Some(start);
            match open_apparaat(&u) {
                Ok(a) => {
                    log::info!("universe {}: {}", u.universe, a.beschrijving());
                    let mut uni = universe.lock().unwrap();
                    uni.adapter = Some(a.beschrijving());
                    uni.adapter_fout = None;
                    drop(uni);
                    apparaat = Some(a);
                    fout_gemeld = false;
                    vorige = None;
                }
                Err(e) => {
                    universe.lock().unwrap().adapter_fout = Some(e.clone());
                    if !fout_gemeld {
                        log::warn!("universe {}: {e}; blijft opnieuw proberen", u.universe);
                        fout_gemeld = true;
                    }
                }
            }
        }

        let (kanalen, toestand, signaal) = {
            let mut uni = universe.lock().unwrap();
            (uni.uitvoer(start), uni.toestand(start), uni.signaal())
        };
        if toestand != vorige_toestand {
            match toestand {
                Toestand::Ontvangt => log::info!("universe {}: ontvangt {signaal}", u.universe),
                Toestand::Houdt => {
                    log::warn!("universe {}: signaal weg, laatste stand blijft staan", u.universe)
                }
                Toestand::Blackout => log::warn!("universe {}: signaal weg, blackout", u.universe),
                Toestand::Wacht => {}
            }
            vorige_toestand = toestand;
        }

        if let Some(a) = apparaat.as_mut() {
            let gewijzigd = vorige.as_ref() != Some(&kanalen);
            if gewijzigd
                || a.doorlopend()
                || start.duration_since(vorige_verzending) >= Duration::from_secs(1)
            {
                match a.stuur(&kanalen) {
                    Ok(()) => {
                        vorige = Some(kanalen);
                        vorige_verzending = start;
                        let mut uni = universe.lock().unwrap();
                        uni.verstuurd = kanalen;
                        uni.verzendingen += 1;
                    }
                    Err(e) => {
                        log::warn!("universe {}: {e}; adapter losgekoppeld?", u.universe);
                        let mut uni = universe.lock().unwrap();
                        uni.adapter = None;
                        uni.adapter_fout = Some(e);
                        drop(uni);
                        apparaat = None;
                        fout_gemeld = true;
                    }
                }
            }
        }

        if let Some(rest) = periode.checked_sub(start.elapsed()) {
            thread::sleep(rest);
        }
    }
}
