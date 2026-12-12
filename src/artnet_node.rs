//! De node laten vinden en instellen via Art-Net: ArtPoll beantwoorden met
//! ArtPollReply, en ArtAddress (naam, universes, merge) uitvoeren.
//!
//! Uitgangen waarvan de universe in hetzelfde blok van 16 ligt (zelfde Net
//! en Sub-Net), staan samen in één antwoord, tot 4 per antwoord. Elk blok
//! heeft een eigen BindIndex (1, 2, …), zoals Art-Net 4 voorschrijft.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};

use crate::config::{Config, Merge};

const ID: &[u8; 8] = b"Art-Net\0";
const OP_POLL_REPLY: u16 = 0x2100;
pub const POLL_REPLY_LEN: usize = 239;
const ADDRESS_LEN: usize = 107;

/// Wat de node nu doet, per uitgang (zelfde volgorde als in de config).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UitgangStatus {
    /// Er gaat DMX naar buiten met Art-Net als bron (of testwaarden).
    pub actief: bool,
    /// Twee bronnen worden samengevoegd.
    pub merge_actief: bool,
}

/// Groepen uitgangen (indexen in `config.uitgangen`) per antwoord.
pub fn blokken(config: &Config) -> Vec<Vec<usize>> {
    let mut groepen: Vec<(u16, Vec<usize>)> = Vec::new();
    for (i, u) in config.uitgangen.iter().enumerate() {
        let blok = u.port_address() >> 4;
        match groepen.iter_mut().find(|(b, l)| *b == blok && l.len() < 4) {
            Some((_, l)) => l.push(i),
            None => groepen.push((blok, vec![i])),
        }
    }
    groepen.into_iter().map(|(_, l)| l).collect()
}

fn zet_tekst(dst: &mut [u8], s: &str) {
    let bytes: Vec<u8> =
        s.chars().filter(|c| c.is_ascii() && !c.is_control()).map(|c| c as u8).collect();
    let n = bytes.len().min(dst.len() - 1);
    dst[..n].copy_from_slice(&bytes[..n]);
}

/// Korte naam zoals Art-Net hem toestaat (17 tekens).
pub fn korte_naam(naam: &str) -> String {
    naam.chars().filter(|c| c.is_ascii() && !c.is_control()).take(17).collect()
}

pub struct Antwoordgegevens<'a> {
    pub config: &'a Config,
    pub status: &'a [UitgangStatus],
    pub ip: Ipv4Addr,
    pub mac: [u8; 6],
    pub teller: u16,
    pub melding: &'a str,
}

/// Bouwt de ArtPollReply-pakketten: één per blok.
pub fn bouw_antwoorden(a: &Antwoordgegevens) -> Vec<[u8; POLL_REPLY_LEN]> {
    let versie = versie_nummer();
    blokken(a.config)
        .iter()
        .enumerate()
        .map(|(b, poorten)| {
            let mut p = [0u8; POLL_REPLY_LEN];
            p[0..8].copy_from_slice(ID);
            p[8..10].copy_from_slice(&OP_POLL_REPLY.to_le_bytes());
            p[10..14].copy_from_slice(&a.ip.octets());
            p[14..16].copy_from_slice(&crate::artnet::ARTNET_PORT.to_le_bytes());
            p[16..18].copy_from_slice(&versie.to_be_bytes());
            let adres = a.config.uitgangen[poorten[0]].port_address();
            p[18] = ((adres >> 8) & 0x7f) as u8; // Net
            p[19] = ((adres >> 4) & 0x0f) as u8; // Sub-Net
                                                 // Status1: indicatoren normaal, adressen ingesteld via netwerk/web.
            p[23] = 0xE0;
            zet_tekst(&mut p[26..44], &korte_naam(&a.config.node.naam));
            zet_tekst(&mut p[44..108], &a.config.node.naam);
            zet_tekst(&mut p[108..172], &format!("#0001 [{:04}] {}", a.teller % 10000, a.melding));
            p[172..174].copy_from_slice(&(poorten.len() as u16).to_be_bytes());
            for (j, &i) in poorten.iter().enumerate() {
                let u = &a.config.uitgangen[i];
                let s = a.status.get(i).copied().unwrap_or_default();
                p[174 + j] = 0x80; // uitgang, DMX512
                let mut goed = 0u8;
                if s.actief {
                    goed |= 0x80;
                }
                if s.merge_actief {
                    goed |= 0x08;
                }
                if u.merge == Merge::Ltp {
                    goed |= 0x02;
                }
                p[182 + j] = goed;
                p[190 + j] = (u.port_address() & 0x0f) as u8;
            }
            p[200] = 0x00; // StNode
            p[201..207].copy_from_slice(&a.mac);
            p[207..211].copy_from_slice(&a.ip.octets());
            p[211] = (b + 1) as u8;
            // Status2: webinterface, 15-bits Port-Address (Art-Net 3/4).
            p[212] = 0x01 | 0x08;
            p
        })
        .collect()
}

fn versie_nummer() -> u16 {
    let mut delen = env!("CARGO_PKG_VERSION").split('.').map(|d| d.parse::<u16>().unwrap_or(0));
    let (a, b) = (delen.next().unwrap_or(0), delen.next().unwrap_or(0));
    (a.min(255) << 8) | b.min(255)
}

fn lees_tekst(b: &[u8]) -> String {
    let eind = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..eind]).trim().to_string()
}

/// Past een ArtAddress-pakket toe op een kopie van de config. `None` als er
/// niets verandert (of het pakket niet klopt).
pub fn pas_address_toe(pakket: &[u8], config: &Config) -> Option<Config> {
    if pakket.len() < ADDRESS_LEN || &pakket[0..8] != ID {
        return None;
    }
    let mut c = config.clone();
    let groepen = blokken(config);
    let bind = usize::from(pakket[13].max(1)) - 1;
    let poorten = groepen.get(bind)?;

    // Namen: de lange naam gaat voor, de korte alleen als die anders is.
    let kort = lees_tekst(&pakket[14..32]);
    let lang = lees_tekst(&pakket[32..96]);
    if !lang.is_empty() && lang != config.node.naam {
        c.node.naam = lang;
    } else if !kort.is_empty() && kort != korte_naam(&config.node.naam) {
        c.node.naam = kort;
    }

    // Net, Sub-Net en SwOut: bit 7 aan = instellen.
    let huidig = config.uitgangen[poorten[0]].port_address();
    let mut net = (huidig >> 8) & 0x7f;
    let mut sub = (huidig >> 4) & 0x0f;
    if pakket[12] & 0x80 != 0 {
        net = u16::from(pakket[12] & 0x7f);
    }
    if pakket[104] & 0x80 != 0 {
        sub = u16::from(pakket[104] & 0x0f);
    }
    for (j, &i) in poorten.iter().enumerate() {
        let sw = pakket[100 + j];
        let laag = if sw & 0x80 != 0 {
            u16::from(sw & 0x0f)
        } else {
            config.uitgangen[i].port_address() & 0x0f
        };
        c.uitgangen[i].universe = ((net << 8) | (sub << 4) | laag) + 1;
    }

    // Commando's: merge-stand per uitgang.
    let cmd = pakket[106];
    let merge = match cmd {
        0x10..=0x13 => Some((usize::from(cmd - 0x10), Merge::Ltp)),
        0x50..=0x53 => Some((usize::from(cmd - 0x50), Merge::Htp)),
        _ => None,
    };
    if let Some((j, m)) = merge {
        if let Some(&i) = poorten.get(j) {
            c.uitgangen[i].merge = m;
        }
    }

    (c != *config).then_some(c)
}

/// Het IP-adres waarmee deze Pi de afzender bereikt.
pub fn eigen_ip(naar: IpAddr) -> Ipv4Addr {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect(SocketAddr::new(naar, crate::artnet::ARTNET_PORT))?;
            s.local_addr()
        })
        .ok()
        .and_then(|a| match a.ip() {
            IpAddr::V4(v4) => Some(v4),
            IpAddr::V6(_) => None,
        })
        .unwrap_or(Ipv4Addr::UNSPECIFIED)
}

/// MAC-adres van de eerste echte netwerkkaart (eth0, dan wlan0, dan de rest).
pub fn mac_adres() -> [u8; 6] {
    let mut namen: Vec<String> = std::fs::read_dir("/sys/class/net")
        .map(|d| d.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect())
        .unwrap_or_default();
    namen.sort_by_key(|n| match n.as_str() {
        "eth0" => 0,
        "wlan0" => 1,
        _ => 2,
    });
    for n in namen.iter().filter(|n| *n != "lo") {
        if let Ok(t) = std::fs::read_to_string(format!("/sys/class/net/{n}/address")) {
            let delen: Vec<u8> =
                t.trim().split(':').filter_map(|d| u8::from_str_radix(d, 16).ok()).collect();
            if delen.len() == 6 && delen.iter().any(|x| *x != 0) {
                let mut mac = [0u8; 6];
                mac.copy_from_slice(&delen);
                return mac;
            }
        }
    }
    [0; 6]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Uitgang;

    fn config(universes: &[u16]) -> Config {
        let mut c = Config::default();
        c.node.naam = "Podium links boven de brug".into();
        c.uitgangen = universes
            .iter()
            .enumerate()
            .map(|(i, &u)| Uitgang {
                universe: u,
                usb_poort: format!("1-1.{i}"),
                ..Uitgang::default()
            })
            .collect();
        c
    }

    /// Leest een antwoord terug zoals Sterklicht dat doet (nodes.rs).
    fn lees_zoals_sterklicht(b: &[u8]) -> (Ipv4Addr, String, String, Vec<u16>, Vec<bool>, u8) {
        let ip = Ipv4Addr::new(b[10], b[11], b[12], b[13]);
        let (net, sub) = (u16::from(b[18] & 0x7f), u16::from(b[19] & 0x0f));
        let num = usize::from(u16::from_be_bytes([b[172], b[173]]).min(4));
        let universes = (0..num)
            .map(|i| ((net << 8) | (sub << 4) | u16::from(b[190 + i] & 0x0f)) + 1)
            .collect();
        let actief = (0..num).map(|i| b[182 + i] & 0x80 != 0).collect();
        (ip, lees_tekst(&b[26..44]), lees_tekst(&b[44..108]), universes, actief, b[211])
    }

    fn antwoorden(c: &Config, status: &[UitgangStatus]) -> Vec<[u8; POLL_REPLY_LEN]> {
        bouw_antwoorden(&Antwoordgegevens {
            config: c,
            status,
            ip: Ipv4Addr::new(10, 0, 0, 97),
            mac: [0xb8, 0x27, 0xeb, 1, 2, 3],
            teller: 5,
            melding: "Ontvangt Art-Net",
        })
    }

    #[test]
    fn een_uitgang() {
        let c = config(&[1]);
        let a = antwoorden(&c, &[UitgangStatus { actief: true, merge_actief: false }]);
        assert_eq!(a.len(), 1);
        let (ip, kort, lang, uni, actief, bind) = lees_zoals_sterklicht(&a[0]);
        assert_eq!(ip, Ipv4Addr::new(10, 0, 0, 97));
        assert_eq!(kort, "Podium links bove");
        assert_eq!(lang, "Podium links boven de brug");
        assert_eq!(uni, vec![1]);
        assert_eq!(actief, vec![true]);
        assert_eq!(bind, 1);
        assert_eq!(&a[0][8..10], &[0x00, 0x21]);
        assert_eq!(lees_tekst(&a[0][108..172]), "#0001 [0005] Ontvangt Art-Net");
        assert_eq!(&a[0][201..207], &[0xb8, 0x27, 0xeb, 1, 2, 3]);
    }

    #[test]
    fn blokken_van_16() {
        let c = config(&[1, 2, 17]);
        assert_eq!(blokken(&c), vec![vec![0, 1], vec![2]]);
        let a = antwoorden(&c, &[UitgangStatus::default(); 3]);
        assert_eq!(a.len(), 2);
        assert_eq!(lees_zoals_sterklicht(&a[0]).3, vec![1, 2]);
        assert_eq!(lees_zoals_sterklicht(&a[1]).3, vec![17]);
        assert_eq!(lees_zoals_sterklicht(&a[1]).5, 2);
    }

    /// ArtAddress zoals Sterklicht hem bouwt (nodes.rs, build_artaddress).
    fn address(bind: u8, kort: &str, lang: &str, universes: &[Option<u16>]) -> Vec<u8> {
        let mut p = vec![0u8; ADDRESS_LEN];
        p[0..8].copy_from_slice(ID);
        p[8..10].copy_from_slice(&0x6000u16.to_le_bytes());
        p[10..12].copy_from_slice(&14u16.to_be_bytes());
        p[12] = 0x7f;
        p[13] = bind;
        zet_tekst(&mut p[14..32], kort);
        zet_tekst(&mut p[32..96], lang);
        p[96..100].fill(0x7f);
        p[100..104].fill(0x7f);
        p[104] = 0x7f;
        p[105] = 0xff;
        let gekozen: Vec<(usize, u16)> =
            universes.iter().enumerate().filter_map(|(i, u)| u.map(|u| (i, u))).collect();
        if let Some(&(_, eerste)) = gekozen.first() {
            let blok = (eerste - 1) >> 4;
            let adres = blok << 4;
            p[12] = 0x80 | ((adres >> 8) & 0x7f) as u8;
            p[104] = 0x80 | ((adres >> 4) & 0x0f) as u8;
            for (i, u) in gekozen {
                p[100 + i] = 0x80 | ((u - 1) & 0x0f) as u8;
            }
        }
        p
    }

    #[test]
    fn address_universe_en_naam() {
        let c = config(&[1]);
        let p = address(1, "Podium links bove", "Brug", &[Some(18)]);
        let n = pas_address_toe(&p, &c).unwrap();
        assert_eq!(n.node.naam, "Brug");
        assert_eq!(n.uitgangen[0].universe, 18);
    }

    #[test]
    fn address_alleen_korte_naam() {
        let c = config(&[1]);
        let p = address(1, "Kort", "Podium links boven de brug", &[]);
        let n = pas_address_toe(&p, &c).unwrap();
        assert_eq!(n.node.naam, "Kort");
        assert_eq!(n.uitgangen[0].universe, 1);
    }

    #[test]
    fn address_zonder_wijziging_en_onzin() {
        let c = config(&[1]);
        let p = address(1, "Podium links bove", "Podium links boven de brug", &[Some(1)]);
        assert!(pas_address_toe(&p, &c).is_none());
        assert!(pas_address_toe(&p[..50], &c).is_none());
        let p = address(3, "x", "y", &[]);
        assert!(pas_address_toe(&p, &c).is_none(), "blok 3 bestaat niet");
    }

    #[test]
    fn address_tweede_blok_en_merge() {
        let c = config(&[1, 17]);
        let mut p = address(2, "", "", &[Some(20)]);
        p[106] = 0x10; // AcMergeLtp0
        let n = pas_address_toe(&p, &c).unwrap();
        assert_eq!(n.uitgangen[0].universe, 1);
        assert_eq!(n.uitgangen[1].universe, 20);
        assert_eq!(n.uitgangen[1].merge, Merge::Ltp);
    }
}
