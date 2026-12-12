//! DMX naar de USB-adapter sturen.
//!
//! uDMX (anyma, USB-ID 16c0:05dc): de adapter maakt zelf het DMX-signaal en
//! blijft de laatste stand herhalen. De node stuurt de kanalen met één
//! vendor control transfer: `bRequest` 2 (SetChannelRange), `wValue` = aantal
//! kanalen, `wIndex` = eerste kanaal (vanaf 0), data = de waarden.

use std::time::Duration;

use nusb::transfer::{ControlOut, ControlType, Recipient};
use nusb::MaybeFuture;

use crate::universe::KANALEN;

pub const UDMX_VID: u16 = 0x16c0;
pub const UDMX_PID: u16 = 0x05dc;
const UDMX_SET_CHANNEL_RANGE: u8 = 2;
const USB_TIMEOUT: Duration = Duration::from_millis(500);

pub trait Apparaat: Send {
    fn stuur(&mut self, kanalen: &[u8; KANALEN]) -> Result<(), String>;
    fn beschrijving(&self) -> String;
}

/// Een gevonden adapter, voor `sterklicht-node adapters` en om te openen.
#[derive(Debug, Clone)]
pub struct GevondenAdapter {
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

/// Alle aangesloten uDMX-adapters. Andere apparaten met hetzelfde gedeelde
/// USB-ID worden overgeslagen als hun productnaam bekend is en niet "uDMX" is.
pub fn zoek_udmx() -> Result<Vec<GevondenAdapter>, String> {
    let lijst = nusb::list_devices().wait().map_err(|e| format!("USB-lijst niet te lezen: {e}"))?;
    let mut gevonden: Vec<GevondenAdapter> = lijst
        .filter(|d| d.vendor_id() == UDMX_VID && d.product_id() == UDMX_PID)
        .filter(|d| d.product_string().is_none_or(|p| p.eq_ignore_ascii_case("udmx")))
        .map(|d| GevondenAdapter {
            usb_poort: usb_poort(&d),
            fabrikant: d.manufacturer_string().unwrap_or("").to_string(),
            product: d.product_string().unwrap_or("uDMX").to_string(),
            serienummer: d.serial_number().unwrap_or("").to_string(),
            info: d,
        })
        .collect();
    gevonden.sort_by(|a, b| a.usb_poort.cmp(&b.usb_poort));
    Ok(gevonden)
}

pub struct Udmx {
    apparaat: nusb::Device,
    poort: String,
}

impl Udmx {
    /// Opent de uDMX op `usb_poort`, of de eerste als die leeg is.
    pub fn open(usb_poort: &str) -> Result<Self, String> {
        let lijst = zoek_udmx()?;
        let keuze = if usb_poort.is_empty() {
            lijst.into_iter().next()
        } else {
            lijst.into_iter().find(|a| zelfde_poort(&a.usb_poort, usb_poort))
        };
        let Some(a) = keuze else {
            return Err(if usb_poort.is_empty() {
                "geen uDMX-adapter gevonden".into()
            } else {
                format!("geen uDMX-adapter op USB-poort {usb_poort}")
            });
        };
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
}
