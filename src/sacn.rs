//! sACN (ANSI E1.31) ontvangen: pakketten lezen, multicast-groepen volgen en
//! de kanalen aan de juiste uitgang geven.
//!
//! sACN-universe 1 is universe 1 in Sterklicht (en Art-Net 0:0:0).

use std::collections::HashSet;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::universe::{BronId, Ontvangst, KANALEN};
use crate::Gedeeld;

pub const SACN_PORT: u16 = 5568;
/// Zonder pakketten is een sACN-bron na 2,5 seconde weg (E1.31, 6.7.1).
pub const BRON_TIMEOUT: Duration = Duration::from_millis(2500);

/// Kop tot en met de startcode; daarna komen de kanalen.
const KOP: usize = 126;
const PREVIEW: u8 = 0x80;
const GESTOPT: u8 = 0x40;
/// Zo vaak kijkt de node of er netwerkkaarten bij zijn gekomen.
const GROEPEN_ELKE: Duration = Duration::from_secs(5);

/// Een ontvangen E1.31-datapakket.
#[derive(Debug, PartialEq, Eq)]
pub struct Dmx<'a> {
    /// Vaste ID van de afzender.
    pub cid: [u8; 16],
    pub naam: String,
    pub prioriteit: u8,
    pub sequence: u8,
    pub universe: u16,
    /// De afzender stopt met deze universe; `data` telt dan niet.
    pub gestopt: bool,
    pub data: &'a [u8],
}

fn u16_op(p: &[u8], i: usize) -> u16 {
    u16::from_be_bytes([p[i], p[i + 1]])
}

/// Leest een sACN-pakket. `None` voor alles wat geen gewone DMX is: andere
/// protocollen, sync en discovery, andere startcodes en preview-data.
pub fn lees(p: &[u8]) -> Option<Dmx<'_>> {
    if p.len() < KOP
        || u16_op(p, 0) != 0x0010
        || u16_op(p, 2) != 0
        || &p[4..16] != b"ASC-E1.17\0\0\0"
        || p[18..22] != [0, 0, 0, 4]
        || p[40..44] != [0, 0, 0, 2]
        || p[117] != 0x02
        || p[118] != 0xa1
        || u16_op(p, 119) != 0
        || u16_op(p, 121) != 1
    {
        return None;
    }
    // Aantal waarden, inclusief de startcode.
    let aantal = usize::from(u16_op(p, 123));
    if !(1..=KANALEN + 1).contains(&aantal) || p.len() < KOP - 1 + aantal {
        return None;
    }
    let opties = p[112];
    if opties & PREVIEW != 0 || p[125] != 0 {
        return None;
    }
    let naam = p[44..108].split(|b| *b == 0).next().unwrap_or_default();
    Some(Dmx {
        cid: p[22..38].try_into().ok()?,
        naam: String::from_utf8_lossy(naam).trim().to_string(),
        prioriteit: p[108].min(200),
        sequence: p[111],
        universe: u16_op(p, 113),
        gestopt: opties & GESTOPT != 0,
        data: &p[KOP..KOP - 1 + aantal],
    })
}

/// Multicast-adres van een sACN-universe.
pub fn multicast_adres(universe: u16) -> Ipv4Addr {
    let [hoog, laag] = universe.to_be_bytes();
    Ipv4Addr::new(239, 255, hoog, laag)
}

/// Meldt de node aan bij de multicast-groepen van zijn universes.
struct Groepen {
    universes: Vec<u16>,
    /// Alleen op deze netwerkkaart; `None` = op allemaal.
    alleen: Option<Ipv4Addr>,
    mislukt: HashSet<(u16, Ipv4Addr)>,
}

impl Groepen {
    /// Mag vaker: wat al aangemeld is, blijft zo. Zo doen ook een kabel of
    /// wifi die later komt, en de noodhotspot, vanzelf mee.
    fn bijwerken(&mut self, socket: &UdpSocket) {
        let kaarten = match if_addrs::get_if_addrs() {
            Ok(k) => k,
            Err(e) => {
                log::debug!("sACN: netwerkkaarten niet te lezen: {e}");
                return;
            }
        };
        for kaart in kaarten.iter().filter(|k| !k.is_loopback()) {
            let IpAddr::V4(ip) = kaart.ip() else { continue };
            if self.alleen.is_some_and(|a| a != ip) {
                continue;
            }
            for &uni in &self.universes {
                match socket.join_multicast_v4(&multicast_adres(uni), &ip) {
                    Ok(()) => {
                        self.mislukt.remove(&(uni, ip));
                        log::info!(
                            "sACN: universe {uni} via multicast {} op {} ({ip})",
                            multicast_adres(uni),
                            kaart.name
                        );
                    }
                    // Al aangemeld op deze netwerkkaart.
                    Err(e) if e.kind() == io::ErrorKind::AddrInUse => {}
                    Err(e) => {
                        if self.mislukt.insert((uni, ip)) {
                            log::warn!(
                                "sACN: multicast voor universe {uni} lukt niet op {} ({ip}): {e}",
                                kaart.name
                            );
                        }
                    }
                }
            }
        }
    }
}

/// Start de sACN-ontvangst in een eigen thread. Is de poort bezet, dan werkt
/// de rest van de node gewoon door en probeert deze thread het opnieuw.
pub fn start(g: Arc<Gedeeld>) -> Result<(), String> {
    thread::Builder::new()
        .name("sacn".into())
        .spawn(move || loop {
            // Altijd op alle adressen: een socket op één adres krijgt geen multicast.
            match UdpSocket::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, SACN_PORT))) {
                Ok(socket) => {
                    *g.sacn_fout.lock().unwrap() = None;
                    log::info!("luistert naar sACN op poort {SACN_PORT}");
                    ontvang_lus(&socket, &g);
                }
                Err(e) => {
                    let melding = format!("kan niet luisteren op UDP-poort {SACN_PORT}: {e}");
                    let mut fout = g.sacn_fout.lock().unwrap();
                    if fout.as_ref() != Some(&melding) {
                        log::warn!("sACN: {melding}; blijft opnieuw proberen");
                        *fout = Some(melding);
                    }
                }
            }
            thread::sleep(GROEPEN_ELKE);
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn ontvang_lus(socket: &UdpSocket, g: &Gedeeld) {
    if let Err(e) = socket.set_read_timeout(Some(Duration::from_secs(1))) {
        log::warn!("sACN: {e}");
        return;
    }
    let mut universes: Vec<u16> = g.config.uitgangen.iter().map(|u| u.universe).collect();
    universes.sort_unstable();
    universes.dedup();
    let alleen =
        g.config.artnet.luister_ip.parse().ok().filter(|ip: &Ipv4Addr| !ip.is_unspecified());
    let mut groepen = Groepen { universes, alleen, mislukt: HashSet::new() };
    groepen.bijwerken(socket);
    let mut vorige_groepen = Instant::now();
    let mut geweigerd: HashSet<(BronId, u16)> = HashSet::new();
    let mut buf = [0u8; 1500];
    loop {
        if let Ok((n, van)) = socket.recv_from(&mut buf) {
            if let Some(dmx) = lees(&buf[..n]) {
                verwerk(g, van.ip(), &dmx, &mut geweigerd);
            }
        }
        if vorige_groepen.elapsed() >= GROEPEN_ELKE {
            vorige_groepen = Instant::now();
            groepen.bijwerken(socket);
        }
    }
}

fn verwerk(g: &Gedeeld, ip: IpAddr, dmx: &Dmx, geweigerd: &mut HashSet<(BronId, u16)>) {
    let uni = dmx.universe;
    let sleutel = (BronId::Sacn(dmx.cid), uni);
    let uitgangen = g.config.uitgangen.iter().zip(&g.uitgangen);
    for (_, u) in uitgangen.filter(|(cfg, _)| cfg.universe == uni) {
        let resultaat = u.lock().unwrap().ontvang_sacn(ip, dmx, Instant::now());
        match resultaat {
            Ontvangst::NieuweBron => {
                log::info!(
                    "universe {uni}: nieuwe sACN-bron '{}' ({ip}), prioriteit {}",
                    dmx.naam,
                    dmx.prioriteit
                );
                geweigerd.remove(&sleutel);
            }
            Ontvangst::TeVeelBronnen => {
                if geweigerd.insert(sleutel) {
                    log::warn!(
                        "universe {uni}: sACN-bron '{}' ({ip}) genegeerd, er sturen al te veel bronnen",
                        dmx.naam
                    );
                }
            }
            Ontvangst::Gestopt => {
                log::info!("universe {uni}: sACN-bron '{}' ({ip}) is gestopt", dmx.naam)
            }
            Ontvangst::Gebruikt | Ontvangst::TeLaat => {}
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Zelfde opbouw als `build_packet` in Sterklicht (crates/output/src/sacn.rs).
    pub fn pakket(universe: u16, sequence: u8, opties: u8, data: &[u8]) -> Vec<u8> {
        let lengte = KOP + data.len();
        let vlag = |van: usize| (0x7000 | (lengte - van) as u16).to_be_bytes();
        let mut p = vec![0u8; lengte];
        p[1] = 0x10;
        p[4..16].copy_from_slice(b"ASC-E1.17\0\0\0");
        p[16..18].copy_from_slice(&vlag(16));
        p[21] = 4;
        p[22..38].copy_from_slice(&[7; 16]);
        p[38..40].copy_from_slice(&vlag(38));
        p[43] = 2;
        p[44..54].copy_from_slice(b"Sterklicht");
        p[108] = 100;
        p[111] = sequence;
        p[112] = opties;
        p[113..115].copy_from_slice(&universe.to_be_bytes());
        p[115..117].copy_from_slice(&vlag(115));
        p[117] = 0x02;
        p[118] = 0xa1;
        p[122] = 1;
        p[123..125].copy_from_slice(&(data.len() as u16 + 1).to_be_bytes());
        p[KOP..].copy_from_slice(data);
        p
    }

    #[test]
    fn leest_datapakket() {
        let mut data = [0u8; KANALEN];
        data[0] = 255;
        data[511] = 7;
        let p = pakket(2, 9, 0, &data);
        assert_eq!(p.len(), 638);
        let d = lees(&p).unwrap();
        assert_eq!(d.cid, [7; 16]);
        assert_eq!(d.naam, "Sterklicht");
        assert_eq!((d.prioriteit, d.sequence, d.universe, d.gestopt), (100, 9, 2, false));
        assert_eq!(d.data, &data);
    }

    #[test]
    fn korter_pakket_en_gestopt() {
        let p = pakket(1, 0, GESTOPT, &[1, 2, 3]);
        let d = lees(&p).unwrap();
        assert_eq!(d.data, &[1, 2, 3]);
        assert!(d.gestopt);
    }

    #[test]
    fn negeert_wat_geen_dmx_is() {
        let goed = pakket(1, 0, 0, &[1, 2, 3]);
        assert!(lees(&goed).is_some());
        assert!(lees(&goed[..goed.len() - 1]).is_none(), "afgekapt");
        assert!(lees(&[]).is_none());
        assert!(lees(&pakket(1, 0, PREVIEW, &[1])).is_none(), "preview");
        for (plek, waarde) in [
            (4, b'X'), // geen ACN
            (21, 8),   // sync of discovery
            (43, 1),
            (117, 1),
            (123, 0xff), // te veel kanalen
            (125, 0xdd), // andere startcode
        ] {
            let mut p = goed.clone();
            p[plek] = waarde;
            assert!(lees(&p).is_none(), "byte {plek}");
        }
    }

    #[test]
    fn multicast_adressen() {
        assert_eq!(multicast_adres(1), Ipv4Addr::new(239, 255, 0, 1));
        assert_eq!(multicast_adres(256), Ipv4Addr::new(239, 255, 1, 0));
    }
}
