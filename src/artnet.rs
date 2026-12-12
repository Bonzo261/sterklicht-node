//! Art-Net-pakketten lezen (Art-Net 4).
//!
//! Fase 1 gebruikt alleen ArtDmx. ArtPoll en ArtAddress worden herkend, zodat
//! ze in een volgende fase beantwoord kunnen worden.

/// UDP-poort van Art-Net.
pub const ARTNET_PORT: u16 = 6454;
const ID: &[u8; 8] = b"Art-Net\0";
const OP_POLL: u16 = 0x2000;
const OP_DMX: u16 = 0x5000;
const OP_SYNC: u16 = 0x5200;
const OP_ADDRESS: u16 = 0x6000;
const DMX_KOP: usize = 18;

/// Een ontvangen pakket.
#[derive(Debug, PartialEq, Eq)]
pub enum Pakket<'a> {
    Dmx(ArtDmx<'a>),
    Poll,
    Sync,
    Address,
    /// Wel Art-Net, maar een opcode die de node (nog) niet gebruikt.
    Overig(u16),
}

#[derive(Debug, PartialEq, Eq)]
pub struct ArtDmx<'a> {
    /// 0 = volgnummers uit, anders 1..=255.
    pub sequence: u8,
    /// 15-bits Port-Address (net, subnet, universe).
    pub port_address: u16,
    /// 2 t/m 512 kanalen.
    pub data: &'a [u8],
}

/// Leest een UDP-pakket. `None` als het geen (geldig) Art-Net is.
pub fn lees(buf: &[u8]) -> Option<Pakket<'_>> {
    if buf.len() < 10 || &buf[0..8] != ID {
        return None;
    }
    let opcode = u16::from_le_bytes([buf[8], buf[9]]);
    Some(match opcode {
        OP_DMX => Pakket::Dmx(lees_dmx(buf)?),
        OP_POLL => Pakket::Poll,
        OP_SYNC => Pakket::Sync,
        OP_ADDRESS => Pakket::Address,
        anders => Pakket::Overig(anders),
    })
}

fn lees_dmx(buf: &[u8]) -> Option<ArtDmx<'_>> {
    if buf.len() < DMX_KOP {
        return None;
    }
    let sequence = buf[12];
    let port_address = u16::from(buf[14]) | (u16::from(buf[15] & 0x7f) << 8);
    let lengte = usize::from(u16::from_be_bytes([buf[16], buf[17]]));
    if !(2..=512).contains(&lengte) || buf.len() < DMX_KOP + lengte {
        return None;
    }
    Some(ArtDmx { sequence, port_address, data: &buf[DMX_KOP..DMX_KOP + lengte] })
}

/// Zelfde opbouw als in Sterklicht (`build_artdmx`), voor tests.
#[cfg(test)]
pub fn bouw_dmx(port_address: u16, sequence: u8, data: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(DMX_KOP + data.len());
    p.extend_from_slice(ID);
    p.extend_from_slice(&OP_DMX.to_le_bytes());
    p.extend_from_slice(&14u16.to_be_bytes());
    p.push(sequence);
    p.push(0);
    p.push((port_address & 0xff) as u8);
    p.push(((port_address >> 8) & 0x7f) as u8);
    p.extend_from_slice(&(data.len() as u16).to_be_bytes());
    p.extend_from_slice(data);
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leest_artdmx() {
        let mut data = [0u8; 512];
        data[0] = 255;
        data[511] = 7;
        let p = bouw_dmx(0x0123, 42, &data);
        match lees(&p) {
            Some(Pakket::Dmx(d)) => {
                assert_eq!(d.sequence, 42);
                assert_eq!(d.port_address, 0x0123);
                assert_eq!(d.data.len(), 512);
                assert_eq!(d.data[0], 255);
                assert_eq!(d.data[511], 7);
            }
            anders => panic!("verwacht ArtDmx, kreeg {anders:?}"),
        }
    }

    #[test]
    fn kort_pakket_mag() {
        let p = bouw_dmx(0, 0, &[1, 2, 3, 4]);
        let Some(Pakket::Dmx(d)) = lees(&p) else { panic!() };
        assert_eq!(d.data, &[1, 2, 3, 4]);
    }

    #[test]
    fn afgekapt_of_vreemd_pakket_wordt_genegeerd() {
        let p = bouw_dmx(0, 0, &[0u8; 512]);
        assert_eq!(lees(&p[..100]), None);
        assert_eq!(lees(b"geen art-net"), None);
        assert_eq!(lees(&[]), None);
    }

    #[test]
    fn herkent_poll() {
        let mut p = Vec::from(&ID[..]);
        p.extend_from_slice(&OP_POLL.to_le_bytes());
        p.extend_from_slice(&[0, 14, 0, 0]);
        assert_eq!(lees(&p), Some(Pakket::Poll));
    }
}
