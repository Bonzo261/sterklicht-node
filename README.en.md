# Sterklicht node

[Nederlands](README.md) · **English**

_Art-Net and sACN to DMX, on a Raspberry Pi._

A small Art-Net and sACN node for [Sterklicht](https://github.com/Bonzo261/sterklicht).
The Pi receives Art-Net and sACN over the network and sends out DMX through a USB-DMX
adapter. Made for a Raspberry Pi Zero W with a uDMX adapter; on a larger Pi you can
send two universes with two adapters.

Universes are numbered as in Sterklicht: universe 1 = Art-Net 0:0:0 = sACN 1.

## What it can do

- Receive Art-Net (ArtDmx) on UDP port 6454.
- Receive sACN (E1.31) on UDP port 5568, by multicast or straight to the IP address of
  the node. On by default; turn it off with `aan = false` under `[sacn]`.
- One or more outputs, each with its own universe and USB adapter.
- **Merge** two lighting desks at the same time: HTP (highest wins) or LTP (latest wins).
  A third Art-Net source is ignored, as Art-Net prescribes.
- **Priority** (sACN): only the sources with the highest priority count; with equal
  priority the merge applies. Art-Net counts as priority 100, the sACN default.
- **Failsafe** when the signal is lost: hold the last look or blackout.
- Packets that arrive late are dropped; missed packets are counted.
- Adapter unplugged and plugged in again? The node picks it up within two seconds.
- Settings in a single file, `sterklicht-node.toml`, on the SD card.
- **Web interface** in Sterklicht style at `http://<name-of-your-pi>.local`:
  - *Status*: whether Art-Net or sACN is coming in, from whom, packets per second, missed, adapter.
  - *Channels*: all 512 channels live, in % or 0–255, with a yellow outline on a change.
  - *Test*: set channels yourself, without a lighting desk. Stops by itself when you leave
    the screen (or after 15 seconds without a connection).
  - *Settings*: everything in the config file, including adding and removing outputs. Saving
    updates the file on the SD card (the comments stay) and restarts the node.
  - *Network*: Wi-Fi and Ethernet with their IP addresses, find and add Wi-Fi networks,
    DHCP or a fixed address for each connection (e.g. 2.0.0.10/8 for Art-Net).
  - *System*: version, IP address, temperature, memory, log, updates, restart.
  - Dutch or English: follows the language of your browser, or choose with the **EN**/**NL**
    button. The log, the config file and the command line are in Dutch.
  - Optional password (`wachtwoord` under `[node]`).

- **Wi-Fi from the config file**: fill in `[wifi]` on the SD card; the node adds the
  network to the Pi and then removes the password from the file.
- **Emergency hotspot**: if the node finds no network for a minute and a half, it creates
  its own Wi-Fi network with its own name (default password `sterklicht`). The web
  interface is then at `http://10.42.0.1`. After five minutes without use it tries the
  known networks again.

- **Found and set up from Sterklicht**: the node answers ArtPoll, so Sterklicht shows it
  under **Settings › Network › Art-Net nodes** with its name, IP address, universes and
  whether DMX is going out. With **Set up…** you change the name and the universes there
  (ArtAddress); the node saves that in the config file. Turn this off with
  `op_afstand_instellen = false` under `[artnet]`.

- **Pi Connect**: reach the Pi through [connect.raspberrypi.com](https://connect.raspberrypi.com),
  also from outside your own network (remote shell). Pair with one button in the web
  interface (System), or at first start with an auth key under `[pi_connect]` in the
  config file. Raspberry Pi OS Lite already includes `rpi-connect-lite`.

## Hardware

- Raspberry Pi Zero W (or Zero 2 W, 3, 4, 5).
- A **uDMX** adapter (anyma and clones, USB ID `16c0:05dc`). The adapter makes the DMX
  signal itself, so it is little work for the Pi.
- Or a **Martin M-DMX** or **Obsidian NX-DMX** (USB ID `11be:f0aa` or `11be:e1aa`): two
  DMX ports in one box (`adapter = "mdmx"`). Only one program at a time can use the box.
- Or a **SandBox UMX2** (Sand Network Systems, USB ID `0547:535a`): also two ports
  (`adapter = "umx2"`). This box has no firmware of its own; the node loads Sand's
  firmware into it at startup. For that, put `sbumx2.bix` from the SandNet installation on
  the boot partition, next to `sterklicht-node.toml`. That file belongs to Sand and is not
  in this package.
- Pi Zero W: the adapter goes through a micro-USB OTG adapter into the port marked
  **USB** (not PWR).

## Installing

1. Put Raspberry Pi OS Lite on the SD card with Raspberry Pi Imager. Fill in Wi-Fi, user
   name and SSH there. For the Zero W, choose the **32-bit** version.
2. From the latest **Release**, download the `.deb` file: `armhf` for the Zero W (and
   other 32-bit installations), `arm64` for 64-bit Raspberry Pi OS.
3. Copy it to the Pi and install it:

   ```sh
   sudo apt install ./sterklicht-node_*_armhf.deb
   ```

The installation enables the service, sets up the USB permissions and puts an example
`sterklicht-node.toml` on the boot partition (`/boot/firmware`) if there isn't one yet.
Then open `http://<name-of-your-pi>.local` (or the IP address) in your browser.

Updating: in the web interface under **System › Check for updates** (the Pi needs internet
access for this), or by hand: download the new `.deb` file and run `sudo apt install`.

## Settings

The config file is on the boot partition of the SD card, so you can also edit it on your
PC. See [packaging/sterklicht-node.toml](packaging/sterklicht-node.toml) for all options
(names and comments are in Dutch). After a change:

```sh
sudo systemctl restart sterklicht-node
```

In Sterklicht: **Settings › Network › Set up outputs…**, tick **Art-Net** or **sACN** and
choose **To one node** with the IP address of the Pi. Broadcast and multicast often work
poorly over Wi-Fi; sending to one node is more reliable.

### Testing sACN

In Sterklicht, turn **sACN** on and **Art-Net** off. The *Status* tab of the web interface
then shows "Receiving sACN", with the name and priority of the source. If both are on, you
see two sources and the node merges them, so you can't be sure that the light is responding
to sACN.

## Useful commands

```sh
sterklicht-node adapters            # which adapters are there, on which USB port
sudo systemctl stop sterklicht-node
sterklicht-node test 1=255 2=128    # set channels directly, without a lighting desk
sterklicht-node test 1=255 --adapter mdmx --aansluiting 2   # M-DMX/NX-DMX port 2, until Ctrl+C
sterklicht-node test 1=255 --adapter umx2 --firmware sbumx2.bix   # SandBox UMX2
sudo systemctl start sterklicht-node
journalctl -u sterklicht-node -f    # follow the log
```

## Two universes

Connect two uDMX adapters and use `sterklicht-node adapters` to see which USB ports they
are on. Then make two `[[uitgang]]` (output) blocks, each with its own `usb_poort` (USB
port) and `universe`. That way the outputs don't swap after a restart.

With an M-DMX, NX-DMX or UMX2 you need only one box: two blocks with `adapter = "mdmx"`
(or `"umx2"`), one with `aansluiting = 1` (DMX port) and the other with `aansluiting = 2`.

## Building

```sh
cargo test
cargo clippy --all-targets -- -D warnings
```

For the Pi (statically linked, no extra toolchain needed):

```sh
rustup target add arm-unknown-linux-musleabihf
CARGO_TARGET_ARM_UNKNOWN_LINUX_MUSLEABIHF_LINKER=rust-lld \
  cargo build --release --target arm-unknown-linux-musleabihf
cargo deb --no-build --target arm-unknown-linux-musleabihf
```

GitHub builds the `.deb` packages for `armhf` and `arm64` on every change to `main`. A
version tag (e.g. `v0.1.0`) publishes them as a release.

## Licence

GPL-3.0-or-later, the same as Sterklicht.
