//! Eén universe: bronnen bijhouden, samenvoegen (merge) en de failsafe.

use std::net::IpAddr;
use std::time::{Duration, Instant};

use crate::config::{Failsafe, Merge, Uitgang};
use crate::sacn;

pub const KANALEN: usize = 512;
/// Art-Net 4: een node voegt hoogstens twee bronnen samen.
const MAX_ARTNET: usize = 2;
/// sACN kent geen vast maximum; dit houdt het werk op een Pi Zero beperkt.
const MAX_SACN: usize = 4;
/// Art-Net kent geen prioriteit en telt als de standaard van sACN.
const PRIORITEIT_ARTNET: u8 = 100;

/// Waaraan een bron herkend wordt. Een lichttafel die Art-Net én sACN stuurt,
/// telt als twee bronnen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BronId {
    ArtNet(IpAddr),
    /// De vaste ID (CID) van de sACN-afzender.
    Sacn([u8; 16]),
}

impl BronId {
    pub fn protocol(&self) -> &'static str {
        match self {
            BronId::ArtNet(_) => "Art-Net",
            BronId::Sacn(_) => "sACN",
        }
    }

    fn zelfde_protocol(&self, ander: &BronId) -> bool {
        matches!(self, BronId::ArtNet(_)) == matches!(ander, BronId::ArtNet(_))
    }
}

#[derive(Debug, Clone)]
pub struct Bron {
    pub id: BronId,
    pub ip: IpAddr,
    /// Naam die de bron meestuurt (alleen sACN).
    pub naam: String,
    /// Alleen de bronnen met de hoogste prioriteit tellen mee.
    pub prioriteit: u8,
    pub data: [u8; KANALEN],
    pub laatst: Instant,
    laatste_volgnummer: Option<u8>,
    pub pakketten: u64,
    /// Pakketten die tussendoor ontbraken (volgens de volgnummers).
    pub gemist: u64,
    /// Te laat aangekomen pakketten, die zijn weggegooid.
    pub verkeerde_volgorde: u64,
}

impl Bron {
    fn actief(&self, nu: Instant, timeout_artnet: Duration) -> bool {
        let timeout = match self.id {
            BronId::ArtNet(_) => timeout_artnet,
            BronId::Sacn(_) => sacn::BRON_TIMEOUT,
        };
        nu.saturating_duration_since(self.laatst) < timeout
    }
}

/// Wat er met een ontvangen pakket gebeurde.
#[derive(Debug, PartialEq, Eq)]
pub enum Ontvangst {
    Gebruikt,
    /// Een nieuwe bron, voor het logboek.
    NieuweBron,
    /// Te laat (lager volgnummer dan het vorige).
    TeLaat,
    /// Er zijn al te veel andere bronnen actief.
    TeVeelBronnen,
    /// De bron meldt dat hij stopt (alleen sACN).
    Gestopt,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Toestand {
    /// Nog nooit iets ontvangen.
    Wacht,
    Ontvangt,
    /// Signaal weg, laatste stand wordt vastgehouden.
    Houdt,
    /// Signaal weg, failsafe op blackout.
    Blackout,
}

pub struct Universe {
    pub merge: Merge,
    pub failsafe: Failsafe,
    pub failsafe_na: Duration,
    pub bron_timeout: Duration,
    pub bronnen: Vec<Bron>,
    laatste_uitvoer: [u8; KANALEN],
    laatste_pakket: Option<Instant>,
    /// Testwaarden uit de webinterface; gaan voor het netwerk zolang ze gelden.
    test: Option<([u8; KANALEN], Instant)>,
    /// Wat het laatst echt naar de adapter ging.
    pub verstuurd: [u8; KANALEN],
    /// Aantal keren dat er DMX naar de adapter ging.
    pub verzendingen: u64,
    /// Beschrijving van de geopende adapter, of `None`.
    pub adapter: Option<String>,
    /// Laatste foutmelding van de adapter.
    pub adapter_fout: Option<String>,
}

/// Zonder verversing vanuit de webinterface stopt de testmodus vanzelf.
pub const TEST_GELDIG: Duration = Duration::from_secs(15);

impl Universe {
    pub fn new(uitgang: &Uitgang, bron_timeout: Duration) -> Self {
        Self {
            merge: uitgang.merge,
            failsafe: uitgang.failsafe,
            failsafe_na: Duration::from_secs_f32(uitgang.failsafe_na_sec),
            bron_timeout,
            bronnen: Vec::new(),
            laatste_uitvoer: [0; KANALEN],
            laatste_pakket: None,
            test: None,
            verstuurd: [0; KANALEN],
            verzendingen: 0,
            adapter: None,
            adapter_fout: None,
        }
    }

    /// Verwerkt een ArtDmx-pakket voor deze universe.
    pub fn ontvang(&mut self, ip: IpAddr, sequence: u8, data: &[u8], nu: Instant) -> Ontvangst {
        self.ruim_op(nu);
        let Some((i, nieuw)) = self.zoek_of_maak(BronId::ArtNet(ip), ip, nu) else {
            return Ontvangst::TeVeelBronnen;
        };
        let bron = &mut self.bronnen[i];
        // Volgnummer 0 = de bron telt niet.
        if sequence != 0 {
            if let Some(oud) = bron.laatste_volgnummer {
                // Volgnummers lopen 1..=255 en dan weer 1.
                let verschil = volgnummer_afstand(oud, sequence);
                if verschil < 0 && verschil > -64 {
                    bron.verkeerde_volgorde += 1;
                    return Ontvangst::TeLaat;
                }
                if verschil > 1 {
                    bron.gemist += (verschil - 1) as u64;
                }
            }
            bron.laatste_volgnummer = Some(sequence);
        }
        self.bewaar(i, data, nieuw, nu)
    }

    /// Verwerkt een sACN-pakket voor deze universe.
    pub fn ontvang_sacn(&mut self, ip: IpAddr, dmx: &sacn::Dmx, nu: Instant) -> Ontvangst {
        self.ruim_op(nu);
        let id = BronId::Sacn(dmx.cid);
        if dmx.gestopt {
            // Komt drie keer; alleen de eerste keer is er nog een bron.
            let voor = self.bronnen.len();
            self.bronnen.retain(|b| b.id != id);
            return if self.bronnen.len() < voor { Ontvangst::Gestopt } else { Ontvangst::TeLaat };
        }
        let Some((i, nieuw)) = self.zoek_of_maak(id, ip, nu) else {
            return Ontvangst::TeVeelBronnen;
        };
        let bron = &mut self.bronnen[i];
        if let Some(oud) = bron.laatste_volgnummer {
            // Volgnummers lopen 0..=255 (E1.31, 6.7.2).
            let verschil = dmx.sequence.wrapping_sub(oud) as i8;
            if verschil == 0 {
                // Hetzelfde pakket nog eens, bijvoorbeeld via kabel én wifi.
                return Ontvangst::TeLaat;
            }
            if verschil < 0 && verschil > -20 {
                bron.verkeerde_volgorde += 1;
                return Ontvangst::TeLaat;
            }
            if verschil > 1 {
                bron.gemist += (verschil - 1) as u64;
            }
        }
        bron.laatste_volgnummer = Some(dmx.sequence);
        bron.ip = ip;
        bron.prioriteit = dmx.prioriteit;
        if bron.naam != dmx.naam {
            bron.naam.clone_from(&dmx.naam);
        }
        self.bewaar(i, dmx.data, nieuw, nu)
    }

    /// Plek van de bron in de lijst, en of hij nieuw is. `None` = geen plek meer.
    fn zoek_of_maak(&mut self, id: BronId, ip: IpAddr, nu: Instant) -> Option<(usize, bool)> {
        if let Some(i) = self.bronnen.iter().position(|b| b.id == id) {
            return Some((i, false));
        }
        let max = match id {
            BronId::ArtNet(_) => MAX_ARTNET,
            BronId::Sacn(_) => MAX_SACN,
        };
        if self.bronnen.iter().filter(|b| b.id.zelfde_protocol(&id)).count() >= max {
            return None;
        }
        self.bronnen.push(Bron {
            id,
            ip,
            naam: String::new(),
            prioriteit: PRIORITEIT_ARTNET,
            data: [0; KANALEN],
            laatst: nu,
            laatste_volgnummer: None,
            pakketten: 0,
            gemist: 0,
            verkeerde_volgorde: 0,
        });
        Some((self.bronnen.len() - 1, true))
    }

    fn bewaar(&mut self, i: usize, data: &[u8], nieuw: bool, nu: Instant) -> Ontvangst {
        let bron = &mut self.bronnen[i];
        bron.data[..data.len()].copy_from_slice(data);
        bron.data[data.len()..].fill(0);
        bron.laatst = nu;
        bron.pakketten += 1;
        self.laatste_pakket = Some(nu);
        if nieuw {
            Ontvangst::NieuweBron
        } else {
            Ontvangst::Gebruikt
        }
    }

    /// Haalt bronnen weg die te lang niets stuurden, en geeft ze terug.
    pub fn ruim_op(&mut self, nu: Instant) -> Vec<Bron> {
        let timeout = self.bron_timeout;
        self.bronnen.extract_if(.., |b| !b.actief(nu, timeout)).collect()
    }

    /// De bronnen die nu de uitvoer bepalen: actief en met de hoogste prioriteit.
    pub fn meetellend(&self, nu: Instant) -> Vec<&Bron> {
        let actief = || self.bronnen.iter().filter(|b| b.actief(nu, self.bron_timeout));
        let hoogste = actief().map(|b| b.prioriteit).max();
        actief().filter(|b| Some(b.prioriteit) == hoogste).collect()
    }

    /// Waarover het signaal binnenkomt, voor meldingen.
    pub fn signaal(&self) -> &'static str {
        let heeft = |p: &str| self.bronnen.iter().any(|b| b.id.protocol() == p);
        match (heeft("Art-Net"), heeft("sACN")) {
            (true, true) => "Art-Net en sACN",
            (true, false) => "Art-Net",
            (false, true) => "sACN",
            (false, false) => "signaal",
        }
    }

    pub fn toestand(&self, nu: Instant) -> Toestand {
        match self.laatste_pakket {
            None => Toestand::Wacht,
            Some(t) if nu.saturating_duration_since(t) < self.failsafe_na => Toestand::Ontvangt,
            Some(_) => match self.failsafe {
                Failsafe::Houden => Toestand::Houdt,
                Failsafe::Blackout => Toestand::Blackout,
            },
        }
    }

    /// Zet testwaarden (of `None` om te stoppen).
    pub fn zet_test(&mut self, kanalen: Option<[u8; KANALEN]>, nu: Instant) {
        self.test = kanalen.map(|k| (k, nu));
    }

    /// Is de testmodus actief?
    pub fn test_actief(&self, nu: Instant) -> bool {
        self.test.is_some_and(|(_, t)| nu.saturating_duration_since(t) < TEST_GELDIG)
    }

    /// De 512 kanalen die nu naar de adapter moeten.
    pub fn uitvoer(&mut self, nu: Instant) -> [u8; KANALEN] {
        if let Some((kanalen, t)) = self.test {
            if nu.saturating_duration_since(t) < TEST_GELDIG {
                return kanalen;
            }
            self.test = None;
        }
        match self.toestand(nu) {
            Toestand::Wacht => return [0; KANALEN],
            Toestand::Blackout => return [0; KANALEN],
            Toestand::Houdt => return self.laatste_uitvoer,
            Toestand::Ontvangt => {}
        }
        let actief = self.meetellend(nu);
        if actief.is_empty() {
            return self.laatste_uitvoer;
        }
        let uit = match self.merge {
            Merge::Htp => {
                let mut uit = [0u8; KANALEN];
                for b in &actief {
                    for (u, &w) in uit.iter_mut().zip(b.data.iter()) {
                        *u = (*u).max(w);
                    }
                }
                uit
            }
            Merge::Ltp => {
                actief.iter().max_by_key(|b| b.laatst).map(|b| b.data).unwrap_or([0; KANALEN])
            }
        };
        self.laatste_uitvoer = uit;
        uit
    }
}

/// Hoeveel stappen `nieuw` na `oud` komt, met volgnummers 1..=255 (0 wordt overgeslagen).
fn volgnummer_afstand(oud: u8, nieuw: u8) -> i32 {
    let mut d = i32::from(nieuw) - i32::from(oud);
    if d > 127 {
        d -= 255;
    } else if d < -127 {
        d += 255;
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn ip(n: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(2, 0, 0, n))
    }

    fn universe(merge: Merge, failsafe: Failsafe) -> Universe {
        let u = Uitgang { merge, failsafe, failsafe_na_sec: 2.0, ..Uitgang::default() };
        Universe::new(&u, Duration::from_secs(10))
    }

    #[test]
    fn wacht_geeft_nullen() {
        let mut u = universe(Merge::Htp, Failsafe::Houden);
        let nu = Instant::now();
        assert_eq!(u.toestand(nu), Toestand::Wacht);
        assert_eq!(u.uitvoer(nu), [0; KANALEN]);
    }

    #[test]
    fn een_bron_gaat_door() {
        let mut u = universe(Merge::Htp, Failsafe::Houden);
        let nu = Instant::now();
        assert_eq!(u.ontvang(ip(1), 1, &[10, 20, 30], nu), Ontvangst::NieuweBron);
        let uit = u.uitvoer(nu);
        assert_eq!(&uit[..4], &[10, 20, 30, 0]);
        assert_eq!(u.toestand(nu), Toestand::Ontvangt);
    }

    #[test]
    fn htp_neemt_hoogste() {
        let mut u = universe(Merge::Htp, Failsafe::Houden);
        let nu = Instant::now();
        u.ontvang(ip(1), 0, &[100, 0, 50], nu);
        u.ontvang(ip(2), 0, &[0, 200, 40], nu);
        assert_eq!(&u.uitvoer(nu)[..3], &[100, 200, 50]);
    }

    #[test]
    fn ltp_neemt_laatste() {
        let mut u = universe(Merge::Ltp, Failsafe::Houden);
        let t0 = Instant::now();
        u.ontvang(ip(1), 0, &[100, 100], t0);
        u.ontvang(ip(2), 0, &[5, 6], t0 + Duration::from_millis(10));
        assert_eq!(&u.uitvoer(t0 + Duration::from_millis(10))[..2], &[5, 6]);
    }

    #[test]
    fn derde_bron_wordt_geweigerd() {
        let mut u = universe(Merge::Htp, Failsafe::Houden);
        let nu = Instant::now();
        u.ontvang(ip(1), 0, &[1, 1], nu);
        u.ontvang(ip(2), 0, &[1, 1], nu);
        assert_eq!(u.ontvang(ip(3), 0, &[1, 1], nu), Ontvangst::TeVeelBronnen);
    }

    #[test]
    fn bron_verloopt_na_timeout() {
        let mut u = universe(Merge::Htp, Failsafe::Houden);
        let t0 = Instant::now();
        u.ontvang(ip(1), 0, &[1, 1], t0);
        u.ontvang(ip(2), 0, &[1, 1], t0 + Duration::from_secs(9));
        let weg = u.ruim_op(t0 + Duration::from_secs(11));
        assert_eq!(weg.iter().map(|b| b.ip).collect::<Vec<_>>(), vec![ip(1)]);
        assert_eq!(u.bronnen.len(), 1);
    }

    #[test]
    fn houden_bewaart_laatste_stand() {
        let mut u = universe(Merge::Htp, Failsafe::Houden);
        let t0 = Instant::now();
        u.ontvang(ip(1), 0, &[77, 88], t0);
        u.uitvoer(t0);
        let later = t0 + Duration::from_secs(30);
        assert_eq!(u.toestand(later), Toestand::Houdt);
        assert_eq!(&u.uitvoer(later)[..2], &[77, 88]);
    }

    #[test]
    fn blackout_na_failsafe_tijd() {
        let mut u = universe(Merge::Htp, Failsafe::Blackout);
        let t0 = Instant::now();
        u.ontvang(ip(1), 0, &[77, 88], t0);
        assert_eq!(&u.uitvoer(t0 + Duration::from_secs(1))[..2], &[77, 88]);
        assert_eq!(u.toestand(t0 + Duration::from_secs(3)), Toestand::Blackout);
        assert_eq!(u.uitvoer(t0 + Duration::from_secs(3)), [0; KANALEN]);
    }

    #[test]
    fn te_laat_pakket_wordt_weggegooid_en_gat_geteld() {
        let mut u = universe(Merge::Htp, Failsafe::Houden);
        let nu = Instant::now();
        u.ontvang(ip(1), 10, &[1, 1], nu);
        assert_eq!(u.ontvang(ip(1), 9, &[9, 9], nu), Ontvangst::TeLaat);
        assert_eq!(&u.uitvoer(nu)[..2], &[1, 1]);
        u.ontvang(ip(1), 13, &[2, 2], nu);
        assert_eq!(u.bronnen[0].gemist, 2);
        assert_eq!(u.bronnen[0].verkeerde_volgorde, 1);
    }

    #[test]
    fn testmodus_gaat_voor_en_verloopt() {
        let mut u = universe(Merge::Htp, Failsafe::Houden);
        let t0 = Instant::now();
        u.ontvang(ip(1), 0, &[10, 10], t0);
        let mut test = [0u8; KANALEN];
        test[0] = 200;
        u.zet_test(Some(test), t0);
        assert!(u.test_actief(t0));
        assert_eq!(u.uitvoer(t0)[0], 200);
        let later = t0 + TEST_GELDIG + Duration::from_secs(1);
        assert!(!u.test_actief(later));
        u.ontvang(ip(1), 0, &[10, 10], later);
        assert_eq!(u.uitvoer(later)[0], 10);
    }

    fn sacn(cid: u8, prioriteit: u8, sequence: u8, data: &[u8]) -> sacn::Dmx<'_> {
        sacn::Dmx {
            cid: [cid; 16],
            naam: format!("tafel {cid}"),
            prioriteit,
            sequence,
            universe: 1,
            gestopt: false,
            data,
        }
    }

    #[test]
    fn sacn_naast_artnet_van_hetzelfde_ip() {
        let mut u = universe(Merge::Htp, Failsafe::Houden);
        let nu = Instant::now();
        u.ontvang(ip(1), 1, &[100, 0], nu);
        let d = sacn(1, 100, 0, &[0, 200]);
        assert_eq!(u.ontvang_sacn(ip(1), &d, nu), Ontvangst::NieuweBron);
        assert_eq!(&u.uitvoer(nu)[..2], &[100, 200]);
        assert_eq!(u.signaal(), "Art-Net en sACN");
    }

    #[test]
    fn hoogste_prioriteit_wint_en_valt_terug() {
        let mut u = universe(Merge::Htp, Failsafe::Houden);
        let nu = Instant::now();
        u.ontvang_sacn(ip(1), &sacn(1, 100, 0, &[255]), nu);
        u.ontvang_sacn(ip(2), &sacn(2, 150, 0, &[10]), nu);
        assert_eq!(u.uitvoer(nu)[0], 10);
        assert_eq!(u.meetellend(nu).len(), 1);
        let stop = sacn::Dmx { gestopt: true, ..sacn(2, 150, 1, &[0]) };
        assert_eq!(u.ontvang_sacn(ip(2), &stop, nu), Ontvangst::Gestopt);
        assert_eq!(u.ontvang_sacn(ip(2), &stop, nu), Ontvangst::TeLaat);
        assert_eq!(u.uitvoer(nu)[0], 255);
    }

    #[test]
    fn sacn_gestopt_houdt_stand_tot_failsafe() {
        let mut u = universe(Merge::Htp, Failsafe::Blackout);
        let t0 = Instant::now();
        u.ontvang_sacn(ip(1), &sacn(1, 100, 0, &[80]), t0);
        assert_eq!(u.uitvoer(t0)[0], 80);
        let stop = sacn::Dmx { gestopt: true, ..sacn(1, 100, 1, &[0]) };
        u.ontvang_sacn(ip(1), &stop, t0);
        assert_eq!(u.uitvoer(t0 + Duration::from_secs(1))[0], 80);
        assert_eq!(u.uitvoer(t0 + Duration::from_secs(3))[0], 0);
    }

    #[test]
    fn sacn_volgnummers() {
        let mut u = universe(Merge::Htp, Failsafe::Houden);
        let nu = Instant::now();
        u.ontvang_sacn(ip(1), &sacn(1, 100, 255, &[1]), nu);
        // 0 is bij sACN een gewoon volgnummer.
        assert_eq!(u.ontvang_sacn(ip(1), &sacn(1, 100, 0, &[2]), nu), Ontvangst::Gebruikt);
        assert_eq!(u.ontvang_sacn(ip(1), &sacn(1, 100, 0, &[9]), nu), Ontvangst::TeLaat);
        assert_eq!(u.bronnen[0].verkeerde_volgorde, 0, "dubbel is niet te laat");
        assert_eq!(u.ontvang_sacn(ip(1), &sacn(1, 100, 250, &[9]), nu), Ontvangst::TeLaat);
        assert_eq!(u.bronnen[0].verkeerde_volgorde, 1);
        u.ontvang_sacn(ip(1), &sacn(1, 100, 3, &[3]), nu);
        assert_eq!(u.bronnen[0].gemist, 2);
        assert_eq!(u.uitvoer(nu)[0], 3);
        // Ver terug = de bron is opnieuw begonnen.
        assert_eq!(u.ontvang_sacn(ip(1), &sacn(1, 100, 200, &[4]), nu), Ontvangst::Gebruikt);
    }

    #[test]
    fn sacn_bron_verloopt_na_2_5_seconde() {
        let mut u = universe(Merge::Htp, Failsafe::Houden);
        let t0 = Instant::now();
        u.ontvang_sacn(ip(1), &sacn(1, 100, 0, &[1]), t0);
        assert!(u.ruim_op(t0 + Duration::from_millis(2400)).is_empty());
        assert_eq!(u.ruim_op(t0 + Duration::from_millis(2500)).len(), 1);
    }

    #[test]
    fn volgnummer_rond_255() {
        assert_eq!(volgnummer_afstand(255, 1), 1);
        assert_eq!(volgnummer_afstand(1, 255), -1);
        assert_eq!(volgnummer_afstand(250, 3), 8);
        let mut u = universe(Merge::Htp, Failsafe::Houden);
        let nu = Instant::now();
        u.ontvang(ip(1), 255, &[1, 1], nu);
        assert_eq!(u.ontvang(ip(1), 1, &[2, 2], nu), Ontvangst::Gebruikt);
        assert_eq!(u.bronnen[0].gemist, 0);
    }
}
