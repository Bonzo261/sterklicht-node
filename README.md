# Sterklicht node

**Nederlands** · [English](README.en.md)

_Art-Net en sACN naar DMX, op een Raspberry Pi._

Een kleine Art-Net- en sACN-node voor [Sterklicht](https://github.com/Bonzo261/sterklicht).
De Pi ontvangt Art-Net en sACN over het netwerk en stuurt DMX uit via een USB-DMX-adapter.
Gemaakt voor een Raspberry Pi Zero W met een uDMX-adapter; op een grotere Pi kun je
met twee adapters twee universes uitsturen.

Universes zijn genummerd zoals in Sterklicht: universe 1 = Art-Net 0:0:0 = sACN 1.

## Wat het kan

- Art-Net (ArtDmx) ontvangen op UDP-poort 6454.
- sACN (E1.31) ontvangen op UDP-poort 5568, via multicast of direct naar het IP van
  de node. Staat standaard aan; uitzetten kan met `aan = false` onder `[sacn]`.
- Eén of meer uitgangen, elk met een eigen universe en USB-adapter.
- **Merge** van twee lichttafels tegelijk: HTP (hoogste wint) of LTP (laatste wint).
  Een derde Art-Net-bron wordt genegeerd, zoals Art-Net voorschrijft.
- **Prioriteit** (sACN): alleen de bronnen met de hoogste prioriteit tellen mee; bij
  gelijke prioriteit geldt de merge. Art-Net telt als prioriteit 100, de standaard
  van sACN.
- **Failsafe** als het signaal wegvalt: laatste stand houden of blackout.
- Te laat aangekomen pakketten worden weggegooid; gemiste pakketten worden geteld.
- Adapter los en weer vast? De node pakt hem binnen twee seconden weer op.
- Instellingen in één bestand, `sterklicht-node.toml`, op de SD-kaart.
- **Webinterface** in Sterklicht-stijl op `http://<naam-van-de-pi>.local`:
  - *Status*: komt er Art-Net of sACN binnen, van wie, pakketten per seconde, gemist, adapter.
  - *Kanalen*: alle 512 kanalen live, in % of 0–255, met een gele rand bij een wijziging.
  - *Testen*: kanalen zelf zetten zonder lichttafel. Stopt vanzelf als je het scherm
    verlaat (of na 15 seconden zonder verbinding).
  - *Instellingen*: alles uit het configbestand, ook uitgangen erbij of eraf. Opslaan
    schrijft het bestand op de SD-kaart bij (uitleg blijft staan) en herstart de node.
  - *Netwerk*: wifi en ethernet met hun IP-adressen, wifi zoeken en toevoegen,
    per verbinding DHCP of een vast adres (bijv. 2.0.0.10/8 voor Art-Net).
  - *Systeem*: versie, IP, temperatuur, geheugen, logboek, herstarten.
  - Nederlands of Engels: volgt de taal van je browser, of kies zelf met de knop **EN**/**NL**.
    Het logboek en het configbestand blijven Nederlands.
  - Optioneel een wachtwoord (`wachtwoord` onder `[node]`).

- **Wifi uit het configbestand**: vul `[wifi]` in op de SD-kaart; de node zet het
  netwerk in de Pi en haalt het wachtwoord daarna uit het bestand.
- **Noodhotspot**: vindt de node anderhalve minuut geen netwerk, dan maakt hij een
  eigen wifi-netwerk met zijn naam (wachtwoord standaard `sterklicht`). De
  webinterface staat dan op `http://10.42.0.1`. Na vijf minuten zonder gebruik
  probeert hij de bekende netwerken opnieuw.

- **Gevonden en ingesteld vanuit Sterklicht**: de node antwoordt op ArtPoll, dus hij
  staat in Sterklicht bij **Beheer › Netwerk › Art-Net-nodes** met zijn naam, IP,
  universes en of er DMX uitgaat. Met **Instellen…** verander je daar de naam en de
  universes (ArtAddress); de node slaat dat op in het configbestand. Uitzetten kan
  met `op_afstand_instellen = false` onder `[artnet]`.

- **Pi Connect**: bij de Pi via [connect.raspberrypi.com](https://connect.raspberrypi.com),
  ook buiten het eigen netwerk (remote shell). Koppelen met één knop in de
  webinterface (Systeem), of bij de eerste start met een auth key onder
  `[pi_connect]` in het configbestand. Op Raspberry Pi OS Lite staat
  `rpi-connect-lite` er al op.

## Hardware

- Raspberry Pi Zero W (of Zero 2 W, 3, 4, 5).
- Een **uDMX**-adapter (anyma en klonen, USB-ID `16c0:05dc`). De adapter maakt
  zelf het DMX-signaal, dus de Pi heeft er weinig werk aan.
- Of een **Martin M-DMX** of **Obsidian NX-DMX** (USB-ID `11be:f0aa` of
  `11be:e1aa`): twee DMX-aansluitingen in één kastje (`adapter = "mdmx"`).
  Het kastje kan maar door één programma tegelijk gebruikt worden.
- Of een **SandBox UMX2** (Sand Network Systems, USB-ID `0547:535a`): ook twee
  aansluitingen (`adapter = "umx2"`). Dit kastje heeft geen eigen programma;
  de node laadt bij het opstarten de firmware van Sand erin. Zet daarvoor
  `sbumx2.bix` uit de SandNet-installatie op de bootpartitie, naast
  `sterklicht-node.toml`. Dat bestand is van Sand en zit niet in dit pakket.
- Pi Zero W: de adapter gaat via een micro-USB-OTG-verloopje in de poort met
  **USB** (niet PWR).

## Installeren

1. Zet Raspberry Pi OS Lite op de SD-kaart met Raspberry Pi Imager. Vul daar wifi,
   gebruikersnaam en SSH in. Kies voor de Zero W de **32-bit** versie.
2. Download bij de nieuwste **Release** het `.deb`-bestand: `armhf` voor de Zero W
   (en andere 32-bit installaties), `arm64` voor 64-bit Raspberry Pi OS.
3. Kopieer het naar de Pi en installeer:

   ```sh
   sudo apt install ./sterklicht-node_*_armhf.deb
   ```

De installatie zet de service aan, regelt de USB-rechten en zet een voorbeeld
`sterklicht-node.toml` op de bootpartitie (`/boot/firmware`) als die er nog niet is.
Open daarna `http://<naam-van-de-pi>.local` (of het IP-adres) in je browser.

Bijwerken: in de webinterface bij **Systeem › Zoeken naar updates** (de Pi heeft dan
internet nodig), of met de hand: nieuw `.deb`-bestand downloaden en `sudo apt install`.

## Instellen

Het configbestand staat op de bootpartitie van de SD-kaart, dus je kunt het ook
vanaf je pc bewerken. Zie [packaging/sterklicht-node.toml](packaging/sterklicht-node.toml)
voor alle opties met uitleg. Na een wijziging:

```sh
sudo systemctl restart sterklicht-node
```

In Sterklicht: **Beheer › Netwerk › Uitgangen instellen…**, vink **Art-Net** of **sACN** aan en kies
**Naar één node** met het IP-adres van de Pi. Over wifi gaan broadcast en multicast vaak slecht;
naar één node sturen werkt betrouwbaarder.

### sACN testen

Zet in Sterklicht **sACN** aan en **Art-Net** uit. Op het tabblad *Status* van de
webinterface staat dan "Ontvangt sACN", met de naam en prioriteit van de bron. Staan
ze allebei aan, dan zie je twee bronnen en voegt de node ze samen; je weet dan dus
niet zeker of de lamp op sACN reageert.

## Handige commando's

```sh
sterklicht-node adapters            # welke adapters zijn er, op welke USB-poort
sudo systemctl stop sterklicht-node
sterklicht-node test 1=255 2=128    # kanalen direct zetten, zonder lichttafel
sterklicht-node test 1=255 --adapter mdmx --aansluiting 2   # M-DMX/NX-DMX, tot Ctrl+C
sterklicht-node test 1=255 --adapter umx2 --firmware sbumx2.bix   # SandBox UMX2
sudo systemctl start sterklicht-node
journalctl -u sterklicht-node -f    # meekijken in het logboek
```

## Twee universes

Sluit twee uDMX-adapters aan en kijk met `sterklicht-node adapters` op welke
USB-poort ze zitten. Maak dan twee blokken `[[uitgang]]` met elk een eigen
`usb_poort` en `universe`. Zo wisselen de uitgangen niet om na een herstart.

Met een M-DMX, NX-DMX of UMX2 heb je maar één kastje nodig: twee blokken met
`adapter = "mdmx"` (of `"umx2"`), de ene met `aansluiting = 1` en de andere met
`aansluiting = 2`.

## Bouwen

```sh
cargo test
cargo clippy --all-targets -- -D warnings
```

Voor de Pi (statisch gelinkt, geen extra toolchain nodig):

```sh
rustup target add arm-unknown-linux-musleabihf
CARGO_TARGET_ARM_UNKNOWN_LINUX_MUSLEABIHF_LINKER=rust-lld \
  cargo build --release --target arm-unknown-linux-musleabihf
cargo deb --no-build --target arm-unknown-linux-musleabihf
```

GitHub bouwt bij elke wijziging op `main` de `.deb`-pakketten voor `armhf` en `arm64`. Een
versie-tag (bijv. `v0.1.0`) zet ze als release online.

## Licentie

GPL-3.0-or-later, net als Sterklicht.
