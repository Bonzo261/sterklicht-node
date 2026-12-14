//! DMX naar de USB-adapter sturen.
//!
//! uDMX (anyma, USB-ID 16c0:05dc): de adapter maakt zelf het DMX-signaal en
//! blijft de laatste stand herhalen. De node stuurt de kanalen met één
//! vendor control transfer: `bRequest` 2 (SetChannelRange), `wValue` = aantal
//! kanalen, `wIndex` = eerste kanaal (vanaf 0), data = de waarden.
//!
//! Martin M-DMX (USB-ID 11be:f0aa) en Obsidian NX-DMX (11be:e1aa): twee
//! DMX-aansluitingen in één kastje. Per aansluiting gaat een blok van 576
//! bytes via een bulk-endpoint: negen pakketjes van 64 bytes, elk met het
//! eerste kanaal (vanaf 0, little-endian, 2 bytes) en dan 62 kanalen.
//! Let op: endpoint 0x04 is DMX-aansluiting 1 op het kastje, 0x02 is aansluiting 2. Het kastje
//! verwacht een doorlopende stroom, dus de node blijft steeds versturen.

use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use nusb::transfer::{Bulk, ControlIn, ControlOut, ControlType, Out, Recipient};
use nusb::MaybeFuture;

use crate::config::Adapter;
use crate::universe::KANALEN;

pub const UDMX_VID: u16 = 0x16c0;
pub const UDMX_PID: u16 = 0x05dc;
const UDMX_SET_CHANNEL_RANGE: u8 = 2;
const USB_TIMEOUT: Duration = Duration::from_millis(500);

pub const MDMX_VID: u16 = 0x11be;
/// Martin M-DMX en Obsidian NX-DMX (lsusb: "NX DMX2").
pub const MDMX_PIDS: [u16; 2] = [0xf0aa, 0xe1aa];
const MDMX_PAKKET: usize = 64;
const MDMX_KANALEN_PER_PAKKET: usize = 62;
const MDMX_PAKKETTEN: usize = 9;
const MDMX_TIMEOUT: Duration = Duration::from_millis(1000);

pub trait Apparaat: Send {
    fn stuur(&mut self, kanalen: &[u8; KANALEN]) -> Result<(), String>;
    fn beschrijving(&self) -> String;
    /// Moet elke verversing versturen, ook als er niets veranderde.
    fn doorlopend(&self) -> bool {
        false
    }
}

/// Een gevonden adapter, voor `sterklicht-node adapters` en om te openen.
#[derive(Debug, Clone)]
pub struct GevondenAdapter {
    pub soort: Adapter,
    pub usb_poort: String,
    pub fabrikant: String,
    pub product: String,
    pub serienummer: String,
    info: nusb::DeviceInfo,
}

fn usb_poort(info: &nusb::DeviceInfo) -> String {
    let keten: Vec<String> = info.port_chain().iter().map(|p| p.to_string()).collect();
    format!("{}-{}", normaliseer_bus(info.bus_id()), keten.join("."))
}

/// Linux geeft de bus als "001"; in sysfs en in het configbestand heet die "1".
fn normaliseer_bus(bus: &str) -> &str {
    let kort = bus.trim_start_matches('0');
    if kort.is_empty() {
        "0"
    } else {
        kort
    }
}

/// Vergelijkt twee USB-poorten, zodat "001-1.3" en "1-1.3" hetzelfde zijn.
pub fn zelfde_poort(a: &str, b: &str) -> bool {
    let splits = |p: &str| -> (String, String) {
        match p.trim().split_once('-') {
            Some((bus, rest)) => (normaliseer_bus(bus).to_string(), rest.to_string()),
            None => (p.trim().to_string(), String::new()),
        }
    };
    splits(a) == splits(b)
}

fn soort_van(d: &nusb::DeviceInfo) -> Option<Adapter> {
    if d.vendor_id() == UDMX_VID
        && d.product_id() == UDMX_PID
        && d.product_string().is_none_or(|p| p.eq_ignore_ascii_case("udmx"))
    {
        Some(Adapter::Udmx)
    } else if d.vendor_id() == MDMX_VID && MDMX_PIDS.contains(&d.product_id()) {
        Some(Adapter::Mdmx)
    } else if d.vendor_id() == crate::sandbox::UMX_VID && d.product_id() == crate::sandbox::UMX2_PID
    {
        Some(Adapter::Umx2)
    } else {
        None
    }
}

/// Alle aangesloten adapters die de node kent. Andere apparaten met het
/// gedeelde uDMX-ID worden overgeslagen als hun productnaam niet "uDMX" is.
pub fn zoek_adapters() -> Result<Vec<GevondenAdapter>, String> {
    let lijst = nusb::list_devices().wait().map_err(|e| format!("USB-lijst niet te lezen: {e}"))?;
    let mut gevonden: Vec<GevondenAdapter> = lijst
        .filter_map(|d| {
            let soort = soort_van(&d)?;
            let standaard = match soort {
                Adapter::Udmx => "uDMX",
                Adapter::Umx2 => "SandBox UMX2",
                _ => "M-DMX",
            };
            Some(GevondenAdapter {
                soort,
                usb_poort: usb_poort(&d),
                fabrikant: d.manufacturer_string().unwrap_or("").to_string(),
                product: d.product_string().unwrap_or(standaard).to_string(),
                serienummer: d.serial_number().unwrap_or("").to_string(),
                info: d,
            })
        })
        .collect();
    gevonden.sort_by(|a, b| a.usb_poort.cmp(&b.usb_poort));
    Ok(gevonden)
}

/// Kiest de adapter van deze soort op `usb_poort`, of de eerste als die leeg is.
pub fn kies_adapter(soort: Adapter, usb_poort: &str) -> Result<GevondenAdapter, String> {
    let naam = match soort {
        Adapter::Udmx => "uDMX",
        Adapter::Umx2 => "UMX2",
        _ => "M-DMX/NX-DMX",
    };
    let lijst = zoek_adapters()?.into_iter().filter(|a| a.soort == soort);
    let keuze = if usb_poort.is_empty() {
        lijst.into_iter().next()
    } else {
        lijst.into_iter().find(|a| zelfde_poort(&a.usb_poort, usb_poort))
    };
    keuze.ok_or_else(|| {
        if usb_poort.is_empty() {
            format!("geen {naam}-adapter gevonden")
        } else {
            format!("geen {naam}-adapter op USB-poort {usb_poort}")
        }
    })
}

impl GevondenAdapter {
    pub fn info(&self) -> &nusb::DeviceInfo {
        &self.info
    }

    /// Endpoints van interface 0, voor `sterklicht-node adapters`.
    pub fn endpoints(&self) -> Result<Vec<String>, String> {
        let apparaat = self.info.open().wait().map_err(|e| e.to_string())?;
        let config = apparaat.active_configuration().map_err(|e| e.to_string())?;
        let mut uit = Vec::new();
        for alt in config.interface_alt_settings() {
            for ep in alt.endpoints() {
                uit.push(format!(
                    "interface {} alt {}: endpoint 0x{:02x} {:?} {:?} max {}",
                    alt.interface_number(),
                    alt.alternate_setting(),
                    ep.address(),
                    ep.direction(),
                    ep.transfer_type(),
                    ep.max_packet_size()
                ));
            }
        }
        Ok(uit)
    }
}

pub struct Udmx {
    apparaat: nusb::Device,
    poort: String,
}

impl Udmx {
    /// Opent de uDMX op `usb_poort`, of de eerste als die leeg is.
    pub fn open(usb_poort: &str) -> Result<Self, String> {
        let a = kies_adapter(Adapter::Udmx, usb_poort)?;
        let apparaat = a.info.open().wait().map_err(|e| {
            format!("uDMX op {} niet te openen: {e} (rechten? zie de udev-regel)", a.usb_poort)
        })?;
        Ok(Self { apparaat, poort: a.usb_poort })
    }
}

impl Apparaat for Udmx {
    fn stuur(&mut self, kanalen: &[u8; KANALEN]) -> Result<(), String> {
        self.apparaat
            .control_out(
                ControlOut {
                    control_type: ControlType::Vendor,
                    recipient: Recipient::Device,
                    request: UDMX_SET_CHANNEL_RANGE,
                    value: KANALEN as u16,
                    index: 0,
                    data: kanalen,
                },
                USB_TIMEOUT,
            )
            .wait()
            .map_err(|e| format!("uDMX op {}: {e}", self.poort))
    }

    fn beschrijving(&self) -> String {
        format!("uDMX op USB-poort {}", self.poort)
    }
}

/// Geopende M-DMX-kastjes, zodat twee uitgangen (aansluiting 1 en 2) hetzelfde
/// kastje delen. Valt het kastje weg, dan verdwijnt het hier vanzelf zodra
/// beide uitgangen het loslaten.
static MDMX_OPEN: Mutex<Vec<(String, Weak<nusb::Interface>)>> = Mutex::new(Vec::new());

fn mdmx_interface(a: &GevondenAdapter) -> Result<Arc<nusb::Interface>, String> {
    let mut open = MDMX_OPEN.lock().unwrap();
    open.retain(|(_, w)| w.strong_count() > 0);
    if let Some(i) = open.iter().find(|(p, _)| p == &a.usb_poort).and_then(|(_, w)| w.upgrade()) {
        return Ok(i);
    }
    let apparaat = a.info.open().wait().map_err(|e| {
        format!("M-DMX op {} niet te openen: {e} (rechten? zie de udev-regel)", a.usb_poort)
    })?;
    let interface = apparaat
        .detach_and_claim_interface(0)
        .wait()
        .map_err(|e| format!("M-DMX op {}: interface bezet: {e}", a.usb_poort))?;
    // Zet de endpoints in een bekende begintoestand (ook na een eerder
    // afgebroken programma).
    if let Err(e) = interface.set_alt_setting(0).wait() {
        log::debug!("M-DMX alt setting 0: {e}");
    }
    mdmx_init(&interface);
    let interface = Arc::new(interface);
    open.push((a.usb_poort.clone(), Arc::downgrade(&interface)));
    Ok(interface)
}

/// Opstartreeks zoals in een opname van Onyx gezien (vendor requests 1, 0,
/// 19, 28 en 23). Zonder deze reeks neemt een vers aangesloten NX-DMX geen
/// DMX aan. Fouten worden alleen gelogd.
fn mdmx_init(i: &nusb::Interface) {
    let t = Duration::from_millis(500);
    let lees = |request: u8, index: u16, length: u16| {
        let r = i
            .control_in(
                ControlIn {
                    control_type: ControlType::Vendor,
                    recipient: Recipient::Device,
                    request,
                    value: 0,
                    index,
                    length,
                },
                t,
            )
            .wait();
        log::debug!("M-DMX init lees r={request} i=0x{index:04x}: {r:02x?}");
    };
    let schrijf = |request: u8, value: u16, index: u16| {
        let r = i
            .control_out(
                ControlOut {
                    control_type: ControlType::Vendor,
                    recipient: Recipient::Device,
                    request,
                    value,
                    index,
                    data: &[],
                },
                t,
            )
            .wait();
        log::debug!("M-DMX init schrijf r={request} v={value} i=0x{index:04x}: {r:?}");
        std::thread::sleep(Duration::from_millis(15));
    };
    let aanzetten = || {
        schrijf(28, 1, 0);
        schrijf(28, 1, 1);
        schrijf(28, 0, 0);
        schrijf(28, 0, 1);
    };
    lees(1, 0, 16);
    lees(0, 0, 16);
    lees(19, 0, 1);
    lees(19, 1, 1);
    aanzetten();
    schrijf(23, 0, 0x2000);
    schrijf(23, 0, 0x2001);
    aanzetten();
}

pub struct Mdmx {
    _interface: Arc<nusb::Interface>,
    endpoint: nusb::Endpoint<Bulk, Out>,
    poort: String,
    aansluiting: u8,
    product: String,
}

impl Mdmx {
    /// Opent aansluiting 1 of 2 van het kastje op `usb_poort` (leeg = het eerste).
    pub fn open(usb_poort: &str, aansluiting: u8) -> Result<Self, String> {
        let a = kies_adapter(Adapter::Mdmx, usb_poort)?;
        let interface = mdmx_interface(&a)?;
        let adres = mdmx_endpoint(aansluiting);
        let endpoint = interface.endpoint::<Bulk, Out>(adres).map_err(|e| {
            format!("M-DMX op {}: endpoint 0x{adres:02x} niet te openen: {e}", a.usb_poort)
        })?;
        Ok(Self {
            _interface: interface,
            endpoint,
            poort: a.usb_poort,
            aansluiting,
            product: a.product,
        })
    }
}

pub fn mdmx_endpoint(aansluiting: u8) -> u8 {
    if aansluiting == 2 {
        0x02
    } else {
        0x04
    }
}

/// Het blok van 576 bytes dat het kastje per aansluiting verwacht.
pub fn mdmx_blok(kanalen: &[u8; KANALEN]) -> Vec<u8> {
    let mut blok = vec![0u8; MDMX_PAKKET * MDMX_PAKKETTEN];
    for (i, pakket) in blok.chunks_mut(MDMX_PAKKET).enumerate() {
        let eerste = i * MDMX_KANALEN_PER_PAKKET;
        pakket[..2].copy_from_slice(&(eerste as u16).to_le_bytes());
        let tot = (eerste + MDMX_KANALEN_PER_PAKKET).min(KANALEN);
        if eerste < tot {
            pakket[2..2 + tot - eerste].copy_from_slice(&kanalen[eerste..tot]);
        }
    }
    blok
}

impl Apparaat for Mdmx {
    fn stuur(&mut self, kanalen: &[u8; KANALEN]) -> Result<(), String> {
        let klaar = self.endpoint.transfer_blocking(mdmx_blok(kanalen).into(), MDMX_TIMEOUT);
        klaar.status.map_err(|e| {
            let _ = self.endpoint.clear_halt().wait();
            format!("{} op {} aansluiting {}: {e}", self.product, self.poort, self.aansluiting)
        })
    }

    fn beschrijving(&self) -> String {
        format!(
            "{} op USB-poort {}, DMX-aansluiting {}",
            self.product, self.poort, self.aansluiting
        )
    }

    fn doorlopend(&self) -> bool {
        true
    }
}

/// Zonder hardware: logt hoogstens eens per seconde de eerste kanalen.
pub struct TestApparaat {
    universe: u16,
    vorige_log: Option<std::time::Instant>,
}

impl TestApparaat {
    pub fn new(universe: u16) -> Self {
        Self { universe, vorige_log: None }
    }
}

impl Apparaat for TestApparaat {
    fn stuur(&mut self, kanalen: &[u8; KANALEN]) -> Result<(), String> {
        let nu = std::time::Instant::now();
        if self.vorige_log.is_none_or(|t| nu.duration_since(t) >= Duration::from_secs(1)) {
            self.vorige_log = Some(nu);
            log::info!(
                "test-uitgang universe {}: kanaal 1-16 = {:?}",
                self.universe,
                &kanalen[..16]
            );
        }
        Ok(())
    }

    fn beschrijving(&self) -> String {
        format!("test-uitgang (geen hardware) universe {}", self.universe)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poorten_vergelijken() {
        assert!(zelfde_poort("001-1", "1-1"));
        assert!(zelfde_poort("1-1.3", "001-1.3"));
        assert!(!zelfde_poort("1-1.3", "1-1.4"));
        assert_eq!(normaliseer_bus("001"), "1");
        assert_eq!(normaliseer_bus("000"), "0");
    }

    #[test]
    fn mdmx_blok_indeling() {
        let mut k = [0u8; KANALEN];
        k[0] = 255;
        k[511] = 7;
        k[62] = 9;
        let b = mdmx_blok(&k);
        assert_eq!(b.len(), 576);
        assert_eq!(&b[..3], &[0, 0, 255]);
        // Tweede pakket begint bij kanaal 62 (vanaf 0), dus kanaal 63.
        assert_eq!(&b[64..67], &[62, 0, 9]);
        // Laatste pakket: eerste kanaal 496 = 0x01F0; kanaal 512 staat op plek 15.
        assert_eq!(&b[512..514], &[0xf0, 0x01]);
        assert_eq!(b[512 + 2 + 15], 7);
        assert!(b[512 + 2 + 16..].iter().all(|&x| x == 0));
        assert_eq!(mdmx_endpoint(1), 0x04);
        assert_eq!(mdmx_endpoint(2), 0x02);
    }
}
