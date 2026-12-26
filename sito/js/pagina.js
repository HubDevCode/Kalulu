/* Kalulu, pagina di presentazione: un solo requestAnimationFrame per tutto.
   Le misure si prendono al ridimensionamento; mentre si scorre si scrivono solo transform, opacity e un canvas. */
(() => {
const { K, KALULU } = window;
const { sin, cos, abs, min, max, round, floor, PI } = Math;
const radice = document.documentElement;
const $ = (s, da = document) => da.querySelector(s), $$ = (s, da = document) => [...da.querySelectorAll(s)];
const MOTO = radice.classList.contains("moto");
const stretta = (x, a = 0, b = 1) => min(max(x, a), b);
const tra = (x, a, b) => stretta((x - a) / (b - a));
const dolce = (t) => t * t * (3 - 2 * t);
const lerp = (a, b, k) => a + (b - a) * k;
const pieno = (u, a, b, c, d) => dolce(tra(u, a, b)) * (1 - dolce(tra(u, c, d)));

/* ---------- Lingue ---------- */
// L'inglese è quello scritto nella pagina; l'italiano sta in lingue.js. Si parte in inglese, poi vale la scelta fatta o ?lang=it.
const EN = {};
$$("[data-t]").forEach((e) => { EN[e.dataset.t] = e.innerHTML; });
$$("[data-ta]").forEach((e) => { const [nome, chiave] = e.dataset.ta.split(":"); EN[chiave] = e.getAttribute(nome); });
Object.assign(EN, window.LINGUE.en);
let lingua = "en";
function T(chiave, pezzi = {}) { return (lingua === "it" ? window.LINGUE.it[chiave] : EN[chiave] ?? "").replace(/\{(\w)\}/g, (_, n) => pezzi[n] ?? ""); }
function parla(nuova, ricorda = true) {
  lingua = nuova; radice.lang = nuova; document.title = T("titolo");
  $$("[data-t]").forEach((e) => { e.innerHTML = T(e.dataset.t); });
  $$("[data-ta]").forEach((e) => { const [nome, chiave] = e.dataset.ta.split(":"); e.setAttribute(nome, T(chiave)); });
  $$("[data-img]").forEach((e) => { e.src = `img/${nuova === "it" ? "" : "en/"}app-${e.dataset.img}.webp`; });
  const b = $(".lingua"); b.textContent = nuova === "it" ? "EN" : "IT"; b.lang = nuova === "it" ? "en" : "it"; b.setAttribute("aria-label", T("j.lingua"));
  if (ricorda) try { localStorage.setItem("lingua", nuova); } catch {}
  document.dispatchEvent(new Event("lingua"));
}
$(".lingua").onclick = () => parla(lingua === "it" ? "en" : "it");
{ let scelta = new URLSearchParams(location.search).get("lang"); try { scelta ||= localStorage.getItem("lingua"); } catch {} if (scelta === "it") parla("it", false); }
K.T = T;
const titolo = (b) => (lingua === "en" && b.en) || b.titolo;

/* ---------- Colori ---------- */
const SISTEMA = matchMedia("(prefers-color-scheme: light)");
const chiaro = () => (radice.dataset.tema || (SISTEMA.matches ? "chiaro" : "scuro")) === "chiaro";
const tavole = {};
for (const nome in K.SCHEMI) tavole[nome] = K.SCHEMI[nome].map((s) => s.split(" ").map((h) => K.rgb("#" + h)));
const brani = {};
for (const nome in K.BRANI) { const b = K.BRANI[nome]; brani[nome] = { ...b, tinta: K.rgb(b.tinta), ombra: K.rgb(b.ombra) }; }

/* ---------- Copertine e filmati veri ---------- */
/** La copertina di riserva, disegnata coi colori del brano: si vede se quella vera non arriva. */
const riserve = {};
function riserva(k) {
  if (riserve[k]) return riserve[k];
  const t = document.createElement("canvas"), c = t.getContext("2d"), b = brani[k]; t.width = t.height = 320;
  K.scena(c, K.inquadra(0, 0, 320, 320, b, 1));
  c.fillStyle = "#fff"; c.font = '800 34px "Google Sans Flex", system-ui, sans-serif'; c.textBaseline = "alphabetic";
  const righe = [""]; for (const v of b.titolo.split(" ")) { const r = righe.at(-1); c.measureText(`${r} ${v}`).width > 276 && r ? righe.push(v) : (righe[righe.length - 1] = r ? `${r} ${v}` : v); }
  righe.slice(0, 3).forEach((r, i, tutte) => c.fillText(r, 22, 270 - (tutte.length - 1 - i) * 36, 276));
  c.font = '500 18px "Google Sans Flex", system-ui, sans-serif'; c.globalAlpha = 0.85; c.fillText(b.artista, 22, 298, 276);
  return (riserve[k] = t.toDataURL("image/webp", 0.85));
}
/** Un'immagine con la copertina del brano, alla misura che serve; `subito` non aspetta di essere vicina alla finestra. */
K.arte = (k, lato = 300, subito = false) => {
  const i = new Image(lato, lato); i.alt = ""; i.draggable = false; i.decoding = "async"; if (K.FAMOSI[k]) i.crossOrigin = "anonymous"; if (!subito) i.loading = "lazy";
  i.style.backgroundColor = K.BRANI[k].tinta;
  i.onerror = () => { i.onerror = null; i.removeAttribute("crossorigin"); i.src = riserva(k); };
  i.src = K.indirizzo(k, lato); return i;
};
const figure = {};
/** La copertina da disegnare su un canvas, quando è pronta. */
K.figura = (k) => { const i = (figure[k] ||= K.arte(k, 600, true)); return i.complete && i.naturalWidth ? i : null; };
/** Un filmato vero di un brano ("canvas", "mossa" o "video"): si carica la prima volta che serve e va solo finché lo si guarda. */
const filmati = {};
K.fotogramma = (k, tipo) => {
  const dove = brani[k]?.[tipo]; if (!dove || !MOTO || navigator.connection?.saveData) return null;
  let f = filmati[dove];
  if (!f) {
    const v = document.createElement("video"); Object.assign(v, { crossOrigin: "anonymous", muted: true, loop: true, playsInline: true, preload: "auto", src: dove });
    f = filmati[dove] = { v, visto: 0 };
  }
  f.visto = performance.now();
  if (f.v.paused && !quieto) f.v.play().catch(() => {});
  return f.v.readyState >= 2 && f.v.videoWidth ? f.v : null;
};
setInterval(() => { const ora = performance.now(); for (const f of Object.values(filmati)) if (!f.v.paused && (ora - f.visto > 500 || quieto)) f.v.pause(); }, 400);
/** Riempie un riquadro con un'immagine o un filmato, tagliando quello che avanza. */
K.copri = (c, che, x, y, w, h, zoom = 1) => {
  const lw = che.videoWidth || che.naturalWidth || che.width, lh = che.videoHeight || che.naturalHeight || che.height, r = max(w / lw, h / lh) * zoom;
  c.drawImage(che, x + (w - lw * r) / 2, y + (h - lh * r) / 2, lw * r, lh * r);
};
let messo = "", mio = "s0", nero = false;
/** Colora la pagina come un brano, o a metà tra due. */
function colora(a, b = a, k = 0) {
  k = round(k * 10) / 10;
  const chiave = a + b + k + chiaro() + nero;
  if (chiave === messo) return;
  messo = chiave;
  const n = chiaro() ? 1 : 0, da = tavole[a][n], verso = tavole[b][n];
  K.RUOLI.forEach((ruolo, i) => {
    let c = k ? K.mescola(da[i], verso[i], k) : da[i];
    if (nero && !n) c = ruolo === "surface" ? [0, 0, 0] : ruolo === "low" || ruolo === "container" ? c.map((v) => v / 3) : c;
    radice.style.setProperty("--" + ruolo, K.scritta(c));
  });
}

/* ---------- Attese e misure ---------- */
// L'altezza è quella senza la barra degli indirizzi (100lvh): sul telefono la barra va e viene mentre si scorre, e la pagina non deve accorgersene.
const metro = document.createElement("i"); metro.className = "metro"; metro.setAttribute("aria-hidden", "true"); document.body.append(metro);
const altezza = () => metro.offsetHeight || innerHeight, DITO = matchMedia("(pointer: coarse)").matches;
let W = innerWidth, H = altezza(), y = scrollY, liscio = y, alto = 1, quieto = false;
/** Quanto si risparmia: 0 niente, 1 telefoni, 2 telefoni che non ce la fanno. Lo alza il motore se i fotogrammi arrivano in ritardo. */
let fatica = DITO && W < 900 ? 1 : 0;
/** Dove finiscono la testata e le luci: sopra non ci va niente. */
const cima = () => { let v = 0; for (const e of $$(".testata, .luminarie")) if (e.getClientRects().length) v = max(v, e.offsetTop ? e.offsetTop + e.offsetHeight : parseFloat(getComputedStyle(e).top) + parseFloat(getComputedStyle(e).height)); return v; };
/** Dove comincia, dentro alla scena, un testo appeso in basso: le trasformazioni non contano. */
const testaDi = (el, h) => h - parseFloat(getComputedStyle(el).bottom) - el.offsetHeight;
const tappe = $$("[data-brano]").map((el) => ({ el, brano: el.dataset.brano, nome: el.dataset.nome, su: 0, h: 1 }));
/** Dà a ogni sezione il suo brano: cambia con la stagione. */
function assegna() { for (const t of tappe) if (t.el.dataset.postoBrano) t.brano = K.posto(t.el.dataset.postoBrano); }
assegna(); document.addEventListener("stagione", () => { assegna(); misura(); });
const atti = [];
const vista = new Set();
const occhio = new IntersectionObserver((visti) => visti.forEach((v) => { vista[v.isIntersecting ? "add" : "delete"](v.target); v.target.classList.toggle("vista", v.isIntersecting); sveglia(); }), { rootMargin: "80px" });
const guarda = (el) => { occhio.observe(el); return el; };

function misura() {
  W = radice.clientWidth; H = altezza();
  const s = scrollY, blocchi = $$("main > .blocco, .piede");
  radice.classList.remove("pigra");
  for (const t of tappe) { const r = t.el.getBoundingClientRect(); t.su = r.top + s; t.h = r.height; }
  alto = max(radice.scrollHeight - H, 1);
  // I blocchi lontani tengono il loro posto ma non si ricalcolano: un cambio di colore tocca solo quello che si vede.
  const interne = blocchi.map((b) => { const c = getComputedStyle(b); return b.clientHeight - parseFloat(c.paddingTop) - parseFloat(c.paddingBottom); });
  blocchi.forEach((b, i) => { b.style.containIntrinsicSize = `auto ${interne[i]}px`; });
  radice.classList.add("pigra");
  for (const a of atti) a.misura?.();
  giro?.misura();
  sporco = true; sveglia();
}

/** Con la pagina ferma la copertina è un disegno solo: la stessa scena, coi colori del disco davanti. */
function copertinaFerma() {
  const el = $(".atto-copertina"), tela = $(".scena"), c = tela.getContext("2d"), apertura = $(".apertura"), t0 = tappe.find((t) => t.el === el);
  let w = 1, h = 1, dpr = 1, dove;
  return {
    el: guarda($(".fermo", el)), casa: () => dove,
    misura() {
      w = el.clientWidth; h = apertura.offsetTop + apertura.offsetHeight; dpr = min(devicePixelRatio || 1, 1.75); tela.width = round(w * dpr); tela.height = round(h * dpr); tela.style.height = `${h}px`;
      const riva = apertura.offsetTop + $("h1", apertura).offsetTop - 22, sole = max(min(w * 0.3, (riva - 84) * 0.4), 34);
      dove = w >= 900 ? { sx: w * 0.665, sy: h * 0.38, sr: min(w * 0.165, h * 0.27), by: h * 0.68 } : { sx: w * 0.5, sy: max(riva - sole * 1.18, sole + 80), sr: sole, by: riva };
    },
    muovi() {
      t0.ora = t0.disco; const s = t0.disco ? { ...brani[t0.disco], neve: brani.luci.neve } : brani.luci; c.setTransform(dpr, 0, 0, dpr, 0, 0);
      K.scena(c, { x: 0, y: 0, w, h, ...dove, amp: min(h, H) * 0.02, wl: max(w * 0.42, 420), s, t: 2 }, () => K.disegnaConiglio(c, dove.sx, dove.sy + dove.sr * 0.2, dove.sr * 2.05, "#fff3ee", 2, 0, 0.25)); return false;
    },
  };
}

/* ---------- 1. Copertina: attesa, apertura, forme, aspetti ---------- */
function copertina() {
  const atto = $(".atto-copertina"), tela = $(".scena"), c = tela.getContext("2d");
  const apertura = $(".apertura"), aspetti = $$(".aspetti li"), colori = $(".colori"), cartellino = $(".cartellino");
  const t0 = tappe.find((t) => t.el === atto);
  let w = 1, h = 1, dpr = 1, chiavi = [], sfondo = document.createElement("canvas"), cx = 0, cy = 0, R = 1, largo = true, solchi = null, riva = 0, sole = 60, sottoFigura = 0, bassa = 0;

  const attesa = { via: 0, fine: 0, pronta: false, finita: false };
  const SALTI = ["", "lingua", "strabico", "stupito", ""];
  const DURA = 1900;

  function misuraScena() {
    const r = tela.parentElement.getBoundingClientRect();
    w = r.width; h = r.height; dpr = min(devicePixelRatio || 1, fatica > 1 ? 1 : fatica || w > 1600 ? 1.25 : 1.75);
    tela.width = round(w * dpr); tela.height = round(h * dpr);
    largo = w >= 900;
    cx = largo ? w * 0.68 : w / 2; cy = h * 0.46; R = min(w * 0.23, h * 0.31);
    let cyForme = cy;
    if (!largo) {
      // La figura e il suo cartellino stanno a metà tra le luci e il testo.
      const su = cima() + 6, forme = testaDi(colori, h), sotto = min(...aspetti.map((e) => testaDi(e, h))); sottoFigura = cartellino.offsetHeight ? cartellino.offsetHeight + 12 : 0;
      cyForme = (su + forme - sottoFigura) / 2; cy = (su + sotto - sottoFigura) / 2;
      R = max(min(w * 0.37, (forme - su - sottoFigura - 14) / 2.08, (sotto - su - sottoFigura - 14) / 2.3), 50);
    }
    // Sul telefono il mare arriva dove comincia il titolo, e il coniglio sta tutto sopra.
    const titolo = $("h1", apertura); riva = apertura.offsetTop + titolo.offsetTop - 22; sole = max(min(w * 0.36, (riva - 84) * 0.49), 40);
    const F = K.FORME, r1 = (f, k = 1) => K.raggi(f, R * k);
    const q = largo ? R * 1.32 : min(w * 0.44, R * 1.5);
    const n = K.posto, disco = n("copertina"), film = n("canvas"), video = n("video");
    chiavi = [
      // u: quando la forma è fatta; prima: quanto ci mette; a, b: mezzi lati di quello che c'è dentro.
      { u: 0.1, prima: 0.1, r: K.raggi(K.riquadro(w / 2 + 40, h / 2 + 40, 1)), a: w / 2, b: h / 2, x: w / 2, y: h / 2, brano: "luci", giro: 0 },
      { u: 0.6, prima: 0.5, r: K.raggi(K.riquadro(w * 0.36, h * 0.38, min(w * 0.36, h * 0.38) * 0.96)), a: w * 0.36, b: h * 0.38, x: lerp(w / 2, cx, 0.55), y: lerp(h / 2, cy, 0.55), brano: "luci", giro: 0 },
      { u: 1.05, prima: 0.45, r: r1(F.nove), a: R, b: R, y: cyForme, brano: n("forme0"), giro: 1 },
      { u: 1.55, prima: 0.3, r: r1(F.trifoglio), a: R, b: R, y: cyForme, brano: n("forme1"), giro: 1 },
      { u: 2.05, prima: 0.3, r: r1(F.sole, 1.04), a: R, b: R, y: cyForme, brano: n("forme2"), giro: 1 },
      { u: 2.6, prima: 0.35, r: K.raggi(K.riquadro(R * 0.96, R * 0.96, R * 0.14)), a: R * 0.96, b: R * 0.96, brano: disco, giro: 0, tipo: "mossa" },
      { u: 3.35, prima: 0.4, r: r1(F.cerchio, 0.52), a: R * 0.52, b: R * 0.52, brano: disco, giro: 0, disco: 1 },
      { u: 4.1, prima: 0.4, r: K.raggi(K.riquadro(R * 0.645, R * 1.147, R * 0.12)), a: R * 0.645, b: R * 1.147, brano: film, giro: 0, film: 1, tipo: "canvas" },
      { u: 4.8, prima: 0.35, r: K.raggi(K.riquadro(q, q * 0.62, R * 0.1)), a: q, b: q * 0.62, brano: video, giro: 0, film: 1, tipo: "video" },
    ];
    // I solchi si disegnano una volta sola.
    const D = R * 1.14, l = round(D * 2 * dpr);
    solchi = document.createElement("canvas"); solchi.width = solchi.height = l;
    const s = solchi.getContext("2d"); s.scale(dpr, dpr); s.translate(D, D);
    s.fillStyle = "#0c0c0e"; s.beginPath(); s.arc(0, 0, D - 1, 0, K.TAU); s.fill();
    for (let i = 0; i < 26; i++) { s.strokeStyle = i % 4 ? "#1c1d20" : "#3d4248"; s.beginPath(); s.arc(0, 0, D * (0.5 + i * 0.0188), 0, K.TAU); s.stroke(); }
    const luce = s.createConicGradient(0.6, 0, 0);
    for (const [k, a] of [[0, 0], [0.07, 0.13], [0.14, 0], [0.5, 0], [0.57, 0.13], [0.64, 0], [1, 0]]) luce.addColorStop(k, `rgba(255,255,255,${a})`);
    s.fillStyle = luce; s.beginPath(); s.arc(0, 0, D - 1, 0, K.TAU); s.fill();
  }

  function posa(u) {
    let i = 0; while (i < chiavi.length - 1 && u > chiavi[i + 1].u - chiavi[i + 1].prima) i++;
    const da = chiavi[max(i - 1, 0)], a = chiavi[i], k = i ? dolce(tra(u, a.u - a.prima, a.u)) : 1;
    return { da, a, k, i };
  }

  /** Dove sta il sole e il coniglio quando la scena riempie la pagina. */
  const casa = () => largo
    ? { sx: w * 0.665, sy: h * 0.38, sr: min(w * 0.165, h * 0.27), by: h * 0.68 }
    : { sx: w * 0.5, sy: max(riva - sole * 1.18, sole * 0.78 + 80), sr: sole * 0.78, by: riva };
  /** Il colore del mare e del sole: quello del disco tirato fuori dalla cassa. */
  const mare = () => (t0.disco ? { ...brani[t0.disco], neve: brani.luci.neve } : brani.luci);
  /** Dentro la forma: la scena disegnata, la copertina vera o il suo filmato. */
  function dentro(chiave, q, x, y, a, b, t) {
    const s = brani[chiave.brano];
    if (!s.famoso) { q.s = mare(); return K.scena(c, q); }
    const film = chiave.tipo && K.fotogramma(chiave.brano, chiave.tipo), che = film || K.figura(chiave.brano);
    c.fillStyle = K.scritta(s.tinta); c.fillRect(x - a * 1.3, y - b * 1.3, a * 2.6, b * 2.6);
    if (che) K.copri(c, che, x - a, y - b, a * 2, b * 2, chiave.giro ? 1.1 + 0.03 * sin(t * 0.4) : 1.05);
  }
  /** Canvas e videoclip riempiono anche lo sfondo, sfocati, come nel player dell'app. */
  function alone(chiave, forte) {
    const che = K.fotogramma(chiave.brano, chiave.tipo) || K.figura(chiave.brano); if (!che) return;
    const s = sfondo.getContext("2d"); sfondo.width = 24; sfondo.height = 14;
    s.filter = "blur(1.5px)"; K.copri(s, che, 0, 0, 24, 14, 1.1);
    c.save(); c.globalAlpha = forte; c.imageSmoothingQuality = "high"; c.drawImage(sfondo, -w * 0.04, -h * 0.05, w * 1.08, h * 1.1);
    const v = largo ? c.createLinearGradient(0, 0, w * 0.62, 0) : c.createLinearGradient(0, h, 0, h * 0.4), base = colori1("surface");
    v.addColorStop(0, K.scritta(base, 0.82)); v.addColorStop(0.55, K.scritta(base, 0.62)); v.addColorStop(1, K.scritta(base, 0));
    c.globalAlpha = 1; c.fillStyle = v; c.fillRect(0, 0, w, h);
    c.restore();
  }
  const colori1 = (ruolo) => tavole[t0.ora || "luci"][chiaro() ? 1 : 0][K.RUOLI.indexOf(ruolo)];

  function aspetta(ms, t) {
    // Lo stesso coniglio che cerca un brano nell'app; quando ha trovato, salta e fa le smorfie.
    const cs = casa(), colori = tavole.luci[chiaro() ? 1 : 0], ruolo = (n) => K.scritta(colori[K.RUOLI.indexOf(n)]);
    const f = attesa.fine ? (ms - attesa.fine) / DURA : 0;
    const lato = min(w, h) * (largo ? 0.23 : 0.3), vola = dolce(tra(f, 0.72, 1));
    const x = lerp(w / 2, cs.sx, vola), base = lerp(h / 2, cs.sy, vola);
    const salti = f * 5, n = min(floor(salti), 4), fase = salti - floor(salti);
    const salto = attesa.fine && f < 0.98 ? abs(sin(fase * PI)) * lato * (n === 4 ? 0.2 : 0.55) : 0;
    if (vola > 0) {
      const r = Math.hypot(w, h) * dolce(tra(f, 0.74, 1));
      c.save(); c.beginPath(); c.arc(x, base, max(r, 1), 0, K.TAU); c.clip();
      K.scena(c, { x: 0, y: 0, w, h, sx: x, sy: base, sr: cs.sr * 0.98, by: cs.by + (1 - vola) * h * 0.6, amp: h * 0.02, wl: max(w * 0.42, 420), s: mare(), t });
      c.restore();
    }
    const m = K.carica(attesa.fine ? attesa.fine + (ms - attesa.fine) * 0.6 : ms), tondo = dolce(tra(f, 0.68, 0.86));
    const r = m.raggi.map((v) => lerp(v * lato, cs.sr, tondo));
    // A ogni atterraggio la forma si schiaccia un poco.
    const molla = attesa.fine && !tondo ? 1 - 0.09 * max(0, 1 - fase * 5) : 1;
    c.save(); c.translate(x, base - salto * 0.7 + lato * (1 - molla)); c.scale(2 - molla, molla);
    c.fillStyle = vola ? K.scritta(K.mescola(colori[K.RUOLI.indexOf("primary-container")], K.luce(mare(), 1), vola)) : ruolo("primary-container");
    c.beginPath(); K.traccia(c, r, 0, 0, m.giro); c.fill(); c.restore();
    const inch = K.mescola(colori[K.RUOLI.indexOf("on-primary-container")], K.rgb("#fff3ee"), vola);
    K.disegnaConiglio(c, x, base - salto + lerp(0, cs.sr * 0.2, vola), lerp(lato * 1.26, cs.sr * 2.05, vola), K.scritta(inch), t, attesa.fine ? 1 - dolce(tra(f, 0, 0.12)) : 1, salto ? 0.7 : 0, attesa.fine ? SALTI[n] : "");
    // Le onde passano davanti, così il coniglio spunta dal mare.
    if (vola > 0) K.scena(c, { x: 0, y: 0, w, h, ...cs, by: cs.by + (1 - vola) * h * 0.6, amp: h * 0.02, wl: max(w * 0.42, 420), s: mare(), t, soloOnde: true });
  }
  function disegna(u, ms, t) {
    c.setTransform(dpr, 0, 0, dpr, 0, 0);
    c.clearRect(0, 0, w, h);
    if (!attesa.finita) {
      if (!attesa.via) attesa.via = ms;
      const passati = ms - attesa.via;
      if (!attesa.fine && ((attesa.pronta && passati > 1300) || passati > 4500)) attesa.fine = passati;
      if (attesa.fine && passati - attesa.fine > DURA * 0.86) radice.classList.remove("attesa");
      if (attesa.fine && passati - attesa.fine >= DURA) attesa.finita = true;
      else { aspetta(passati, t); return true; }
    }
    const { da, a, k, i } = posa(u);
    const g = (n, d = 0) => lerp(da[n] ?? d, a[n] ?? d, k);
    const x = lerp(da.x ?? cx, a.x ?? cx, k), yy = lerp(da.y ?? cy, a.y ?? cy, k), ma = g("a"), mb = g("b");
    const disco = g("disco"), film = g("film"), giro = g("giro");
    bassa = yy + max(mb, disco * R * 1.14);
    if (disco > 0.01) {
      const D = R * 1.14 * lerp(0.6, 1, disco);
      c.save(); c.globalAlpha = disco; c.translate(x, yy); c.drawImage(solchi, -D, -D, D * 2, D * 2); c.restore();
    }
    if (film > 0.01) alone(film < 1 && a.film ? a : a.film ? a : da, film * 0.75);
    const r = new Float32Array(180); for (let j = 0; j < 180; j++) r[j] = lerp(da.r[j], a.r[j], k);
    c.save();
    c.beginPath(); K.traccia(c, r, x, yy, giro * ((u - 1) * 1.2 + sin(t * 0.3) * 0.35)); c.clip();
    if (disco > 0.01) { const an = (t * 0.7) % K.TAU, v = (an > PI ? an - K.TAU : an) * dolce(disco); c.translate(x, yy); c.rotate(v); c.translate(-x, -yy); }
    const q = K.inquadra(x - ma, yy - mb, ma * 2, mb * 2, brani.luci, t);
    // La scena è più larga della forma, così non si vede mai il suo bordo.
    const orlo = 0.45 * max(ma, mb); q.x -= orlo; q.w += orlo * 2; q.y -= orlo; q.h += orlo * 2;
    const f = 1 - dolce(tra(u, 0.1, 1.05));
    if (f > 0) {
      const cs = casa(); for (const n in cs) q[n] = lerp(q[n], cs[n], f);
      q.amp = lerp(q.amp, h * 0.02, f); q.wl = lerp(q.wl, max(w * 0.42, 420), f);
    }
    if (u < 1.05) {
      const giu = dolce(tra(u, 0.1, 0.46)), l = q.sr * 2.05; q.s = mare();
      K.scena(c, q, giu < 1 ? () => K.disegnaConiglio(c, q.sx, q.sy + q.sr * 0.2 + giu * l * 0.9, l, "#fff3ee", t, 0, 0.25 + 0.25 * sin(t * 1.8)) : null);
    } else dentro(da, q, x, yy, ma, mb, t);
    if (da.brano !== a.brano && k > 0) {
      // Il brano nuovo si allarga dal centro.
      c.beginPath(); c.arc(x, yy, k * Math.hypot(ma, mb) * 1.15, 0, K.TAU); c.clip();
      dentro(a, q, x, yy, ma, mb, t);
    } else if (da !== a && u >= 1.05 && k > 0) dentro(a, q, x, yy, ma, mb, t);
    c.restore();
    if (disco > 0.01) {
      c.save(); c.globalAlpha = disco;
      c.fillStyle = "#0c0c0e"; c.beginPath(); c.arc(x, yy, R * 0.035, 0, K.TAU); c.fill();
      // Il braccio va dal bordo del disco a quello della copertina.
      const px = x + R * 1.12, py = yy - R * 0.92, punto = tra(u, 3.35, 3.7), ang = lerp(-0.12, 0.3, disco * 0.35 + punto * 0.5), lung = R * 1.32;
      c.translate(px, py); c.rotate(ang); c.lineCap = "round";
      c.strokeStyle = "#d5d5da"; c.lineWidth = R * 0.028; c.beginPath(); c.moveTo(0, 0); c.lineTo(-R * 0.12, lung); c.stroke();
      c.fillStyle = "#d5d5da"; c.beginPath(); c.arc(0, 0, R * 0.12, 0, K.TAU); c.fill();
      c.fillStyle = "#77777d"; c.beginPath(); c.arc(0, 0, R * 0.06, 0, K.TAU); c.fill();
      c.translate(-R * 0.12, lung); c.rotate(0.5); c.fillStyle = K.scritta(tavole[K.posto("copertina")][0][0]); c.fillRect(-R * 0.05, -R * 0.09, R * 0.1, R * 0.2);
      c.restore();
    }
    return true;
  }

  const FASCE = [[2.35, 2.6, 2.92, 3.08], [3.12, 3.34, 3.68, 3.82], [3.86, 4.08, 4.36, 4.5], [4.54, 4.76, 9, 10]];
  let ultimo = "";
  return {
    el: guarda($(".atto-copertina .fermo")), misura: misuraScena, attesa, casa,
    muovi(u, ms, t) {
      disegna(u, ms, t);
      if (!attesa.finita) return true;
      const via = dolce(tra(u, 0.08, 0.6));
      apertura.style.transform = `translate3d(0,${-via * H * 0.35}px,0)`; apertura.style.opacity = 1 - dolce(tra(u, 0.1, 0.48));
      if (apertura.inert !== u > 0.5) apertura.inert = u > 0.5;
      mostra(colori, pieno(u, 0.75, 1.05, 2.15, 2.35), u < 1.5);
      aspetti.forEach((el, i) => mostra(el, pieno(u, ...FASCE[i]), u < FASCE[i][1]));
      cartellino.style.opacity = pieno(u, 0.95, 1.15, 5, 5.25);
      if (!largo) cartellino.style.transform = `translate3d(0,${(bassa + 12).toFixed(1)}px,0)`; else if (cartellino.style.transform) cartellino.style.transform = "";
      const { a, k } = posa(u), nome = k > 0.3 || a.brano === "luci" ? a.brano : posa(a.u - a.prima - 0.01).a.brano;
      // Le copertine che stanno per servire si caricano prima.
      for (const p of chiavi) if (p.brano !== "luci" && abs(p.u - u) < 1.3) K.figura(p.brano);
      if (nome !== ultimo) { ultimo = nome; cartellino.dataset.suona = nome; cartellino.setAttribute("aria-label", T("j.suona", { b: brani[nome].titolo, a: brani[nome].artista })); $("b", cartellino).textContent = titolo(brani[nome]); $("span", cartellino).textContent = brani[nome].artista; }
      cartellino.inert = !(u > 0.95 && u < 5.2);
      t0.ora = nome === "luci" ? t0.disco || nome : nome;
      return true;
    },
    ferma() { disegna(0, 0, 0.8); },
  };
}
/** Una didascalia che entra dal basso ed esce verso l'alto. */
function mostra(el, o, entra) {
  el.style.opacity = o.toFixed(3);
  el.style.transform = `translate3d(0,${((1 - o) * (entra ? 46 : -46)).toFixed(1)}px,0)`;
}

/* ---------- 2. Il player in 3D ---------- */
function player() {
  const el = $(".atto-player"), tel = $(".telefono", el), strati = $$(".strato", el), voci = $$(".strati li", el), finestra = $(".finestra", el);
  const testo = $(".testo-player", el), titolo = $("h2", testo), due = $(".due-forme", el), disco = $(".disco", el), braccio = $(".braccio", el), altre = $$(".altra", el);
  const t0 = tappe.find((t) => t.el === el);
  const passi = $(".strati", el); let largo = true, lato = 300, medi = [0, 0, 0];
  const Z = [0, 0, 1, 2, 3, 4], VIA = 1.45, PASSO = 0.42;
  return {
    el: guarda($(".fermo", el)), misura() {
      largo = W >= 900; lato = tel.offsetWidth; medi = [0, 0, 0]; finestra.style.top = "";
      if (largo) return;
      // Sul telefono la figura sta a metà tra le luci e il testo di quel momento: il titolo, i cinque pezzi, le due forme.
      const h = el.querySelector(".fermo").offsetHeight, su = cima(), base = parseFloat(getComputedStyle(testo).bottom);
      const teste = [h - base - titolo.offsetHeight, h - base - max(...voci.map((v) => v.offsetHeight)), testaDi(due, h)];
      medi = teste.map((v) => (su + v) / 2 - h / 2); finestra.style.top = `${h / 2 + medi[2]}px`;
    },
    muovi(u, ms, t) {
      const entra = dolce(tra(u, -0.95, 0.35)), apre = dolce(tra(u, 0.65, 1.15)), scoppia = dolce(tra(u, 1.25, 1.75)) * (1 - dolce(tra(u, 3.55, 3.95))), coppia = dolce(tra(u, 3.95, 4.6));
      const e = scoppia * lato * (largo ? 0.36 : 0.31);
      // Il telefono arriva sdraiato, si raddrizza, si apre a strati e poi lascia posto al computer.
      const rx = lerp(62, 6, entra) + scoppia * 8 - coppia * 4, ry = lerp(-28, -16, entra) + apre * 10 - scoppia * 44 + coppia * 14 + sin(t * 0.7) * 1.6;
      const rz = lerp(24, 0, entra) + scoppia * 2;
      const dx = largo ? lerp(W * 0.18, W * 0.26, scoppia) + coppia * W * 0.17 : lerp(0, W * 0.3, scoppia) + coppia * W * 0.27;
      const dy = lerp(H * 0.12, 0, entra) + (largo ? scoppia * H * 0.03 - coppia * H * 0.09 : lerp(lerp(medi[0], medi[1], scoppia), medi[2] + H * 0.02, coppia));
      tel.style.transform = `translate3d(${dx.toFixed(1)}px,${dy.toFixed(1)}px,${(coppia * 60).toFixed(1)}px) rotateX(${rx.toFixed(2)}deg) rotateY(${ry.toFixed(2)}deg) rotateZ(${rz.toFixed(2)}deg) scale(${(lerp(1, largo ? 0.7 : 0.62, coppia) - scoppia * (largo ? 0.17 : 0.34)).toFixed(3)})`;
      const attivo = stretta(floor((u - VIA) / PASSO), 0, 4);
      tel.style.setProperty("--lastra", scoppia.toFixed(2));
      for (let i = 1; i < 6; i++) {
        const sale = (1 - apre) * lato * 2.2, spicca = scoppia > 0.5 && i - 1 === attivo ? lato * 0.1 : 0;
        const giu = sale * (i === 1 ? 1 : 1 + i * 0.05);
        // Finché sale, ogni strato è tagliato al bordo dello schermo: niente deve uscire dal telefono.
        strati[i].style.clipPath = apre < 1 ? `inset(0 0 ${giu.toFixed(1)}px 0 round 0 0 ${(lato * 0.137).toFixed(1)}px ${(lato * 0.137).toFixed(1)}px)` : "";
        strati[i].style.transform = `translate3d(0,${giu.toFixed(1)}px,${(Z[i] * e + i * 0.6 + (i > 1 ? spicca * scoppia : 0)).toFixed(1)}px)`;
        strati[i].style.opacity = apre < 0.02 ? 0 : 1;
        strati[i].classList.toggle("acceso", scoppia > 0.5 && i - 1 === attivo);
      }
      disco.style.transform = `rotate(${(t * 40 % 360).toFixed(1)}deg)`;
      braccio.style.transform = `rotate(${(-14 + 22 * tra(u, 1.1, 4.4)).toFixed(1)}deg)`;
      const cambio = dolce(tra(u, 3.95, 4.2)); altre.forEach((a) => { a.style.opacity = cambio; a.previousElementSibling.style.opacity = 1 - cambio; });
      voci.forEach((v, i) => { const a = VIA + i * PASSO; mostra(v, pieno(u, a - 0.02, a + 0.1, a + 0.32, a + 0.42), u < a + 0.2); });
      const o = largo ? dolce(tra(u, -0.1, 0.25)) * (1 - dolce(tra(u, 3.6, 3.85))) : pieno(u, -0.1, 0.25, 1.15, 1.4);
      mostra(titolo, o, u < 1);
      finestra.style.opacity = dolce(tra(u, 3.9, 4.15));
      finestra.style.transform = `translate3d(${(largo ? lerp(W * 0.3, -W * 0.1, coppia) : lerp(W * 0.6, 0, coppia)).toFixed(1)}px,${(largo ? -H * 0.1 : 0).toFixed(1)}px,-140px) translate(-50%,-50%) rotateX(4deg) rotateY(${lerp(-70, 13, coppia).toFixed(2)}deg)`;
      mostra(due, dolce(tra(u, 4.25, 4.6)), true);
      t0.ora = K.posto(u > 3.95 ? "altra" : "dentro");
      return true;
    },
  };
}

/* ---------- 3. I testi ---------- */
function testi() {
  const el = $(".atto-testi"), scorre = $(".scorre", el), prime = 8;
  let mete = [], gruppi = [], tempi = [], trad = [], quante = 0, dove = 0, chi = "";
  /** Le righe cantate, grandi, con la traduzione sotto. */
  function scrivi() {
    chi = K.posto("testi");
    const righe = K.PAROLE[chi].filter((r) => r[1]); tempi = righe.map((r) => r[0]); gruppi = [];
    scorre.replaceChildren(...righe.map((r) => {
      const p = document.createElement("p"), sotto = document.createElement("small");
      const parole = r[1].split(/\s+/).map((v) => { const e = document.createElement("span"); e.className = "parola"; e.textContent = v; return e; });
      p.lang = chi === "stille" ? "de" : "it"; sotto.className = "traduzione"; sotto.lang = r[3] ? lingua : "en"; sotto.textContent = (lingua === "it" && r[3]) || r[2];
      p.append(...parole.flatMap((e) => [e, " "]), sotto); gruppi.push(parole); return p;
    }));
    quante = gruppi.slice(0, prime).flat().length; trad = $$(".traduzione", el);
    $(".cantante-nome", el).textContent = `${brani[chi].artista}, ${brani[chi].anno}`;
    mete = $$("p", scorre).map((r) => r.offsetTop + r.offsetHeight / 2); sporco = true;
  }
  scrivi(); for (const e of ["lingua", "stagione"]) document.addEventListener(e, scrivi);
  if (!MOTO) return null;
  return {
    el: guarda($(".fermo", el)),
    misura() { mete = $$("p", scorre).map((r) => r.offsetTop + r.offsetHeight / 2); },
    muovi(u, ms, t, atto) {
      // Se il brano suona, le parole seguono lui; altrimenti chi scorre.
      const secondi = K.ascolto?.brano === chi && K.ascolto.va ? K.ascolto.secondi() : -1;
      let riga = 0, parte = 0;
      if (secondi >= 0) {
        riga = max(tempi.findLastIndex((s) => s <= secondi), 0);
        const fine = tempi[riga + 1] ?? secondi + 9; parte = secondi < tempi[0] ? 0 : stretta((secondi - tempi[riga]) / min(fine - tempi[riga], gruppi[riga].length * 1.9 + 1));
      } else {
        const n = tra(u, 0.05, atto.fine - 0.15) * (quante + 1); let da = 0;
        gruppi.slice(0, prime).forEach((g, i) => { if (n >= da) { riga = i; parte = stretta((n - da) / g.length); } da += g.length; });
      }
      const prossima = secondi >= 0 ? riga : min(riga + 1, prime - 1), meta = lerp(mete[riga], mete[prossima], dolce(tra(parte, 0.82, 1)));
      dove = abs(meta - dove) > H * 2 ? meta : lerp(dove, meta, secondi >= 0 ? 0.09 : 0.35);
      scorre.style.transform = `translate3d(0,${(-dove).toFixed(1)}px,0)`;
      gruppi.forEach((g, r) => g.forEach((s, i) => {
        const k = r < riga ? 1 : r > riga ? 0 : dolce(stretta(parte * g.length * 1.02 - i)), viva = k > 0 && k < 1, stato = k.toFixed(2) + (r < riga);
        if (s.stato !== stato) { s.stato = stato; s.style.opacity = r < riga ? 0.42 : 0.3 + 0.7 * k; s.style.transform = viva ? `translateY(${(-6 * sin(k * PI)).toFixed(1)}px)` : ""; }
      }));
      trad.forEach((e, r) => { const o = r === riga ? 1 : r < riga ? 0.4 : 0.3; if (e.stato !== o) { e.stato = o; e.style.opacity = o; } });
      return secondi >= 0 || abs(meta - dove) > 0.5;
    },
  };
}

/** Una striscia che si trascina di lato, col dito o col mouse; in verticale la pagina scorre come sempre.
    `prendi` all'inizio, `muovi` coi pixel percorsi, `lascia` con la velocità in pixel al millisecondo. */
K.trascina = (el, { prendi, muovi, lascia }) => {
  let presa = null, mossa = false; el.classList.add("trascina");
  el.addEventListener("pointerdown", (e) => { if (e.button || !e.isPrimary) return; mossa = false; presa = { id: e.pointerId, x: e.clientX, ultima: e.clientX, ms: e.timeStamp, v: 0 }; });
  addEventListener("pointermove", (e) => {
    if (e.pointerId !== presa?.id) return; if (e.pointerType === "mouse" && !e.buttons) return molla(e);
    if (!mossa) { if (abs(e.clientX - presa.x) < 8) return; mossa = true; presa.x = presa.ultima = e.clientX; el.classList.add("presa"); prendi(); return; }
    presa.v = lerp(presa.v, (e.clientX - presa.ultima) / max(e.timeStamp - presa.ms, 1), 0.4); presa.ultima = e.clientX; presa.ms = e.timeStamp; muovi(e.clientX - presa.x);
  }, { passive: true });
  function molla(e) {
    if (e.pointerId !== presa?.id) return; const { v, ms } = presa; presa = null; el.classList.remove("presa"); if (!mossa) return;
    lascia(e.timeStamp - ms < 80 ? v : 0); setTimeout(() => { mossa = false; }, 0);
  }
  for (const f of ["pointerup", "pointercancel"]) addEventListener(f, molla);
  el.addEventListener("click", (e) => { if (mossa) { e.stopPropagation(); e.preventDefault(); } }, true); el.addEventListener("dragstart", (e) => e.preventDefault());
};

/* ---------- 4. Il DJ ---------- */
function dj() {
  const el = $(".atto-dj"), corsie = $$(".corsia canvas", el), fasi = $$(".fasi li", el), a = $(".piatto-a", el), b = $(".piatto-b", el);
  const t0 = tappe.find((t) => t.el === el), CAMBI = [0.34, 0.5, 0.66];
  // Le onde sono quelle vere delle due anteprime, banda per banda: dodici battute misurate una volta, in famosi.js.
  const CIFRE = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ", leggi = (k) => { const [bassi, medi, alti] = K.FAMOSI[k].onda.split(" ").map((r) => [...r].map((c) => CIFRE.indexOf(c) / 61)); return [alti, bassi, medi]; };
  const onde = [leggi("billie"), leggi("lucky")], TINTE = [["#8fb8ff", "#ffd166"], ["#3f6df0", "#e8930c"], ["#6f93f5", "#f4b13d"]];
  let lungo = 1, da = 0;
  // Le onde si trascinano: il punto toccato resta sotto al dito, e la pagina scorre di quanto serve.
  if (MOTO) {
    const viaggio = () => t0.h - H + H * 0.15, vai = (y, come) => scrollTo({ top: stretta(y, t0.su, t0.su + t0.h - H), behavior: come }), quanto = (dx) => dx / lungo / 0.66 * viaggio();
    K.trascina($(".corsie", el), { prendi() { da = scrollY; }, muovi(dx) { vai(da - quanto(dx), "instant"); }, lascia(v) { if (abs(v) > 0.25) vai(scrollY - quanto(stretta(v, -2.5, 2.5) * 220), "smooth"); } });
  }
  return {
    el: guarda($(".fermo", el)),
    misura() {
      lungo = max(W * 3.2, 1900);
      corsie.forEach((tela, n) => {
        const h = tela.parentElement.clientHeight, d = min(devicePixelRatio || 1, 1.5, 8000 / lungo), c = tela.getContext("2d"), passo = 5;
        tela.width = round(lungo * d); tela.height = round(h * d); tela.style.width = lungo + "px";
        c.scale(d, d);
        const quante = floor(lungo / passo);
        for (let i = 0; i < quante; i++) {
          const x = i * passo, p = x / lungo, k = dolce(tra(p, CAMBI[n] - 0.05, CAMBI[n] + 0.05));
          // Sopra il brano che esce, sotto quello che entra.
          for (const [chi, forza, su] of [[0, 1 - k, -1], [1, k, 1]]) {
            const v = onde[chi][n][i % 384], alto = max(v * (h / 2 - 4) * (0.12 + 0.88 * forza), 1.2);
            c.fillStyle = TINTE[n][chi]; c.globalAlpha = 0.22 + 0.78 * forza;
            c.beginPath(); c.roundRect(x, su < 0 ? h / 2 - 1 - alto : h / 2 + 1, passo - 1.6, alto, 1.6); c.fill();
          }
        }
      });
    },
    muovi(u, ms, t, atto) {
      const p = MOTO ? lerp(0.17, 0.83, tra(u, -0.15, atto.fine)) : 0.54, x = W / 2 - p * lungo;
      for (const c of corsie) c.style.transform = `translate3d(${x.toFixed(1)}px,0,0)`;
      const fase = CAMBI.filter((v) => p >= v - 0.02).length;
      if (MOTO) fasi.forEach((f, i) => { if (f.stato !== (i === fase)) { f.stato = i === fase; f.style.transition = "opacity .3s"; f.style.opacity = +(i === fase); } });
      const k = tra(p, 0.34, 0.68);
      a.style.opacity = lerp(1, 0.45, k); b.style.opacity = lerp(0.45, 1, k);
      pagina.mix?.([CAMBI.map((v) => 1 - dolce(tra(p, v - 0.05, v + 0.05))), CAMBI.map((v) => dolce(tra(p, v - 0.05, v + 0.05)))], k);
      if (MOTO) t0.misto = ["billie", "lucky", k];
      return false;
    },
  };
}

/* ---------- Cose che entrano scorrendo, senza bloccare la pagina ---------- */
function schermo() {
  const s = $(".inclina"), t = { su: 0, h: 1 };
  return { el: guarda(s), misura() { s.style.transform = ""; const r = s.getBoundingClientRect(); t.su = r.top + scrollY; t.h = r.height; },
    muovi() {
      const k = 1 - dolce(tra(liscio + H, t.su, t.su + H * 0.85));
      s.style.transform = k ? `perspective(1400px) rotateX(${(k * 26).toFixed(2)}deg) rotateY(${(k * 22).toFixed(2)}deg) scale(${(1 - k * 0.12).toFixed(3)})` : "";
      return false;
    } };
}

/* ---------- Il mini player ---------- */
function mini() {
  const el = $(".mini"), nome = $("b", el), brano = $("p span", el), corsa = $(".corsa div", el), onda = $(".corsa svg", el), c = $("canvas", el).getContext("2d"), play = $(".play", el);
  let d = "M0 6"; for (let x = 0; x < 1200; x += 12) d += `q6 ${x / 12 % 2 ? 7 : -7} 12 0`;
  $("path", onda).setAttribute("d", d);
  const forma = K.raggi(K.FORME.nove, 59), voci = $$(".testata nav a");
  let detto = "", disegnato = "";
  $(".prima", el).onclick = () => vai(-1); $(".dopo", el).onclick = () => vai(1);
  if (!MOTO) play.remove();
  play.onclick = () => (giro.va ? giro.ferma() : giro.parti());
  function vai(verso) {
    // Il DJ e le due sezioni dei dati valgono una tappa ciascuno, col nome.
    if (giro?.va) return giro.salta(verso);
    const punti = tappe.filter((t, i) => !i || t.nome !== tappe[i - 1].nome), ora = punti.findLastIndex((t) => scrollY >= t.su - H * 0.5);
    const meta = punti[stretta(ora + verso, 0, punti.length - 1)];
    scrollTo({ top: meta.su, behavior: MOTO ? "smooth" : "auto" });
  }
  return {
    aggiorna(tappa, chiave, t) {
      const s = chiave === mio || !brani[chiave] ? { titolo: T("j.miei"), artista: "" } : brani[chiave].suono ? brani[chiave] : { titolo: T("j.pagina"), artista: "" };
      const apertura = tappa === tappe[0] && liscio < H * 2.2, segnale = tappa.nome + chiave + apertura + lingua + titolo(s);
      if (detto !== segnale) {
        detto = segnale; nome.textContent = T("n." + tappa.nome); brano.textContent = s.artista ? `${titolo(s)}, ${s.artista}` : titolo(s);
        voci.forEach((v) => { const qui = $(v.hash)?.closest("[data-nome]")?.dataset.nome === tappa.nome; qui && !apertura ? v.setAttribute("aria-current", "true") : v.removeAttribute("aria-current"); });
      }
      const p = giro ? giro.quanto(y) : stretta(liscio / alto);
      corsa.style.transform = `translate3d(${(p * 100 - 100).toFixed(2)}%,0,0)`;
      const g = quieto || !MOTO ? 0 : t * 0.5, segno = chiave + mio + (quieto || !MOTO ? "" : round(t * 20));
      if (segno !== disegnato) {
        disegnato = segno;
        onda.style.transform = `translate3d(${(-(t * 14) % 24).toFixed(1)}px,0,0)`;
        c.clearRect(0, 0, 120, 120); c.save(); c.beginPath(); K.traccia(c, forma, 60, 60, g); c.clip();
        const foto = brani[chiave]?.suono && K.figura(chiave); foto ? K.copri(c, foto, 0, 0, 120, 120, 1.04) : K.scena(c, K.inquadra(0, 0, 120, 120, brani[chiave] || coloreMio(), 1)); c.restore();
        if (brani[chiave]?.suono && !foto) disegnato = "";
      }
    },
  };
}

/* ---------- 7. I tuoi colori ---------- */
const coloreMio = () => { const t = K.rgb(K.SEMI[+mio.slice(1)] || K.BRANI[mio].tinta); return { tinta: t, ombra: t.map((v) => v * 0.22) }; };
function tuo() {
  const el = guarda($(".prova")), semi = $(".semi"), dischi = $(".semi-dischi"), tela = $("canvas", el).getContext("2d"), play = $(".play", el);
  const FORME = ["sole", "quattro", "sei", "sette", "nove", "dodici", "trifoglio", "nuvola", "panino"];
  let forma = -1;
  const DISCHI = ["vida", "flowers", "albachiara", "soldi", "mina", "natking"];
  let disco = "vida";
  /** Scegliendo un colore la copertina resta quella, come nell'app; scegliendo un disco, i colori sono i suoi. */
  const dipingi = () => {
    const f = K.figura(disco); tela.clearRect(0, 0, 360, 360);
    if (f) K.copri(tela, f, 0, 0, 360, 360); else { K.scena(tela, K.inquadra(0, 0, 360, 360, brani[disco], 1)); setTimeout(dipingi, 400); }
    $(".titolo", el).textContent = brani[disco].titolo; $(".artista", el).textContent = brani[disco].artista;
  };
  DISCHI.forEach((k) => {
    const l = document.createElement("label"), n = document.createElement("input"), p = document.createElement("span");
    n.type = "radio"; n.name = "seme"; n.setAttribute("aria-label", `${brani[k].titolo}, ${brani[k].artista}`); p.append(K.arte(k, 120));
    n.onchange = () => { mio = disco = k; dipingi(); sporco = true; sveglia(); };
    l.append(n, p); dischi.append(l);
  });
  K.SEMI.forEach((s, i) => {
    const l = document.createElement("label"), n = document.createElement("input"), p = document.createElement("span");
    n.type = "radio"; n.name = "seme"; n.checked = !i;  p.style.setProperty("--c", s);
    n.onchange = () => { mio = "s" + i; sporco = true; sveglia(); };
    l.append(n, p); semi.append(l);
  });
  const forma0 = () => el.dataset.stile === "vinile" ? "var(--f-cerchio)" : "var(--f-quadro)";
  $("canvas", el).style.setProperty("--f", forma0());
  $$("[name=stile]").forEach((n) => n.onchange = () => { el.dataset.stile = n.value; forma = -1; $("canvas", el).style.setProperty("--f", forma0()); });
  $$("[name=barra]").forEach((n) => n.onchange = () => { el.dataset.barra = n.value; });
  $$("[name=modo]").forEach((n) => n.onchange = () => { nero = n.value === "nero"; metti(n.value === "chiaro" ? "chiaro" : "scuro"); });
  $(".arte", el).onclick = () => { forma = (forma + 1) % FORME.length; $("canvas", el).style.setProperty("--f", `var(--f-${FORME[forma]})`); nomina(); };
  const nomina = () => {
    $(".forma-nome", el).textContent = forma < 0 ? T("tocca") : T("j.dove", { f: T("forme").split("|")[forma], i: forma + 1, n: FORME.length });
    $$("input", semi).forEach((n, i) => n.setAttribute("aria-label", T("semi").split("|")[i]));
  };
  document.addEventListener("lingua", nomina); nomina();
  play.onclick = () => { const va = el.hasAttribute("data-fermo"); el.toggleAttribute("data-fermo", !va); play.setAttribute("aria-pressed", va); play.setAttribute("aria-label", T(va ? "j.disco0" : "j.disco1")); $("use", play).setAttribute("href", va ? "#i-pausa" : "#i-play"); };
  $$("[name=anima]").forEach((n) => n.onchange = () => { quieto = n.value === "no"; radice.classList.toggle("quiete", quieto); sporco = true; sveglia(); });
  dipingi();
}
function metti(tema) {
  radice.dataset.tema = tema; radice.toggleAttribute("data-nero", nero && tema === "scuro");
  try { localStorage.setItem("tema", tema); } catch {}
  segnaTema();
}
function segnaTema() {
  const c = chiaro();
  $(".tema").setAttribute("aria-label", T(c ? "j.scuro" : "j.chiaro"));
  const modo = $(`[name=modo][value=${c ? "chiaro" : nero ? "nero" : "scuro"}]`); if (modo) modo.checked = true;
  $$("meta[name=theme-color]").forEach((m) => { m.content = c ? "#fff8f6" : "#130d0b"; });
  sporco = true; sveglia();
}
$(".tema").onclick = () => { nero = false; metti(chiaro() ? "scuro" : "chiaro"); };
SISTEMA.addEventListener("change", segnaTema); document.addEventListener("lingua", segnaTema);

/* ---------- 6. Ventaglio ---------- */
$$(".ventaglio article").forEach((a, _, tutti) => $("button", a).onclick = () => {
  tutti.forEach((x) => { x.classList.toggle("aperta", x === a); $("button", x).setAttribute("aria-expanded", x === a); });
  setTimeout(rimisura, 520);
  // Se quello che si chiude stava sopra, il titolo toccato non deve sparire dietro alla testata.
  if (giro?.va || W >= 900) return;
  const fine = performance.now() + 560, su = cima() + 8; let basta = false; addEventListener("touchstart", () => { basta = true; }, { once: true, passive: true });
  (function tieni() { const v = a.getBoundingClientRect().top; if (v < su) scrollBy({ top: v - su, behavior: "instant" }); if (!basta && performance.now() < fine) requestAnimationFrame(tieni); })();
});

/* ---------- 10. Il coniglio in fondo ---------- */
function coniglioGrande() {
  const el = guarda($(".coniglio-grande")), fondo = $(".fondo", el), linee = $(".linee", el), pieni = $(".pieni", el), testa = $("g", el);
  const SMORFIE = ["lingua", "strabico", "stupito", "denti"];
  let quale = -1, da = -9e9, passato = -1;
  el.onclick = () => { quale = (quale + 1) % 4; da = performance.now(); passato = -1; sveglia(); if (!MOTO) { disegna(0.8, SMORFIE[quale], 0); } };
  function disegna(t, faccia, salto, forte = 0) {
    const m = K.carica(t * 1000 * 0.35), p = []; K.traccia({ moveTo: (x, y) => p.push("M", x.toFixed(1), y.toFixed(1)), lineTo: (x, y) => p.push("L", x.toFixed(1), y.toFixed(1)), closePath: () => p.push("Z") }, m.raggi.map((v) => v * 325), 330, 330, m.giro);
    fondo.setAttribute("d", p.join(" "));
    const [l, s] = K.coniglio(t, 0, forte, faccia); linee.setAttribute("d", l); pieni.setAttribute("d", s);
    testa.setAttribute("transform", `translate(82 ${(82 - salto).toFixed(1)}) scale(.75)`);
  }
  disegna(0.8, "", 0);
  return { el, muovi(u, ms, t) {
    const q = (ms - da) / 1000, fa = q < 1.4, salto = q < 0.9 ? abs(sin(q / 0.45 * PI)) * 90 : 0;
    if (!fa && t - passato < 0.032 && t >= passato) return true;
    passato = t; disegna(t, fa ? SMORFIE[quale] : "", salto, fa ? 0.6 : 0.2 + 0.2 * sin(t * 1.8)); return true;
  } };
}

/* ---------- Scaricamento ---------- */
const FILE = Object.keys(KALULU.file);
function scaricamento() {
  const tasto = $("#prendi"), scritta = $("span", tasto), detto = $(".versione"), riprova = $("#riprova"), elenco = $(".file");
  let mio = null, uscita = null, stato = "cerca", preso = "";
  const peso = (voce) => T("f.peso", { t: T(`f.${voce}.t`), m: uscita.file[voce].mega });
  /** Collega un pulsante al suo file, o lo spegne: senza indirizzo non si può premere. */
  const collega = (a, voce) => {
    const file = uscita?.file[voce];
    if (file) { a.href = file.indirizzo; a.removeAttribute("aria-disabled"); a.removeAttribute("role"); } else { a.removeAttribute("href"); a.setAttribute("aria-disabled", "true"); a.setAttribute("role", "link"); }
    a.onclick = file ? () => { preso = voce; dire(); } : null;
  };
  const righe = FILE.map((voce) => {
    const riga = document.createElement("li"), a = document.createElement("a"), icona = $("svg", tasto).cloneNode(true);
    a.rel = "noreferrer"; a.append(...["b", "span", "small"].map((t) => document.createElement(t)), icona); riga.append(a); elenco.append(riga);
    return { voce, a };
  });
  function dire() {
    for (const { voce, a } of righe) {
      const [nome, per, quanto] = a.children;
      collega(a, voce); a.setAttribute("aria-current", mio?.file === voce);
      nome.textContent = T(`f.${voce}`); per.textContent = T(`f.${voce}.p`);
      quanto.textContent = uscita?.file[voce] ? peso(voce) : stato === "pronta" ? T("j.manca") : "";
    }
    const voce = mio?.file, c_e = voce && uscita?.file[voce], sistema = voce && T(`f.${voce.split("-")[0]}`);
    riprova.hidden = stato !== "rete"; tasto.hidden = stato === "rete" || (mio && !voce);
    collega(tasto, voce);
    scritta.textContent = voce ? T(c_e || stato === "cerca" ? "j.prendi" : "j.presto", { s: sistema }) : T("scarica");
    const frasi = [];
    if (preso) frasi.push(T("j.partito"), T(`j.dopo.${preso.split("-")[0]}`));
    else {
      if (mio?.caso) frasi.push(T(`j.${mio.caso}`));
      if (stato === "cerca") frasi.push(T("j.cerca"));
      else if (stato === "rete") frasi.push(T("j.rete"));
      else if (uscita.prima) frasi.push(T("j.vecchia"), uscita.numero && T("j.prima", { n: uscita.numero }));
      else frasi.push(c_e ? T("j.versione", { n: uscita.numero, f: peso(voce) }) : voce ? T("j.senza", { n: uscita.numero, s: sistema }) : T("j.scegli", { n: uscita.numero }));
    }
    detto.textContent = frasi.filter(Boolean).join(" ");
  }
  async function cerca() {
    stato = "cerca"; dire();
    mio ??= await KALULU.sistema();
    try { uscita = await KALULU.ultima(); stato = "pronta"; if (KALULU.inArrivo && uscita.numero.localeCompare(KALULU.inArrivo, "en", { numeric: true }) >= 0) radice.classList.remove("in-arrivo"); } catch { stato = "rete"; }
    dire();
  }
  riprova.onclick = async () => { await cerca(); (riprova.hidden && !tasto.hidden ? tasto : riprova).focus(); };
  document.addEventListener("lingua", dire); dire();
  const una = new IntersectionObserver((v) => { if (v.some((x) => x.isIntersecting)) { una.disconnect(); cerca(); } }, { rootMargin: "600px" });
  una.observe($("#scarica"));
}

/* ---------- Il motore ---------- */
let sporco = true, inCoda = 0, prima = 0, tempo = 0.8, barra;
/** Se scorrendo i fotogrammi arrivano in ritardo, la pagina si alleggerisce da sola. */
let eraMs = 0, tardi = 0;
function controlla(ms, manca) {
  const vero = ms - eraMs; eraMs = ms; if (fatica > 1 || abs(manca) < 1 || vero > 250) return;
  tardi = vero > 22 ? tardi + 1 : max(tardi - 0.4, 0);
  if (tardi > 24) { tardi = 0; fatica++; radice.dataset.fatica = fatica; rimisura(); }
}
/** Rimisurare costa: si aspetta che la pagina sia ferma. */
let ferma = 0; const rimisura = () => { clearTimeout(ferma); ferma = setTimeout(() => (abs(scrollY - liscio) > 1 || performance.now() - scorso < 160 ? rimisura() : misura()), 120); };
let scorso = -999;
/** Quando la barra degli indirizzi è in vista copre il fondo della scena: le scritte in basso si alzano di altrettanto. */
let alzate = "";
function scansa() {
  const su = MOTO && W < 900 ? stretta(H - innerHeight, 0, 140) : 0, quanto = su ? `0 ${-su}px` : ""; if (quanto === alzate) return; alzate = quanto;
  for (const e of $$(".didascalia, .testo-player, .due-forme, .scaletta-lati, .passi, .trovato")) e.style.translate = quanto;
}
function sveglia() { if (!inCoda) inCoda = requestAnimationFrame(passo); }
if (fatica) radice.dataset.fatica = fatica;
function passo(ms) {
  inCoda = 0;
  const dt = min(ms - prima, 60) || 16; prima = ms;
  if (!quieto) tempo += dt / 1000;
  y = giro?.va ? giro.passo(dt / 1000) : scrollY;
  const manca = y - liscio;
  liscio = MOTO && abs(manca) > 0.4 && abs(manca) < H * 2.5 ? liscio + manca * (1 - Math.exp(-dt / (DITO ? 38 : 85))) : y; // Col dito la pagina deve stare attaccata al dito.
  if (MOTO) controlla(ms, manca);
  const mosso = liscio !== passo.era || sporco; passo.era = liscio;
  let vivo = false;
  for (const a of atti) {
    if (!vista.has(a.el) && !(a.attesa && !a.attesa.finita)) continue;
    if (!mosso && a.riposa && (quieto || !MOTO)) continue;
    if (!mosso && a.riposa === 2) continue;
    const t = a.tappa, u = t ? (liscio - t.su) / H : 0;
    a.riposa = a.muovi(u, ms, tempo, { fine: t ? t.h / H - 1 : 1 }) ? 1 : 2;
    if (a.riposa === 1) vivo = true;
  }
  // La tappa in mezzo alla finestra decide i colori.
  let ora = tappe[0]; for (const t of tappe) if (liscio + H * 0.55 >= t.su) ora = t;
  const chiave = ora.brano === "s0" ? mio : ora.ora || ora.brano;
  if (ora.misto) colora(...ora.misto); else colora(chiave);
  barra.aggiorna(ora, ora.misto ? (ora.misto[2] > 0.5 ? "lucky" : "billie") : chiave, tempo);
  sporco = false;
  if (document.hidden) return;
  if (giro?.va || liscio !== y || (MOTO && !quieto) || (atti[0].attesa && !atti[0].attesa.finita && MOTO)) sveglia();
}

let giro = null;
// Ciò che serve a prova.js e a giro.js.
const pagina = K.pagina = { brani, tavole, tappe, mix: null, casa: null, vista, guarda, misura, cima, altezza: () => H, fatica: () => fatica, T, minuti: (s) => `${floor(s / 60)}:${String(floor(s % 60)).padStart(2, "0")}`, sveglia(tutto) { if (tutto) sporco = true; sveglia(); }, aggiungi(a, tappa) { guarda(a.el); if (tappa) a.tappa = tappe.find((t) => t.el === tappa); atti.push(a); a.misura?.(); }, rifai() { sporco = true; sveglia(); } };
document.addEventListener("lingua", () => { sporco = true; requestAnimationFrame(misura); });
function avvia() {
  barra = mini();
  const con = (a, sel) => { if (a) { a.tappa = sel && tappe.find((t) => t.el === $(sel)); atti.push(a); } return a; };
  const prima = con(MOTO ? copertina() : copertinaFerma(), ".atto-copertina"); pagina.casa = prima.casa;
  if (!MOTO) testi();
  if (MOTO) { con(player(), ".atto-player"); con(testi(), ".atto-testi"); con(schermo()); }
  con(dj(), ".atto-dj"); con(coniglioGrande());
  tuo(); scaricamento(); segnaTema(); misura();
  if (MOTO) { giro = K.Giro(pagina, tappe); giro.misura(); }
  if (prima.attesa) {
    const pronto = () => { prima.attesa.pronta = true; };
    // Chi arriva a metà pagina, o ha fretta, non aspetta.
    const salta = () => { if (!prima.attesa.finita) { prima.attesa.finita = true; radice.classList.remove("attesa"); sveglia(); } };
    if (location.hash.length > 1 || scrollY > H * 0.5) salta();
    Promise.all([document.fonts?.ready, new Promise((f) => (document.readyState === "complete" ? f() : addEventListener("load", f, { once: true })))]).then(pronto);
    for (const e of ["wheel", "touchmove", "keydown", "pointerdown"]) addEventListener(e, salta, { once: true, passive: true });
    setTimeout(salta, 8000);
  }
  addEventListener("scroll", () => { scorso = performance.now(); sveglia(); }, { passive: true });
  addEventListener("resize", () => { if (radice.clientWidth !== W || altezza() !== H) misura(); scansa(); }); scansa();
  new ResizeObserver(() => { if (abs(document.body.offsetHeight - avvia.alto) > 2) { avvia.alto = document.body.offsetHeight; rimisura(); } }).observe(document.body);
  document.fonts?.ready.then(misura);
  document.addEventListener("visibilitychange", sveglia);
  // «Player» porta al primo aspetto, non all'inizio della scena.
  if (MOTO) $$('a[href="#aspetti"]').forEach((l) => l.addEventListener("click", (e) => { e.preventDefault(); scrollTo({ top: H * 2.75, behavior: "smooth" }); history.replaceState(null, "", "#aspetti"); }));
  if (MOTO && location.hash === "#aspetti") scrollTo(0, H * 2.75);
}
avvia();
})();
