"use strict";
// Webinterface van de Sterklicht node. Geen bibliotheken: de Pi Zero W
// serveert alleen deze paar bestanden en een paar JSON-adressen.

const $ = (id) => document.getElementById(id);
const KANALEN = 512;

const staat = {
  tab: "status",
  status: null,
  vorigeStatus: null,
  verbonden: false,
  uitgang: { kanalen: 0, testen: 0 },
  eenheid: localStorage.getItem("node-eenheid") || "pct",
  vast: false,
  vorigeKanalen: null,
  veranderd: new Array(KANALEN).fill(0),
  test: null,          // Uint8Array(512) als testen loopt
  testVanaf: 1,
  config: null,
  adapters: [],
};

function el(tag, attrs = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === "class") e.className = v;
    else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (v !== undefined && v !== null && v !== false) e.setAttribute(k, v === true ? "" : v);
  }
  for (const kid of kids.flat()) if (kid !== null && kid !== undefined) e.append(kid);
  return e;
}

async function api(pad, body) {
  const opties = body === undefined ? {} : {
    method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body),
  };
  const r = await fetch(pad, opties);
  const data = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(vanNode(data.fout) || t("fout {code}", { code: r.status }));
  return data;
}

function duur(s) {
  if (s == null) return "–";
  const d = Math.floor(s / 86400), u = Math.floor(s / 3600) % 24, m = Math.floor(s / 60) % 60;
  if (d) return t("{d} d {u} u", { d, u });
  if (u) return t("{u} u {m} min", { u, m });
  if (m) return `${m} min`;
  return `${s} s`;
}

/* ---------------------------- tabbladen ---------------------------- */

function kiesTab(tab) {
  if (staat.tab === "testen" && tab !== "testen" && staat.test) stopTest();
  staat.tab = tab;
  localStorage.setItem("node-tab", tab);
  for (const b of document.querySelectorAll("#tabs button")) b.classList.toggle("on", b.dataset.tab === tab);
  for (const p of document.querySelectorAll(".page")) p.classList.toggle("active", p.id === `page-${tab}`);
  if (tab === "instellingen") laadConfig();
  if (tab === "systeem") { laadSysteem(); laadLogboek(); laadPiConnect(); }
  if (tab === "netwerk") laadNetwerk();
  if (tab === "testen") bouwFaders();
}

for (const b of document.querySelectorAll("#tabs button")) b.addEventListener("click", () => kiesTab(b.dataset.tab));

/* ------------------------------ status ----------------------------- */

const TOESTAND = {
  wacht: ["Wacht op signaal…", ""],
  ontvangt: ["Ontvangt signaal", "ok"],
  houdt: ["Signaal weg: laatste stand blijft", "bad"],
  blackout: ["Signaal weg: blackout", "bad"],
};

function toestand(u) {
  const [tekst, kleur] = TOESTAND[u.toestand] || ["?", ""];
  if (u.toestand !== "ontvangt") return [t(tekst), kleur];
  const p = [...new Set(u.bronnen.map((b) => b.protocol))].sort();
  return p.length ? [t("Ontvangt {wat}", { wat: p.join(t(" en ")) }), kleur] : [t("Signaal net gestopt"), "warn"];
}

async function pollStatus() {
  try {
    const s = await api("/api/status");
    staat.vorigeStatus = staat.status ? { ...staat.status, tijd: staat.statusTijd } : null;
    staat.status = s;
    staat.statusTijd = performance.now();
    staat.verbonden = true;
  } catch {
    staat.verbonden = false;
  }
  toonVerbinding();
  if (staat.status) {
    $("nodename").textContent = staat.status.naam;
    document.title = `${staat.status.naam} · Sterklicht node`;
    if (staat.tab === "status") toonStatus();
    toonUitgangKeuze();
  }
}

function toonVerbinding() {
  const v = $("verbinding");
  v.replaceChildren();
  if (!staat.verbonden) {
    v.append(el("span", {}, el("span", { class: "dot bad" }), t("Geen verbinding met de node")));
    return;
  }
  for (const u of staat.status.uitgangen) {
    const [tekst, kleur] = toestand(u);
    const k = u.test ? "warn" : (u.adapter ? kleur : "bad");
    v.append(el("span", { title: tekst }, el("span", { class: `dot ${k}` }), `U${u.universe}`));
  }
}

function pakketsPerSeconde(i, id, pakketten) {
  const v = staat.vorigeStatus;
  if (!v || !v.uitgangen[i]) return null;
  const oud = v.uitgangen[i].bronnen.find((b) => b.id === id);
  if (!oud) return null;
  const dt = (staat.statusTijd - v.tijd) / 1000;
  return dt > 0 ? Math.max(0, (pakketten - oud.pakketten) / dt) : null;
}

function toonStatus() {
  const s = staat.status;
  const kaarten = s.uitgangen.map((u, i) => {
    const [tekst, kleur] = toestand(u);
    const regels = u.bronnen.map((b) => {
      const pps = pakketsPerSeconde(i, b.id, b.pakketten);
      return el("tr", {},
        el("td", {}, b.naam ? `${b.naam} (${b.ip})` : b.ip),
        el("td", {}, b.protocol === "sACN" ? t("sACN, prioriteit {n}", { n: b.prioriteit }) : b.protocol),
        el("td", { class: "num" }, pps == null ? "…" : pps.toFixed(0)),
        el("td", { class: "num" }, String(b.gemist)),
        el("td", { class: "num" }, String(b.verkeerde_volgorde)),
        el("td", { class: "num" }, `${(b.geleden_ms / 1000).toFixed(1)} s`));
    });
    const waarschuwingen = [];
    const mee = u.bronnen.filter((b) => b.telt_mee);
    if (mee.length > 1) waarschuwingen.push(t("{n} bronnen sturen naar deze universe; ze worden samengevoegd ({merge}).", { n: mee.length, merge: u.merge.toUpperCase() }));
    for (const b of u.bronnen.filter((x) => !x.telt_mee))
      waarschuwingen.push(t("{bron} ({protocol}) telt niet mee: een andere bron heeft een hogere prioriteit.", { bron: b.naam || b.ip, protocol: b.protocol }));
    for (const b of u.bronnen) {
      const pps = pakketsPerSeconde(i, b.id, b.pakketten);
      if (u.toestand === "ontvangt" && pps != null && pps < 20 && b.geleden_ms < 1500)
        waarschuwingen.push(t("{ip} stuurt maar {n} pakketten per seconde (Sterklicht stuurt er 44). Wifi te druk?", { ip: b.ip, n: pps.toFixed(0) }));
    }
    return el("div", { class: "card" },
      el("div", { class: "cardhead" },
        el("h2", {}, `Universe ${u.universe}`),
        el("span", { class: "muted small" }, `Art-Net ${u.artnet} · sACN ${u.universe}`),
        el("span", { class: "spacer" }),
        u.test ? el("span", { class: "tag test" }, t("TESTEN")) : null),
      el("div", { class: "groot" }, el("span", { class: `dot ${kleur}` }), tekst),
      el("div", { class: "kenmerken" },
        el("span", { class: "tag" }, t("Merge "), el("b", {}, u.merge.toUpperCase())),
        el("span", { class: "tag" }, t("Failsafe "), el("b", {}, t(u.failsafe))),
        el("span", { class: "tag" }, t("Naar adapter "), el("b", {}, String(u.verzendingen)), "×")),
      u.adapter
        ? el("div", { class: "small" }, el("span", { class: "dot ok" }), vanNode(u.adapter))
        : el("div", { class: "fout" }, el("span", { class: "dot bad" }), vanNode(u.adapter_fout) || t("Geen adapter")),
      u.bronnen.length
        ? el("table", {},
            el("thead", {}, el("tr", {},
              el("th", {}, t("Bron")), el("th", {}, t("Via")), el("th", { class: "num" }, t("Pakketten/s")), el("th", { class: "num" }, t("Gemist")),
              el("th", { class: "num" }, t("Te laat")), el("th", { class: "num" }, t("Laatste")))),
            el("tbody", {}, regels))
        : el("p", { class: "empty" }, t("Er stuurt nu geen lichttafel. Kies in Sterklicht bij Beheer › Netwerk Art-Net of sACN ‘Naar één node’ met het IP-adres van deze Pi.")),
      waarschuwingen.map((w) => el("div", { class: "waarschuwing" }, "⚠ ", w)));
  });
  if (s.sacn.fout) kaarten.unshift(el("div", { class: "card" }, el("div", { class: "fout" }, t("sACN werkt niet: {fout}", { fout: vanNode(s.sacn.fout) }))));
  $("uitgangen").replaceChildren(...kaarten);
}

function toonUitgangKeuze() {
  for (const groep of document.querySelectorAll(".uitgangkeuze")) {
    const voor = groep.dataset.voor;
    const uitgangen = staat.status.uitgangen;
    if (uitgangen.length < 2) { groep.replaceChildren(); continue; }
    if (groep.childElementCount !== uitgangen.length) {
      groep.replaceChildren(...uitgangen.map((u, i) => el("button", {
        type: "button",
        onclick: () => {
          if (voor === "testen" && staat.test) stopTest();
          staat.uitgang[voor] = i;
          staat.vorigeKanalen = null;
          toonUitgangKeuze();
          if (voor === "testen") bouwFaders();
        },
      }, `U${u.universe}`)));
    }
    [...groep.children].forEach((b, i) => b.classList.toggle("on", i === staat.uitgang[voor]));
  }
}

/* ------------------------------ kanalen ---------------------------- */

const cellen = [];
function bouwGrid() {
  const grid = $("outgrid");
  for (let i = 0; i < KANALEN; i++) {
    const val = el("span", { class: "val" }, "0");
    const c = el("div", { class: "oc" }, el("span", { class: "ch" }, String(i + 1)), val);
    cellen.push({ c, val });
    grid.append(c);
  }
}

function fmt(v) {
  return staat.eenheid === "pct" ? (v === 255 ? "FL" : String(Math.round(v / 2.55))) : String(v);
}

async function pollKanalen() {
  if (staat.tab !== "kanalen" || staat.vast || !staat.verbonden) return;
  let data;
  try { data = await api(`/api/kanalen?uitgang=${staat.uitgang.kanalen}`); } catch { return; }
  const nu = performance.now();
  const vorige = staat.vorigeKanalen;
  data.kanalen.forEach((v, i) => {
    if (vorige && vorige[i] !== v) staat.veranderd[i] = nu;
    const { c, val } = cellen[i];
    val.textContent = fmt(v);
    c.style.setProperty("--lvl", `${(v / 255) * 100}%`);
    c.classList.toggle("on", v > 0);
    c.classList.toggle("changed", nu - staat.veranderd[i] < 1000);
  });
  staat.vorigeKanalen = data.kanalen;
}

function toonEenheid() {
  for (const b of document.querySelectorAll("#eenheid button")) b.classList.toggle("on", b.dataset.unit === staat.eenheid);
}
for (const b of document.querySelectorAll("#eenheid button")) {
  b.addEventListener("click", () => {
    staat.eenheid = b.dataset.unit;
    localStorage.setItem("node-eenheid", staat.eenheid);
    staat.vorigeKanalen = null;
    toonEenheid();
  });
}
$("vastzetten").addEventListener("click", () => {
  staat.vast = !staat.vast;
  toonVast();
});
function toonVast() {
  $("vastzetten").classList.toggle("on", staat.vast);
  $("vastzetten").textContent = staat.vast ? t("Vastgezet") : t("Vastzetten");
}

/* ------------------------------ testen ----------------------------- */

let testWaarden = new Uint8Array(KANALEN);
let testTimer = null;
let testVerstuurTimer = null;

function bouwFaders() {
  const vanaf = Math.min(Math.max(1, staat.testVanaf), KANALEN - 15);
  staat.testVanaf = vanaf;
  $("test-vanaf").value = vanaf;
  const faders = [];
  for (let k = vanaf; k < vanaf + 16; k++) {
    const i = k - 1;
    const val = el("span", { class: "val" }, fmt(testWaarden[i]));
    const box = el("div", { class: `fader ${testWaarden[i] ? "on" : ""}` });
    const zet = (v) => {
      testWaarden[i] = v;
      schuif.value = v;
      val.textContent = fmt(v);
      box.classList.toggle("on", v > 0);
      verstuurTest();
    };
    const schuif = el("input", {
      type: "range", min: 0, max: 255, value: testWaarden[i], "aria-label": t("Kanaal {n}", { n: k }),
      oninput: (e) => zet(Number(e.target.value)),
    });
    box.append(el("span", { class: "ch" }, String(k)), val, schuif,
      el("button", { type: "button", onclick: () => zet(255) }, t("Vol")),
      el("button", { type: "button", onclick: () => zet(0) }, t("Uit")));
    faders.push(box);
  }
  $("faders").replaceChildren(...faders);
  $("test-start").hidden = !!staat.test;
  $("test-stop").hidden = !staat.test;
}

function verstuurTest() {
  if (!staat.test) return;
  if (testVerstuurTimer) return;
  // Hoogstens ~20 keer per seconde, zodat de Zero W het bijhoudt.
  testVerstuurTimer = setTimeout(async () => {
    testVerstuurTimer = null;
    try { await api("/api/test", { uitgang: staat.uitgang.testen, kanalen: Array.from(testWaarden) }); } catch {}
  }, 50);
}

async function startTest() {
  try {
    const huidig = await api(`/api/kanalen?uitgang=${staat.uitgang.testen}`);
    testWaarden = Uint8Array.from(huidig.kanalen);
  } catch {}
  staat.test = true;
  verstuurTest();
  clearInterval(testTimer);
  testTimer = setInterval(verstuurTest, 5000); // houdt de testmodus levend
  bouwFaders();
}

function stopTest() {
  staat.test = null;
  clearInterval(testTimer);
  api("/api/test", { uitgang: staat.uitgang.testen, kanalen: null }).catch(() => {});
  bouwFaders();
}

$("test-start").addEventListener("click", startTest);
$("test-stop").addEventListener("click", stopTest);
$("test-vanaf").addEventListener("change", (e) => { staat.testVanaf = Number(e.target.value) || 1; bouwFaders(); });
$("test-vorige").addEventListener("click", () => { staat.testVanaf -= 16; bouwFaders(); });
$("test-volgende").addEventListener("click", () => { staat.testVanaf += 16; bouwFaders(); });
for (const b of document.querySelectorAll("[data-alles]")) {
  b.addEventListener("click", async () => {
    if (!staat.test) await startTest();
    testWaarden.fill(Number(b.dataset.alles));
    verstuurTest();
    bouwFaders();
  });
}
window.addEventListener("pagehide", () => {
  if (staat.test) navigator.sendBeacon("/api/test", new Blob(
    [JSON.stringify({ uitgang: staat.uitgang.testen, kanalen: null })], { type: "application/json" }));
});

/* ---------------------------- instellingen -------------------------- */

const opties = (lijst, gekozen) => lijst.map(([w, tekst]) => el("option", { value: w, selected: w === gekozen }, tekst));

function artnet(universe) {
  const p = Math.max(0, (universe || 1) - 1);
  return `${p >> 8}:${(p >> 4) & 15}:${p & 15}`;
}

const nummers = (universe) => `Art-Net ${artnet(universe)} · sACN ${universe || 1}`;

function uitgangVeld(u, i) {
  const poorten = [["", t("Eerste die gevonden wordt")], ...staat.adapters.map((a) => [a.usb_poort, `${a.usb_poort} · ${a.naam}`])];
  if (u.usb_poort && !poorten.some(([w]) => w === u.usb_poort)) poorten.push([u.usb_poort, t("{poort} (niet aangesloten)", { poort: u.usb_poort })]);
  const uni = el("input", { type: "number", name: "universe", min: 1, max: 32768, value: u.universe, required: true });
  const an = el("span", { class: "hint" }, nummers(u.universe));
  uni.addEventListener("input", () => { an.textContent = nummers(Number(uni.value)); });
  const soort = el("select", { name: "adapter" }, opties([["udmx", "uDMX"], ["mdmx", "M-DMX / NX-DMX"], ["umx2", "SandBox UMX2"], ["test", t("Test (geen hardware)")]], u.adapter));
  const aansluiting = el("label", {}, t("DMX-aansluiting"),
    el("select", { name: "aansluiting" }, opties([["1", "1"], ["2", "2"]], String(u.aansluiting || 1))));
  const toon = () => { aansluiting.hidden = !["mdmx", "umx2"].includes(soort.value); };
  soort.addEventListener("change", toon);
  toon();
  return el("fieldset", { class: "uitgang" },
    el("legend", {}, t("Uitgang {n}", { n: i + 1 })),
    el("label", {}, t("Universe"), uni, an),
    el("label", {}, t("Adapter"), soort),
    el("label", {}, t("USB-poort"), el("select", { name: "usb_poort" }, opties(poorten, u.usb_poort))),
    aansluiting,
    el("label", {}, t("Twee lichttafels"), el("select", { name: "merge" }, opties([["htp", t("HTP: hoogste wint")], ["ltp", t("LTP: laatste wint")]], u.merge))),
    el("label", {}, t("Signaal weg"), el("select", { name: "failsafe" }, opties([["houden", t("Laatste stand houden")], ["blackout", t("Blackout")]], u.failsafe))),
    el("label", {}, t("Na (s)"), el("input", { type: "number", name: "failsafe_na_sec", min: 0, max: 3600, step: "0.5", value: u.failsafe_na_sec })),
    el("label", {}, t("Verversing (Hz)"), el("input", { type: "number", name: "verversing_hz", min: 1, max: 44, step: 1, value: u.verversing_hz })),
    el("button", { type: "button", class: "danger", onclick: (e) => {
      const velden = document.querySelectorAll("#uitgang-velden fieldset");
      if (velden.length <= 1) return melding(t("Er moet minstens één uitgang zijn."), true);
      e.target.closest("fieldset").remove();
      hernummer();
    } }, t("Weghalen")));
}

function hernummer() {
  document.querySelectorAll("#uitgang-velden legend").forEach((l, i) => { l.textContent = t("Uitgang {n}", { n: i + 1 }); });
}

function melding(tekst, isFout = false) {
  const m = $("config-melding");
  m.textContent = tekst;
  m.className = isFout ? "fout" : "muted small";
}

async function laadConfig() {
  try {
    const [c, a] = await Promise.all([api("/api/config"), api("/api/adapters")]);
    staat.config = c;
    staat.adapters = a.adapters || [];
  } catch (e) {
    return melding(t("Instellingen niet te laden: {fout}", { fout: e.message }), true);
  }
  const c = staat.config, f = $("config-form");
  f.naam.value = c.node.naam;
  f.wachtwoord.value = "";
  f.geen_wachtwoord.checked = false;
  $("ww-hint").textContent = c.heeft_wachtwoord ? t("Er is een wachtwoord ingesteld.") : t("Nu zonder wachtwoord.");
  f.geen_wachtwoord.closest("label").hidden = !c.heeft_wachtwoord;
  f.luister_ip.value = c.artnet.luister_ip;
  f.bron_timeout_sec.value = c.artnet.bron_timeout_sec;
  f.op_afstand_instellen.checked = c.artnet.op_afstand_instellen;
  f.sacn_aan.checked = c.sacn.aan;
  f.poort.value = c.web.poort;
  f.noodhotspot.checked = c.netwerk.noodhotspot;
  f.hotspot_wachtwoord.value = c.netwerk.hotspot_wachtwoord;
  f.pc_aan.checked = c.pi_connect.aan;
  f.pc_gebruiker.value = c.pi_connect.gebruiker;
  $("config-pad").textContent = c.pad;
  $("uitgang-velden").replaceChildren(...c.uitgang.map(uitgangVeld));
  melding("");
}

$("uitgang-erbij").addEventListener("click", () => {
  const velden = [...document.querySelectorAll("#uitgang-velden fieldset")];
  const n = velden.length;
  const laatste = velden[n - 1];
  const w = (naam) => laatste && laatste.querySelector(`[name=${naam}]`).value;
  let nieuw = { adapter: "udmx", usb_poort: "", aansluiting: 1 };
  if (["mdmx", "umx2"].includes(w("adapter")) && w("aansluiting") === "1") {
    // Tweede aansluiting van hetzelfde kastje.
    nieuw = { adapter: w("adapter"), usb_poort: w("usb_poort"), aansluiting: 2 };
  } else if (staat.adapters[n]) {
    nieuw = { adapter: staat.adapters[n].soort, usb_poort: staat.adapters[n].usb_poort, aansluiting: 1 };
  }
  $("uitgang-velden").append(uitgangVeld({
    ...nieuw, universe: n + 1, merge: "htp", failsafe: "houden", failsafe_na_sec: 10, verversing_hz: 40,
  }, n));
});

$("config-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  const f = e.target;
  const uitgangen = [...document.querySelectorAll("#uitgang-velden fieldset")].map((fs) => {
    const v = (n) => fs.querySelector(`[name=${n}]`).value;
    return {
      adapter: v("adapter"), usb_poort: v("usb_poort"), aansluiting: Number(v("aansluiting")),
      universe: Number(v("universe")), merge: v("merge"),
      failsafe: v("failsafe"), failsafe_na_sec: Number(v("failsafe_na_sec")), verversing_hz: Number(v("verversing_hz")),
    };
  });
  const verzoek = {
    config: {
      node: { naam: f.naam.value.trim() },
      artnet: { luister_ip: f.luister_ip.value.trim(), bron_timeout_sec: Number(f.bron_timeout_sec.value),
        op_afstand_instellen: f.op_afstand_instellen.checked },
      sacn: { aan: f.sacn_aan.checked },
      web: { poort: Number(f.poort.value) },
      netwerk: { noodhotspot: f.noodhotspot.checked, hotspot_wachtwoord: f.hotspot_wachtwoord.value },
      pi_connect: { aan: f.pc_aan.checked, gebruiker: f.pc_gebruiker.value.trim() },
      uitgang: uitgangen,
    },
  };
  if (f.geen_wachtwoord.checked) verzoek.wachtwoord = "";
  else if (f.wachtwoord.value) verzoek.wachtwoord = f.wachtwoord.value;
  const nieuwePoort = Number(f.poort.value);
  try {
    await api("/api/config", verzoek);
  } catch (err) {
    return melding(err.message, true);
  }
  melding(t("Opgeslagen. De node herstart…"));
  if (nieuwePoort !== (Number(location.port) || 80)) {
    melding(t("Opgeslagen. De webinterface komt terug op poort {poort}.", { poort: nieuwePoort }));
    return;
  }
  await wachtOpHerstart();
  melding(t("Opgeslagen en herstart."));
  laadConfig();
});

async function wachtOpHerstart() {
  await new Promise((r) => setTimeout(r, 1500));
  for (let i = 0; i < 30; i++) {
    try { await api("/api/status"); return; } catch {}
    await new Promise((r) => setTimeout(r, 1000));
  }
}

/* ------------------------------ netwerk ---------------------------- */

const SOORT = { wifi: "Wifi", ethernet: "Ethernet" };
const TOESTAND_NET = {
  connected: ["Verbonden", "ok"], disconnected: ["Niet verbonden", ""], unavailable: ["Niet beschikbaar", ""],
  unmanaged: ["Niet beheerd", ""], connecting: ["Verbinden…", "warn"],
};
let ipOpen = null;

function netMelding(id, tekst, isFout = false) {
  const m = $(id);
  m.textContent = tekst;
  m.className = isFout ? "fout" : "muted small";
  m.hidden = !tekst;
}

async function laadNetwerk() {
  let n;
  try {
    n = await api("/api/netwerk");
    netMelding("net-fout", "");
  } catch (e) {
    netMelding("net-fout", t("Netwerk niet te lezen: {fout}", { fout: e.message }), true);
    return;
  }
  const hs = $("net-hotspot");
  hs.hidden = !n.hotspot;
  if (n.hotspot) {
    hs.replaceChildren(
      el("span", {}, t("Noodhotspot staat aan: wifi “{naam}”, adres http://10.42.0.1", { naam: staat.status ? staat.status.naam : "node" })),
      el("button", { type: "button", onclick: async () => {
        await api("/api/netwerk/hotspot", { aan: false }).catch((e) => netMelding("net-fout", e.message, true));
        setTimeout(laadNetwerk, 2000);
      } }, t("Hotspot uit")));
  }
  $("net-aansluitingen").replaceChildren(...(n.aansluitingen.length ? n.aansluitingen.map((a) => {
    const [tekst, kleur] = TOESTAND_NET[a.toestand.split(" ")[0]] || [a.toestand, ""];
    return el("div", { class: "aansl" },
      el("div", { class: "kop" }, el("span", { class: `dot ${kleur}` }), `${t(SOORT[a.soort] || a.soort)} (${a.naam})`,
        el("span", { class: "muted small" }, t(tekst))),
      a.verbinding ? el("div", { class: "small" }, a.verbinding === "sterklicht-hotspot" ? t("Noodhotspot") : a.verbinding) : null,
      a.ip.length ? el("div", { class: "ip" }, a.ip.join(", ")) : null,
      a.gateway ? el("div", { class: "muted small" }, t("Gateway {ip}", { ip: a.gateway })) : null);
  }) : [el("p", { class: "empty" }, t("Geen wifi of ethernet gevonden."))]));

  const verbindingen = n.verbindingen.filter((v) => v.naam !== "sterklicht-hotspot");
  $("net-verbindingen").replaceChildren(...(verbindingen.length ? verbindingen.map(verbindingRij) :
    [el("p", { class: "empty" }, t("Nog geen opgeslagen verbindingen."))]));
}

function verbindingRij(v) {
  const ipTekst = v.methode === "manual" ? (v.gateway
    ? t("Vast: {adres}, gateway {gateway}", { adres: v.adressen, gateway: v.gateway })
    : t("Vast: {adres}", { adres: v.adressen })) : t("Automatisch (DHCP)");
  const rij = el("div", { class: "verb" },
    el("div", { class: "kop" },
      el("span", { class: `dot ${v.actief_op ? "ok" : ""}` }),
      el("b", {}, v.naam),
      el("span", { class: "tag" }, t(SOORT[v.soort] || v.soort)),
      v.ssid && v.ssid !== v.naam ? el("span", { class: "muted small" }, t("netwerk {ssid}", { ssid: v.ssid })) : null,
      v.actief_op ? el("span", { class: "muted small" }, t("actief op {naam}", { naam: v.actief_op })) : null,
      el("span", { class: "spacer" }),
      el("span", { class: "small" }, ipTekst)),
    el("div", { class: "knoppen" },
      v.actief_op ? null : el("button", { type: "button", onclick: async () => {
        await api("/api/netwerk/verbinden", { uuid: v.uuid }).catch((e) => netMelding("net-fout", e.message, true));
        setTimeout(laadNetwerk, 4000);
      } }, t("Verbinden")),
      el("button", { type: "button", onclick: () => { ipOpen = ipOpen === v.uuid ? null : v.uuid; laadNetwerk(); } }, t("IP-adres")),
      el("button", { type: "button", class: "danger", onclick: async () => {
        const waarschuwing = v.actief_op ? t(" Deze verbinding is nu actief; de webinterface kan wegvallen.") : "";
        if (!confirm(t("Verbinding “{naam}” verwijderen?", { naam: v.naam }) + waarschuwing)) return;
        await api("/api/netwerk/verwijder", { uuid: v.uuid }).catch((e) => netMelding("net-fout", e.message, true));
        laadNetwerk();
      } }, t("Verwijderen"))));
  if (ipOpen === v.uuid) rij.append(ipFormulier(v));
  return rij;
}

function ipFormulier(v) {
  const vast = el("input", { type: "checkbox", checked: v.methode === "manual" });
  const adres = el("input", { type: "text", value: v.adressen, placeholder: "2.0.0.10/8" });
  const gw = el("input", { type: "text", value: v.gateway, placeholder: t("leeg = geen") });
  const dns = el("input", { type: "text", value: v.dns, placeholder: t("leeg = geen") });
  const nu = el("input", { type: "checkbox", checked: true });
  const velden = [adres, gw, dns];
  const bij = () => velden.forEach((x) => { x.disabled = !vast.checked; });
  vast.addEventListener("change", bij);
  bij();
  const melding = el("span", { class: "muted small" });
  return el("div", { class: "ipform" },
    el("label", { class: "row" }, vast, t(" Vast IP-adres")),
    el("label", {}, t("Adres/lengte"), adres),
    el("label", {}, t("Gateway"), gw),
    el("label", {}, t("DNS"), dns),
    el("label", { class: "row" }, nu, t(" Meteen toepassen")),
    el("button", { type: "button", class: "primary", onclick: async () => {
      if (nu.checked && v.actief_op && !confirm(t("Deze verbinding is actief. Als je hierover met de node praat, kan de webinterface wegvallen. Doorgaan?"))) return;
      try {
        await api("/api/netwerk/ip", {
          uuid: v.uuid, adres: vast.checked ? adres.value.trim() : "", gateway: vast.checked ? gw.value.trim() : "",
          dns: vast.checked ? dns.value.trim() : "", nu_verbinden: nu.checked && !!v.actief_op,
        });
        ipOpen = null;
        setTimeout(laadNetwerk, nu.checked ? 4000 : 0);
        melding.textContent = t("Opgeslagen.");
      } catch (e) { melding.textContent = e.message; melding.className = "fout"; }
    } }, t("Opslaan")),
    el("span", { class: "hint muted small" }, t("Art-Net gebruikt vaak 2.x.x.x met lengte 8, bijvoorbeeld 2.0.0.10/8.")),
    melding);
}

$("net-vernieuw").addEventListener("click", laadNetwerk);
$("wifi-zoek").addEventListener("click", async () => {
  const lijst = $("wifi-lijst");
  lijst.replaceChildren(el("p", { class: "muted small" }, t("Zoeken…")));
  let r;
  try { r = await api("/api/netwerk/scan"); } catch (e) {
    lijst.replaceChildren(el("p", { class: "fout" }, t("Zoeken lukt niet: {fout}", { fout: e.message })));
    return;
  }
  if (!r.netwerken.length) { lijst.replaceChildren(el("p", { class: "muted small" }, t("Geen netwerken gevonden."))); return; }
  lijst.replaceChildren(...r.netwerken.map((n) => el("button", { type: "button", class: n.in_gebruik ? "on" : "", onclick: () => {
    const f = $("wifi-form");
    f.ssid.value = n.ssid;
    f.wachtwoord.value = "";
    f.wachtwoord.placeholder = n.beveiliging ? t("wachtwoord") : t("open netwerk");
    f.wachtwoord.focus();
  } }, el("span", {}, n.ssid, n.beveiliging ? " 🔒" : ""),
     el("span", { class: "balk", title: `${n.signaal}%` }, el("i", { style: `width:${n.signaal}%` })))));
});
$("wifi-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  const f = e.target;
  const verbinden = e.submitter && e.submitter.name === "verbinden";
  if (verbinden && !confirm(t("De Pi schakelt nu over naar dit netwerk. Zit je zelf via wifi op de node, dan valt de webinterface weg; zoek hem dan op in het nieuwe netwerk. Doorgaan?"))) return;
  try {
    await api("/api/netwerk/wifi", { ssid: f.ssid.value.trim(), wachtwoord: f.wachtwoord.value, nu_verbinden: verbinden });
    netMelding("wifi-melding", verbinden ? t("“{ssid}” opgeslagen; de Pi verbindt…", { ssid: f.ssid.value }) : t("“{ssid}” opgeslagen.", { ssid: f.ssid.value }));
    f.reset();
    setTimeout(laadNetwerk, verbinden ? 5000 : 300);
  } catch (err) {
    netMelding("wifi-melding", err.message, true);
  }
});

/* ------------------------------ systeem ---------------------------- */

async function laadSysteem() {
  let s;
  try { s = await api("/api/systeem"); } catch { return; }
  const rij = (k, v) => [el("dt", {}, k), el("dd", {}, v ?? "–")];
  $("systeem-info").replaceChildren(
    ...rij(t("Versie"), `sterklicht-node ${s.versie}`),
    ...rij(t("Model"), s.model),
    ...rij(t("Hostnaam"), s.hostnaam ? `${s.hostnaam}.local` : null),
    ...rij(t("IP-adres"), s.ip.join(", ")),
    ...rij(t("Temperatuur"), s.temperatuur_c != null ? `${s.temperatuur_c} °C` : null),
    ...rij(t("Belasting"), s.belasting),
    ...rij(t("Geheugen vrij"), s.geheugen_mb ? t("{vrij} van {totaal} MB", { vrij: s.geheugen_vrij_mb, totaal: s.geheugen_mb }) : null),
    ...rij(t("Pi aan sinds"), duur(s.pi_uptime_s)),
    ...rij(t("Node draait"), duur(s.node_looptijd_s)),
    ...rij(t("Configbestand"), s.config_pad));
}

async function laadLogboek() {
  try {
    const r = await fetch("/api/logboek");
    const pre = $("logboek");
    const tekst = await r.text();
    pre.textContent = tekst.length < 300 ? vanNode(tekst) : tekst;
    pre.scrollTop = pre.scrollHeight;
  } catch {}
}

$("log-vernieuw").addEventListener("click", laadLogboek);

function bijwerkMelding(tekst, isFout = false) {
  const m = $("bijwerken-melding");
  m.textContent = tekst;
  m.className = isFout ? "fout" : "small";
}

$("bijwerken-zoek").addEventListener("click", async () => {
  bijwerkMelding(t("Zoeken…"));
  $("bijwerken").querySelectorAll(".nu").forEach((b) => b.remove());
  let o;
  try { o = await api("/api/bijwerken"); } catch (e) { return bijwerkMelding(e.message, true); }
  if (o.bezig) return bijwerkMelding(vanNode(o.bezig));
  if (!o.beschikbaar) return bijwerkMelding(t("Je hebt de nieuwste versie ({versie}).", { versie: o.huidig }));
  bijwerkMelding(t("Versie {nieuw} is beschikbaar (nu {huidig}).", { nieuw: o.nieuwst.versie, huidig: o.huidig }));
  $("bijwerken").append(el("button", { type: "button", class: "primary nu", onclick: async (e) => {
    if (!confirm(t("Bijwerken naar versie {versie}? De node herstart; de DMX-uitgang houdt de laatste stand vast.", { versie: o.nieuwst.versie }))) return;
    e.target.disabled = true;
    try { await api("/api/bijwerken", {}); } catch (err) { e.target.disabled = false; return bijwerkMelding(err.message, true); }
    bijwerkMelding(t("Downloaden en installeren… dit duurt op een Pi Zero een minuut of twee."));
    const doel = o.nieuwst.versie;
    for (let i = 0; i < 90; i++) {
      await new Promise((r) => setTimeout(r, 3000));
      try {
        const s = await api("/api/status");
        if (s.versie === doel) {
          bijwerkMelding(t("Bijgewerkt naar versie {versie}.", { versie: doel }));
          e.target.remove();
          laadSysteem(); laadLogboek();
          return;
        }
        const b = await api("/api/bijwerken").catch(() => null);
        if (b && b.bezig && b.bezig.startsWith("Mislukt")) { e.target.remove(); return bijwerkMelding(vanNode(b.bezig), true); }
      } catch {}
    }
    bijwerkMelding(t("Het duurt langer dan verwacht. Kijk in het logboek, of probeer het straks opnieuw."), true);
  } }, t("Bijwerken naar {versie}", { versie: o.nieuwst.versie })));
});

// rpi-connect geeft Engels; in het Engels laten we dat dus staan.
const PC_VERTALING = {
  "Signed in": "Gekoppeld", "Subscribed to events": "Verbonden met de dienst",
  "Screen sharing": "Scherm delen", "Remote shell": "Remote shell",
};
const PC_WAARDE = (w) => taal === "en" ? w : w.replace(/^yes/, "ja").replace(/^no/, "nee").replace("allowed", "toegestaan")
  .replace("unavailable", "niet beschikbaar").replace("sessions active", "sessies actief").replace("session active", "sessie actief");

async function laadPiConnect() {
  let s;
  try { s = await api("/api/piconnect"); } catch (e) { s = { fout: e.message, regels: [] }; }
  const st = $("pc-status");
  const regels = s.regels.map(([k, w]) => [el("dt", {}, (taal === "nl" && PC_VERTALING[k]) || k), el("dd", {}, PC_WAARDE(w))]).flat();
  st.replaceChildren(...[
    el("div", { class: "groot small" }, el("span", { class: `dot ${s.ingelogd ? "ok" : s.fout ? "bad" : ""}` }),
      s.ingelogd ? t("Gekoppeld") : s.fout ? t("Niet beschikbaar") : t("Niet gekoppeld"),
      s.gebruiker ? el("span", { class: "muted small" }, t(" (gebruiker {naam})", { naam: s.gebruiker })) : null),
    regels.length ? el("dl", { class: "info" }, regels) : null,
    s.fout ? el("p", { class: "fout" }, vanNode(s.fout)) : null].filter(Boolean));
  const link = $("pc-link");
  link.hidden = !s.inloglink;
  if (s.inloglink) toonInloglink(s.inloglink);
  const knop = (tekst, pad, extra = {}) => el("button", { type: "button", ...extra, onclick: async () => {
    try {
      const r = await api(`/api/piconnect/${pad}`, {});
      if (r.link) toonInloglink(r.link);
      pcMelding("");
    } catch (e) { pcMelding(e.message, true); }
    setTimeout(laadPiConnect, 1500);
  } }, tekst);
  const shellAan = s.regels.some(([k, w]) => k === "Remote shell" && w.startsWith("allowed"));
  $("pc-knoppen").replaceChildren(...(s.geinstalleerd ? [
    s.ingelogd || s.inloglink ? null : knop(t("Koppelen"), "koppelen", { class: "primary" }),
    s.ingelogd ? knop(shellAan ? t("Remote shell uit") : t("Remote shell aan"), shellAan ? "shell-uit" : "shell-aan") : null,
    s.ingelogd ? knop(t("Ontkoppelen"), "ontkoppelen", { class: "danger" }) : null,
  ].filter(Boolean) : []));
}

function toonInloglink(url) {
  const link = $("pc-link");
  link.hidden = false;
  link.replaceChildren(
    el("span", {}, t("Open deze link, log in met je Raspberry Pi ID en bevestig:")),
    el("a", { href: url, target: "_blank", rel: "noopener", style: "color:#141414" }, url));
}

function pcMelding(tekst, isFout = false) {
  const m = $("pc-melding");
  m.hidden = !tekst;
  m.textContent = tekst;
  m.className = isFout ? "fout" : "small";
}
$("herstart-node").addEventListener("click", async () => {
  if (!confirm(t("Node herstarten? De DMX-uitgang staat een paar seconden stil."))) return;
  await api("/api/herstart", {}).catch(() => {});
  await wachtOpHerstart();
  laadSysteem(); laadLogboek();
});
$("herstart-pi").addEventListener("click", async () => {
  if (!confirm(t("De hele Pi herstarten? Dat duurt ongeveer een minuut."))) return;
  await api("/api/herstart-pi", {}).catch(() => {});
});

/* ------------------------------- taal ------------------------------ */

$("taal").addEventListener("click", () => {
  wisselTaal();
  toonVast();
  // Oude meldingen weg; een lopende update blijft staan.
  melding("");
  netMelding("wifi-melding", "");
  pcMelding("");
  const bijwerkKnop = $("bijwerken").querySelector(".nu");
  if (!bijwerkKnop || !bijwerkKnop.disabled) {
    if (bijwerkKnop) bijwerkKnop.remove();
    bijwerkMelding("");
  }
  if ($("wifi-lijst").querySelector("p")) $("wifi-lijst").replaceChildren();
  kiesTab(staat.tab); // bouwt het open scherm opnieuw op
  toonVerbinding();
  if (staat.status) toonStatus();
});

/* ------------------------------- start ----------------------------- */

bouwGrid();
toonEenheid();
kiesTab(localStorage.getItem("node-tab") || "status");
pollStatus();
setInterval(pollStatus, 500);
setInterval(pollKanalen, 150);
setInterval(() => { if (staat.tab === "systeem") { laadSysteem(); laadPiConnect(); } }, 5000);
