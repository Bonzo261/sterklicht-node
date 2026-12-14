//! SandBox UMX2 (Sand Network Systems, USB-ID 0547:535a).
//!
//! In het kastje zit een Cypress EZ-USB FX: een 8051 met USB, zonder eigen
//! programma. De node laadt bij het openen de firmware van Sand
//! (`sbumx2.bix`, uit de SandNet-installatie; die zit niet in deze repo) in
//! het werkgeheugen en praat daarna met die firmware via bulk-endpoint 0x02.
//!
//! Wat de firmware verstaat (teruggelezen uit `sbumx2.bix`), pakketjes van
//! maximaal 64 bytes; de onderste 4 bits van byte 0 zijn het commando:
//!
//! - **3, poort instellen**: `[3, 0, poort, aan, uitgang, opties, timing, 0]`.
//!   `poort` 0 of 1, `aan` 0 = uit, `uitgang` 1 = DMX uit (0 = DMX in),
//!   `opties` bit 1 en 2 = terminatie/doorlus, `timing` 0 = standaard.
//! - **6, kanalen schrijven**: `[6, n+3 | vlaggen, poort, vanaf_laag, vanaf_hoog, n bytes]`.
//!   Vlag 0x40 = in de achterste buffer schrijven, 0x80 = daarna de buffers
//!   omwisselen bij het begin van het volgende DMX-frame. Het kastje herhaalt
//!   zelf steeds de voorste buffer (512 kanalen).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use nusb::transfer::{Bulk, ControlOut, ControlType, Out, Recipient};
use nusb::MaybeFuture;

use crate::config::Adapter;
use crate::uitvoer::{kies_adapter, Apparaat};
use crate::universe::KANALEN;

pub const UMX_VID: u16 = 0x0547;
/// UMX2; de UMX4 (0x5359) heeft andere firmware en is niet getest.
pub const UMX2_PID: u16 = 0x535a;
pub const FIRMWARE_NAAM: &str = "sbumx2.bix";

/// EZ-USB: vendor request om het werkgeheugen te schrijven, en het register
/// waarmee de 8051 stil wordt gezet.
const EZUSB_LAAD: u8 = 0xa0;
const EZUSB_CPUCS: u16 = 0x7f92;
/// Alleen het interne geheugen van de chip (code en variabelen).
const GEHEUGEN: usize = 0x2000;
const STUK: usize = 512;

const EP_UIT: u8 = 0x02;
const PAKKET: usize = 64;
const KOP: usize = 5;
const PER_PAKKET: usize = PAKKET - KOP; // 59 kanalen
const TIMEOUT: Duration = Duration::from_millis(500);

/// Mappen waar de node naar `sbumx2.bix` zoekt (naast het configbestand,
/// de bootpartitie, de installatiemap).
static FIRMWARE_MAPPEN: OnceLock<Vec<PathBuf>> = OnceLock::new();

pub fn zet_firmware_mappen(mappen: Vec<PathBuf>) {
    let _ = FIRMWARE_MAPPEN.set(mappen);
}

/// Een expliciet gekozen bestand (voor `test --firmware`).
static FIRMWARE_BESTAND: OnceLock<PathBuf> = OnceLock::new();

pub fn zet_firmware_bestand(pad: PathBuf) {
    let _ = FIRMWARE_BESTAND.set(pad);
}

fn zoek_firmware() -> Result<PathBuf, String> {
    if let Some(p) = FIRMWARE_BESTAND.get() {
        return Ok(p.clone());
    }
    let standaard = vec![
        PathBuf::from("/boot/firmware"),
        PathBuf::from("/boot"),
        PathBuf::from("/usr/share/sterklicht-node"),
        PathBuf::from("."),
    ];
    let mappen = FIRMWARE_MAPPEN.get().unwrap_or(&standaard);
    for map in mappen.iter().chain(standaard.iter()) {
        if let Ok(lijst) = std::fs::read_dir(map) {
            for f in lijst.flatten() {
                if f.file_name().to_string_lossy().eq_ignore_ascii_case(FIRMWARE_NAAM) {
                    return Ok(f.path());
                }
            }
        }
    }
    Err(format!(
        "firmware {FIRMWARE_NAAM} niet gevonden: zet hem (uit de SandNet-installatie) op de bootpartitie naast sterklicht-node.toml"
    ))
}

/// Het deel van de firmware dat in de chip moet.
pub fn lees_firmware(pad: &Path) -> Result<Vec<u8>, String> {
    let mut data =
        std::fs::read(pad).map_err(|e| format!("{} niet te lezen: {e}", pad.display()))?;
    if data.len() < 0x100 || data[0] != 0x02 {
        return Err(format!("{} lijkt geen UMX-firmware", pad.display()));
    }
    data.truncate(GEHEUGEN);
    Ok(data)
}

fn schrijf_geheugen(i: &nusb::Interface, adres: u16, data: &[u8]) -> Result<(), String> {
    i.control_out(
        ControlOut {
            control_type: ControlType::Vendor,
            recipient: Recipient::Device,
            request: EZUSB_LAAD,
            value: adres,
            index: 0,
            data,
        },
        Duration::from_secs(1),
    )
    .wait()
    .map_err(|e| format!("firmware laden mislukt bij 0x{adres:04x}: {e}"))
}

fn laad_firmware(i: &nusb::Interface, firmware: &[u8]) -> Result<(), String> {
    schrijf_geheugen(i, EZUSB_CPUCS, &[1])?;
    for (n, stuk) in firmware.chunks(STUK).enumerate() {
        schrijf_geheugen(i, (n * STUK) as u16, stuk)?;
    }
    schrijf_geheugen(i, EZUSB_CPUCS, &[0])?;
    std::thread::sleep(Duration::from_millis(300));
    Ok(())
}

/// Kiest de alternate setting waarin endpoint 0x02 een bulk-uitgang is.
fn kies_alt(i: &nusb::Interface) -> Option<u8> {
    i.descriptors().find_map(|d| {
        d.endpoints()
            .any(|e| {
                e.address() == EP_UIT && e.transfer_type() == nusb::descriptors::TransferType::Bulk
            })
            .then(|| d.alternate_setting())
    })
}

struct Kastje {
    interface: nusb::Interface,
    endpoint: Mutex<nusb::Endpoint<Bulk, Out>>,
}

impl Kastje {
    fn stuur(&self, pakket: &[u8]) -> Result<(), String> {
        let mut ep = self.endpoint.lock().unwrap();
        let klaar = ep.transfer_blocking(pakket.to_vec().into(), TIMEOUT);
        klaar.status.map_err(|e| {
            let _ = ep.clear_halt().wait();
            e.to_string()
        })
    }
}

static OPEN: Mutex<Vec<(String, Weak<Kastje>)>> = Mutex::new(Vec::new());

fn open_kastje(a: &crate::uitvoer::GevondenAdapter) -> Result<Arc<Kastje>, String> {
    let mut open = OPEN.lock().unwrap();
    open.retain(|(_, w)| w.strong_count() > 0);
    if let Some(k) = open.iter().find(|(p, _)| p == &a.usb_poort).and_then(|(_, w)| w.upgrade()) {
        return Ok(k);
    }
    let firmware = lees_firmware(&zoek_firmware()?)?;
    let apparaat = a.info().open().wait().map_err(|e| {
        format!("UMX2 op {} niet te openen: {e} (rechten? zie de udev-regel)", a.usb_poort)
    })?;
    let interface = apparaat
        .detach_and_claim_interface(0)
        .wait()
        .map_err(|e| format!("UMX2 op {}: interface bezet: {e}", a.usb_poort))?;
    laad_firmware(&interface, &firmware)?;
    let alt = kies_alt(&interface)
        .ok_or_else(|| format!("UMX2 op {}: geen bulk-endpoint 0x02", a.usb_poort))?;
    if interface.get_alt_setting() != alt {
        interface
            .set_alt_setting(alt)
            .wait()
            .map_err(|e| format!("UMX2 op {}: alt setting {alt}: {e}", a.usb_poort))?;
    }
    let endpoint = interface
        .endpoint::<Bulk, Out>(EP_UIT)
        .map_err(|e| format!("UMX2 op {}: endpoint 0x02: {e}", a.usb_poort))?;
    log::info!("UMX2 op {}: firmware geladen, alt setting {alt}", a.usb_poort);
    let k = Arc::new(Kastje { interface, endpoint: Mutex::new(endpoint) });
    open.push((a.usb_poort.clone(), Arc::downgrade(&k)));
    Ok(k)
}

/// Commando 3: poort als DMX-uitgang aanzetten (standaardtiming, zonder opties).
pub fn poort_aan(poort: u8) -> [u8; 8] {
    [3, 0, poort, 1, 1, 0, 0, 0]
}

/// Commando 6-pakketten voor één frame: alles in de achterste buffer, het
/// laatste pakket wisselt de buffers om.
pub fn frame_pakketten(poort: u8, kanalen: &[u8; KANALEN]) -> Vec<Vec<u8>> {
    let stukken: Vec<(usize, &[u8])> =
        kanalen.chunks(PER_PAKKET).enumerate().map(|(n, s)| (n * PER_PAKKET, s)).collect();
    let laatste = stukken.len() - 1;
    stukken
        .into_iter()
        .enumerate()
        .map(|(i, (vanaf, data))| {
            let mut vlaggen = 0x40;
            if i == laatste {
                vlaggen |= 0x80;
            }
            let mut p = Vec::with_capacity(KOP + data.len());
            p.push(6);
            p.push((data.len() as u8 + 3) | vlaggen);
            p.push(poort);
            p.extend_from_slice(&(vanaf as u16).to_le_bytes());
            p.extend_from_slice(data);
            p
        })
        .collect()
}

pub struct Umx2 {
    kastje: Arc<Kastje>,
    poort: String,
    aansluiting: u8,
}

impl Umx2 {
    /// Opent aansluiting 1 of 2 van de UMX2 op `usb_poort` (leeg = de eerste).
    pub fn open(usb_poort: &str, aansluiting: u8) -> Result<Self, String> {
        let a = kies_adapter(Adapter::Umx2, usb_poort)?;
        let kastje = open_kastje(&a)?;
        kastje
            .stuur(&poort_aan(aansluiting - 1))
            .map_err(|e| format!("UMX2 op {}: poort {aansluiting} aanzetten: {e}", a.usb_poort))?;
        let _ = &kastje.interface;
        Ok(Self { kastje, poort: a.usb_poort, aansluiting })
    }
}

impl Apparaat for Umx2 {
    fn stuur(&mut self, kanalen: &[u8; KANALEN]) -> Result<(), String> {
        for p in frame_pakketten(self.aansluiting - 1, kanalen) {
            self.kastje.stuur(&p).map_err(|e| {
                format!("UMX2 op {} aansluiting {}: {e}", self.poort, self.aansluiting)
            })?;
        }
        Ok(())
    }

    fn beschrijving(&self) -> String {
        format!("SandBox UMX2 op USB-poort {}, DMX-aansluiting {}", self.poort, self.aansluiting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pakketten_voor_een_frame() {
        let mut k = [0u8; KANALEN];
        k[0] = 255;
        k[59] = 7;
        k[511] = 9;
        let p = frame_pakketten(1, &k);
        assert_eq!(p.len(), 9, "8 x 59 + 40");
        assert_eq!(&p[0][..6], &[6, 0x40 | 62, 1, 0, 0, 255]);
        assert_eq!(p[0].len(), 64);
        assert_eq!(&p[1][..6], &[6, 0x40 | 62, 1, 59, 0, 7]);
        let l = &p[8];
        assert_eq!(l.len(), 5 + 40);
        assert_eq!(&l[..5], &[6, 0xc0 | 43, 1, (472 & 0xff) as u8, 1]);
        assert_eq!(*l.last().unwrap(), 9);
        assert_eq!(poort_aan(0), [3, 0, 0, 1, 1, 0, 0, 0]);
    }

    #[test]
    fn geen_firmware_geeft_melding() {
        assert!(lees_firmware(Path::new("/bestaat/niet.bix")).is_err());
    }
}
