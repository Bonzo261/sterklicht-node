"use strict";
// Taal van de webinterface: Nederlands of Engels.
//
// De Nederlandse tekst staat gewoon in index.html, app.js en de Rust-code en is
// meteen de sleutel in deze lijst. Ontbreekt een vertaling, dan zie je dus
// Nederlands. Engels: Britse spelling en dezelfde termen als Sterklicht.
// Nieuwe tekst toegevoegd? `cargo test` zegt het als hij hier nog niet staat.

const EN = {
  // Kop en tabbladen
  "Schermen": "Screens",
  "Status": "Status",
  "Kanalen": "Channels",
  "Testen": "Test",
  "Netwerk": "Network",
  "Instellingen": "Settings",
  "Systeem": "System",
  "Verbinden…": "Connecting…",
  "Geen verbinding met de node": "No connection to the node",

  // Status
  "Wacht op signaal…": "Waiting for signal…",
  "Ontvangt signaal": "Receiving signal",
  "Signaal weg: laatste stand blijft": "Signal lost: holding the last look",
  "Signaal weg: blackout": "Signal lost: blackout",
  "Ontvangt {wat}": "Receiving {wat}",
  " en ": " and ",
  "Signaal net gestopt": "Signal just stopped",
  "sACN, prioriteit {n}": "sACN, priority {n}",
  "{n} bronnen sturen naar deze universe; ze worden samengevoegd ({merge}).":
    "{n} sources are sending to this universe; they are being merged ({merge}).",
  "{bron} ({protocol}) telt niet mee: een andere bron heeft een hogere prioriteit.":
    "{bron} ({protocol}) is ignored: another source has a higher priority.",
  "{ip} stuurt maar {n} pakketten per seconde (Sterklicht stuurt er 44). Wifi te druk?":
    "{ip} is sending only {n} packets per second (Sterklicht sends 44). Is the Wi-Fi too busy?",
  "TESTEN": "TEST",
  "Merge ": "Merge ",
  "Failsafe ": "Failsafe ",
  "houden": "hold",
  "blackout": "blackout",
  "Naar adapter ": "To adapter ",
  "Geen adapter": "No adapter",
  "Bron": "Source",
  "Via": "Via",
  "Pakketten/s": "Packets/s",
  "Gemist": "Missed",
  "Te laat": "Late",
  "Laatste": "Last",
  "Er stuurt nu geen lichttafel. Kies in Sterklicht bij Beheer › Netwerk Art-Net of sACN ‘Naar één node’ met het IP-adres van deze Pi.":
    "No lighting desk is sending right now. In Sterklicht, go to Settings › Network and choose ‘To one node’ under Art-Net or sACN, with the IP address of this Pi.",
  "sACN werkt niet: {fout}": "sACN is not working: {fout}",

  // Kanalen
  "Wat er nu echt naar de adapter gaat.": "What is really going to the adapter right now.",
  "Vastzetten": "Freeze",
  "Vastgezet": "Frozen",
  "Een gele rand = net veranderd.": "A yellow outline = just changed.",

  // Testen
  "Kanalen zelf zetten, zonder lichttafel. Zolang dit scherm open is gaat testen voor de lichttafel.":
    "Set channels yourself, without a lighting desk. While this screen is open, testing overrides the desk.",
  "Vanaf kanaal": "From channel",
  "Alles vol": "All full",
  "Alles 50%": "All 50%",
  "Alles uit": "All off",
  "Testen starten": "Start test",
  "Stoppen, terug naar de lichttafel": "Stop, back to the desk",
  "Kanaal {n}": "Channel {n}",
  "Vol": "Full",
  "Uit": "Off",

  // Netwerk
  "Aansluitingen": "Network ports",
  "Vernieuwen": "Refresh",
  "Wifi toevoegen": "Add Wi-Fi",
  "Zoeken": "Search",
  "Netwerknaam": "Network name",
  "Wachtwoord": "Password",
  "leeg = open netwerk": "empty = open network",
  "Opslaan": "Save",
  "Opslaan en verbinden": "Save and connect",
  "Opgeslagen netwerken gebruikt de Pi vanzelf zodra ze in de buurt zijn, bijvoorbeeld de wifi van het theater.":
    "The Pi uses saved networks by itself as soon as they are in range, for example the theatre's Wi-Fi.",
  "Opgeslagen verbindingen": "Saved connections",
  "Let op: pas je de verbinding aan waarover je nu met de node praat, dan kan de webinterface even wegvallen. Kom je er niet meer in, dan maakt de node na anderhalve minuut zonder netwerk zijn eigen wifi-netwerk (noodhotspot) en bereik je hem op":
    "Note: if you change the connection you are using to reach the node, the web interface may drop out for a moment. If you can't get back in, the node creates its own Wi-Fi network (emergency hotspot) after a minute and a half without a network. You can then reach it at",
  "Wifi": "Wi-Fi",
  "Ethernet": "Ethernet",
  "Verbonden": "Connected",
  "Niet verbonden": "Not connected",
  "Niet beschikbaar": "Not available",
  "Niet beheerd": "Not managed",
  "Netwerk niet te lezen: {fout}": "Can't read the network: {fout}",
  "Noodhotspot staat aan: wifi “{naam}”, adres http://10.42.0.1":
    "The emergency hotspot is on: Wi-Fi “{naam}”, address http://10.42.0.1",
  "Hotspot uit": "Turn hotspot off",
  "Noodhotspot": "Emergency hotspot",
  "Gateway {ip}": "Gateway {ip}",
  "Geen wifi of ethernet gevonden.": "No Wi-Fi or Ethernet found.",
  "Nog geen opgeslagen verbindingen.": "No saved connections yet.",
  "Vast: {adres}": "Fixed: {adres}",
  "Vast: {adres}, gateway {gateway}": "Fixed: {adres}, gateway {gateway}",
  "Automatisch (DHCP)": "Automatic (DHCP)",
  "netwerk {ssid}": "network {ssid}",
  "actief op {naam}": "active on {naam}",
  "Verbinden": "Connect",
  "IP-adres": "IP address",
  "Verwijderen": "Delete",
  "Verbinding “{naam}” verwijderen?": "Delete the connection “{naam}”?",
  " Deze verbinding is nu actief; de webinterface kan wegvallen.":
    " This connection is active now; the web interface may drop out.",
  "leeg = geen": "empty = none",
  " Vast IP-adres": " Fixed IP address",
  "Adres/lengte": "Address/length",
  "Gateway": "Gateway",
  "DNS": "DNS",
  " Meteen toepassen": " Apply now",
  "Deze verbinding is actief. Als je hierover met de node praat, kan de webinterface wegvallen. Doorgaan?":
    "This connection is active. If you are using it to reach the node, the web interface may drop out. Continue?",
  "Opgeslagen.": "Saved.",
  "Art-Net gebruikt vaak 2.x.x.x met lengte 8, bijvoorbeeld 2.0.0.10/8.":
    "Art-Net often uses 2.x.x.x with length 8, for example 2.0.0.10/8.",
  "Zoeken…": "Searching…",
  "Zoeken lukt niet: {fout}": "Search failed: {fout}",
  "Geen netwerken gevonden.": "No networks found.",
  "wachtwoord": "password",
  "open netwerk": "open network",
  "De Pi schakelt nu over naar dit netwerk. Zit je zelf via wifi op de node, dan valt de webinterface weg; zoek hem dan op in het nieuwe netwerk. Doorgaan?":
    "The Pi will now switch to this network. If you are on the node's Wi-Fi yourself, the web interface will drop out; look for it on the new network. Continue?",
  "“{ssid}” opgeslagen; de Pi verbindt…": "“{ssid}” saved; the Pi is connecting…",
  "“{ssid}” opgeslagen.": "“{ssid}” saved.",

  // Instellingen
  "Configbestand downloaden": "Download config file",
  "Node": "Node",
  "Naam": "Name",
  "Wachtwoord webinterface": "Web interface password",
  "ongewijzigd laten": "leave unchanged",
  "Geen wachtwoord": "No password",
  "Art-Net en sACN": "Art-Net and sACN",
  "Luisteren op IP": "Listen on IP",
  "Ook sACN (E1.31) ontvangen": "Also receive sACN (E1.31)",
  "Art-Net-bron vergeten na (s)": "Forget Art-Net source after (s)",
  "Naam en universes instelbaar vanuit Sterklicht": "Name and universes can be set from Sterklicht",
  "Poort webinterface": "Web interface port",
  "Noodhotspot als er geen netwerk is": "Emergency hotspot when there is no network",
  "Wachtwoord noodhotspot": "Emergency hotspot password",
  "De hotspot heet zoals de node. Wifi-netwerken en IP-adressen stel je in bij":
    "The hotspot has the same name as the node. You set Wi-Fi networks and IP addresses under",
  "Pi Connect": "Pi Connect",
  "Pi Connect aan bij het opstarten": "Turn on Pi Connect at startup",
  "Gebruiker": "User",
  "eerste gewone gebruiker": "first regular user",
  "Koppelen en status vind je bij": "You find pairing and status under",
  "+ Uitgang": "+ Output",
  "Opslaan en herstarten": "Save and restart",
  "Eerste die gevonden wordt": "First one found",
  "{poort} (niet aangesloten)": "{poort} (not connected)",
  "Test (geen hardware)": "Test (no hardware)",
  "DMX-aansluiting": "DMX port",
  "Uitgang {n}": "Output {n}",
  "Universe": "Universe",
  "Adapter": "Adapter",
  "USB-poort": "USB port",
  "Twee lichttafels": "Two lighting desks",
  "HTP: hoogste wint": "HTP: highest wins",
  "LTP: laatste wint": "LTP: latest wins",
  "Signaal weg": "Signal lost",
  "Laatste stand houden": "Hold the last look",
  "Blackout": "Blackout",
  "Na (s)": "After (s)",
  "Verversing (Hz)": "Refresh rate (Hz)",
  "Weghalen": "Remove",
  "Er moet minstens één uitgang zijn.": "There must be at least one output.",
  "Instellingen niet te laden: {fout}": "Can't load the settings: {fout}",
  "Er is een wachtwoord ingesteld.": "A password is set.",
  "Nu zonder wachtwoord.": "No password at the moment.",
  "Opgeslagen. De node herstart…": "Saved. The node is restarting…",
  "Opgeslagen. De webinterface komt terug op poort {poort}.": "Saved. The web interface will come back on port {poort}.",
  "Opgeslagen en herstart.": "Saved and restarted.",

  // Systeem
  "Zoeken naar updates": "Check for updates",
  "Node herstarten": "Restart node",
  "Pi herstarten": "Restart Pi",
  "Op afstand bij de Pi (remote shell), ook als je niet in hetzelfde netwerk zit.":
    "Reach the Pi remotely (remote shell), even when you are not on the same network.",
  "Logboek": "Log",
  "Versie": "Version",
  "Model": "Model",
  "Hostnaam": "Host name",
  "Temperatuur": "Temperature",
  "Belasting": "Load",
  "Geheugen vrij": "Free memory",
  "{vrij} van {totaal} MB": "{vrij} of {totaal} MB",
  "Pi aan sinds": "Pi uptime",
  "Node draait": "Node uptime",
  "Configbestand": "Config file",
  "{d} d {u} u": "{d} d {u} h",
  "{u} u {m} min": "{u} h {m} min",
  "Je hebt de nieuwste versie ({versie}).": "You have the latest version ({versie}).",
  "Versie {nieuw} is beschikbaar (nu {huidig}).": "Version {nieuw} is available (now {huidig}).",
  "Bijwerken naar versie {versie}? De node herstart; de DMX-uitgang houdt de laatste stand vast.":
    "Update to version {versie}? The node will restart; the DMX output holds the last look.",
  "Downloaden en installeren… dit duurt op een Pi Zero een minuut of twee.":
    "Downloading and installing… this takes a minute or two on a Pi Zero.",
  "Bijgewerkt naar versie {versie}.": "Updated to version {versie}.",
  "Het duurt langer dan verwacht. Kijk in het logboek, of probeer het straks opnieuw.":
    "This is taking longer than expected. Check the log, or try again later.",
  "Bijwerken naar {versie}": "Update to {versie}",
  "Gekoppeld": "Paired",
  "Niet gekoppeld": "Not paired",
  " (gebruiker {naam})": " (user {naam})",
  "Koppelen": "Pair",
  "Ontkoppelen": "Unpair",
  "Remote shell uit": "Turn remote shell off",
  "Remote shell aan": "Turn remote shell on",
  "Open deze link, log in met je Raspberry Pi ID en bevestig:":
    "Open this link, sign in with your Raspberry Pi ID and confirm:",
  "Node herstarten? De DMX-uitgang staat een paar seconden stil.":
    "Restart the node? The DMX output will stop for a few seconds.",
  "De hele Pi herstarten? Dat duurt ongeveer een minuut.":
    "Restart the whole Pi? This takes about a minute.",
  "fout {code}": "error {code}",
};

// Meldingen die de node zelf stuurt (src/*.rs). Wat tussen { } staat is ingevuld
// en wordt zelf ook weer vertaald. De eerste regel die past telt.
const EN_NODE = {
  "niet gevonden": "not found",
  "verzoek onleesbaar": "can't read the request",
  "verzoek onleesbaar: {e}": "can't read the request: {e}",
  "er is nog geen configbestand": "there is no config file yet",
  "deze uitgang bestaat niet": "this output does not exist",
  "er moeten precies 512 kanalen in": "exactly 512 channels are needed",
  "instellingen onleesbaar: {e}": "can't read the settings: {e}",
  "journalctl niet beschikbaar: {e}": "journalctl is not available: {e}",
  // config.rs
  "de naam van de node is leeg": "the name of the node is empty",
  "de naam van de node is te lang (hoogstens 63 tekens)": "the name of the node is too long (63 characters at most)",
  "het hotspot-wachtwoord moet 8 t/m 63 tekens zijn": "the hotspot password must be 8 to 63 characters",
  "er staat geen [[uitgang]] in": "there is no output ([[uitgang]])",
  "uitgang {n}: universe moet 1 t/m 32768 zijn": "output {n}: the universe must be 1 to 32768",
  "uitgang {n}: verversing_hz moet 1 t/m 44 zijn": "output {n}: the refresh rate must be 1 to 44 Hz",
  "uitgang {n}: aansluiting moet 1 of 2 zijn": "output {n}: the DMX port must be 1 or 2",
  "uitgang {n}: failsafe_na_sec kan niet negatief": "output {n}: the time after signal loss can't be negative",
  "bij twee uDMX-uitgangen moet elk een eigen usb_poort hebben": "with two uDMX outputs, each needs its own USB port",
  "twee uitgangen gebruiken dezelfde aansluiting {n} van hetzelfde kastje":
    "two outputs use the same DMX port {n} of the same box",
  "luister_ip '{ip}' is geen IPv4-adres": "'{ip}' (listen on IP) is not an IPv4 address",
  // configbestand.rs
  "configbestand onleesbaar: {e}": "can't read the config file: {e}",
  "interne fout bij opslaan: bestand komt niet overeen": "internal error while saving: the file does not match",
  "interne fout bij opslaan: {e}": "internal error while saving: {e}",
  "{pad} niet te schrijven: {e}": "can't write {pad}: {e}",
  "{pad} niet te vervangen: {e}": "can't replace {pad}: {e}",
  // netwerk.rs
  "nmcli niet beschikbaar ({e}); is NetworkManager geïnstalleerd?": "nmcli is not available ({e}); is NetworkManager installed?",
  "de netwerknaam moet 1 t/m 32 tekens zijn": "the network name must be 1 to 32 characters",
  "een wifi-wachtwoord is 8 t/m 63 tekens": "a Wi-Fi password is 8 to 63 characters",
  "netwerk toegevoegd, maar niet teruggevonden": "network added, but could not be found afterwards",
  "gateway '{ip}' is geen IPv4-adres": "gateway '{ip}' is not an IPv4 address",
  "schrijf het adres als IP/lengte, bijvoorbeeld 2.0.0.10/8": "write the address as IP/length, for example 2.0.0.10/8",
  "'{ip}' is geen IPv4-adres": "'{ip}' is not an IPv4 address",
  "'/{n}' is geen geldige netmasker-lengte (1-32)": "'/{n}' is not a valid netmask length (1-32)",
  "deze Pi heeft geen wifi": "this Pi has no Wi-Fi",
  // sacn.rs
  "kan niet luisteren op UDP-poort {poort}: {e}": "can't listen on UDP port {poort}: {e}",
  // bijwerken.rs
  "curl en wget niet beschikbaar: {e}": "curl and wget are not available: {e}",
  "GitHub niet bereikbaar. Heeft de Pi internet?": "Can't reach GitHub. Is the Pi connected to the internet?",
  "antwoord van GitHub onleesbaar: {e}": "can't read the answer from GitHub: {e}",
  "geen release gevonden": "no release found",
  "de release heeft (nog) geen pakket voor {arch}": "the release has no package for {arch} (yet)",
  "bijwerken is al bezig": "an update is already running",
  "versie {v} is al de nieuwste": "version {v} is already the latest",
  "onverwacht downloadadres": "unexpected download address",
  "Versie {v} downloaden…": "Downloading version {v}…",
  "Versie {v} installeren…": "Installing version {v}…",
  "Mislukt: {e}": "Failed: {e}",
  "downloaden mislukt": "the download failed",
  "installeren kon niet starten": "the installation could not start",
  // piconnect.rs
  "geen gewone gebruiker gevonden op deze Pi": "no regular user found on this Pi",
  "gebruiker '{naam}' bestaat niet op deze Pi": "user '{naam}' does not exist on this Pi",
  "rpi-connect niet te starten: {e}": "can't start rpi-connect: {e}",
  "rpi-connect signin niet te starten: {e}": "can't start rpi-connect signin: {e}",
  "rpi-connect gaf een fout": "rpi-connect returned an error",
  "rpi-connect is niet geïnstalleerd (sudo apt install rpi-connect-lite)":
    "rpi-connect is not installed (sudo apt install rpi-connect-lite)",
  "geen uitvoer van rpi-connect": "no output from rpi-connect",
  "rpi-connect gaf geen inloglink": "rpi-connect did not give a sign-in link",
  "een auth key begint met rpuak_": "an auth key starts with rpuak_",
  // uitvoer.rs en sandbox.rs
  "USB-lijst niet te lezen: {e}": "can't read the USB list: {e}",
  "geen {naam}-adapter gevonden": "no {naam} adapter found",
  "geen {naam}-adapter op USB-poort {poort}": "no {naam} adapter on USB port {poort}",
  "{naam} op {poort} niet te openen: {e} (rechten? zie de udev-regel)":
    "can't open {naam} on {poort}: {e} (permissions? see the udev rule)",
  "{naam} op {poort}: interface bezet: {e}": "{naam} on {poort}: interface in use: {e}",
  "{naam} op {poort}: endpoint {adres} niet te openen: {e}": "{naam} on {poort}: can't open endpoint {adres}: {e}",
  "{naam} op {poort}: geen bulk-endpoint 0x02": "{naam} on {poort}: no bulk endpoint 0x02",
  "{naam} op {poort}: alt setting {alt}: {e}": "{naam} on {poort}: alt setting {alt}: {e}",
  "{naam} op USB-poort {poort}, DMX-aansluiting {n}": "{naam} on USB port {poort}, DMX port {n}",
  "{naam} op USB-poort {poort}": "{naam} on USB port {poort}",
  "test-uitgang (geen hardware) universe {n}": "test output (no hardware) universe {n}",
  "firmware {naam} niet gevonden: zet hem (uit de SandNet-installatie) op de bootpartitie naast sterklicht-node.toml":
    "firmware {naam} not found: put it (from the SandNet installation) on the boot partition next to sterklicht-node.toml",
  "{pad} lijkt geen UMX-firmware": "{pad} does not look like UMX firmware",
  "firmware laden mislukt bij {adres}: {e}": "loading the firmware failed at {adres}: {e}",
  "{pad} niet te lezen: {e}": "can't read {pad}: {e}",
};

// Net als de website: Nederlands (en Fries) krijgt Nederlands, de rest Engels.
// Wie op de taalknop drukt, houdt die keuze in deze browser.
let taal = (() => {
  let keuze = null;
  try { keuze = localStorage.getItem("node-taal"); } catch {}
  if (keuze === "nl" || keuze === "en") return keuze;
  return /^(nl|fy)\b/i.test(navigator.language || "") ? "nl" : "en";
})();

const vul = (tekst, w) => tekst.replace(/\{(\w+)\}/g, (heel, k) => (k in w ? w[k] : heel));

/** Een eigen tekst in de gekozen taal; `{naam}` wordt ingevuld uit `waarden`. */
function t(nl, waarden = {}) {
  return vul(taal === "en" ? EN[nl] ?? nl : nl, waarden);
}

const NODE_PATRONEN = Object.entries(EN_NODE).map(([nl, en]) => {
  const namen = [];
  const bron = nl.split(/\{(\w+)\}/).map((deel, i) => {
    if (i % 2) { namen.push(deel); return "([^]*?)"; }
    return deel.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  }).join("");
  return { patroon: new RegExp(`^${bron}$`), namen, en };
});

/** Een melding van de node zelf. Onbekend (bijv. van Linux) blijft zoals hij is. */
function vanNode(melding) {
  if (taal === "nl" || !melding) return melding;
  for (const { patroon, namen, en } of NODE_PATRONEN) {
    const m = patroon.exec(melding);
    if (m) return vul(en, Object.fromEntries(namen.map((n, i) => [n, vanNode(m[i + 1])])));
  }
  return melding;
}

// De vaste teksten uit index.html, met hun Nederlandse origineel.
const vasteTeksten = [];
{
  const loop = document.createTreeWalker(document.body, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
  while (loop.nextNode()) {
    const n = loop.currentNode;
    if (n.nodeType === Node.TEXT_NODE) {
      const nl = n.data.trim();
      if (nl && !n.parentElement.closest("script")) {
        const [voor, na] = n.data.split(nl);
        vasteTeksten.push(() => { n.data = voor + t(nl) + na; });
      }
    } else {
      for (const a of ["placeholder", "aria-label", "title"]) {
        const nl = n.getAttribute(a);
        if (nl) vasteTeksten.push(() => n.setAttribute(a, t(nl)));
      }
    }
  }
}

function vertaalPagina() {
  document.documentElement.lang = taal;
  for (const zet of vasteTeksten) zet();
  const k = document.getElementById("taal");
  k.textContent = taal === "nl" ? "EN" : "NL";
  k.lang = taal === "nl" ? "en" : "nl";
  k.title = taal === "nl" ? "English" : "Nederlands";
  k.setAttribute("aria-label", k.title);
}

function wisselTaal() {
  taal = taal === "nl" ? "en" : "nl";
  try { localStorage.setItem("node-taal", taal); } catch {}
  vertaalPagina();
}

vertaalPagina();
