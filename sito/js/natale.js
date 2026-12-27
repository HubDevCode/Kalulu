/* Il Natale della pagina: la neve che cade, si posa e si sposta, le luci, il cappello del coniglio, le colline innevate.
   Si accende da "stagione" in config.js; chi guarda lo spegne dal fiocco in alto e la scelta resta. Lo stile è in css/natale.css. */
(() => {
const { K, KALULU } = window, radice = document.documentElement;
if (!KALULU.festa()) return;
const { sin, abs, min, max, round, floor, ceil, random, hypot, sqrt, PI } = Math;
const $ = (s, da = document) => da.querySelector(s), $$ = (s, da = document) => [...da.querySelectorAll(s)];
const stretta = (x, a = 0, b = 1) => min(max(x, a), b), lerp = (a, b, k) => a + (b - a) * k;
const MOTO = radice.classList.contains("moto"), NS = "http://www.w3.org/2000/svg";
const acceso = () => radice.classList.contains("natale");

/* ---------- L'interruttore ---------- */
const tasto = $(".festa");
function segna() { tasto.setAttribute("aria-pressed", acceso()); for (const g of $$("#coniglio .cappello")) g.style.display = acceso() ? "inline" : "none"; const i = $('link[rel="icon"][type="image/svg+xml"]'); i.href = acceso() ? "img/icona-natale.svg" : "img/icona.svg"; }
tasto.onclick = () => {
  radice.classList.toggle("natale");
  try { localStorage.setItem("natale", acceso() ? "si" : "no"); } catch {}
  segna(); K.BRANI.luci.neve = acceso(); if (K.pagina) K.pagina.brani.luci.neve = acceso();
  document.dispatchEvent(new Event("stagione")); K.pagina?.rifai();
};
K.BRANI.luci.neve = acceso();

/* ---------- Il cappello ---------- */
// Nelle misure del coniglio (forme.js): il bordo sta sull'archetto delle cuffie, la punta cade a destra.
const CAPPELLO = [
  ["#d3202c", "M 240 268 C 252 158 306 58 396 58 C 462 60 506 128 514 214 C 494 188 474 174 452 170 C 456 206 456 250 450 298 Z"],
  ["#a5131e", "M 452 170 C 444 142 430 124 408 112 C 428 142 436 172 434 222 C 434 254 432 276 430 292 L 450 298 C 456 250 456 206 452 170 Z"],
  ["#fffaf3", "M 226 246 C 296 226 386 234 456 270 C 478 282 474 326 446 322 C 384 292 306 284 240 300 C 208 306 198 256 226 246 Z"],
  ["#fffaf3", "M 548 226 A 34 34 0 1 0 480 226 A 34 34 0 1 0 548 226 Z"],
];
const cappelloSvg = () => { const g = document.createElementNS(NS, "g"); g.setAttribute("class", "cappello"); for (const [fill, d] of CAPPELLO) { const p = document.createElementNS(NS, "path"); p.setAttribute("fill", fill); p.setAttribute("d", d); p.setAttribute("stroke", "none"); g.append(p); } return g; };
$("#coniglio").append(cappelloSvg()); $(".coniglio-grande g").append(cappelloSvg());
segna();
const pezzi = CAPPELLO.map(([c, d]) => [c, new Path2D(d)]), coniglioNudo = K.disegnaConiglio;
/** I pezzi del cappello, se è Natale: li mette anche il coniglio di comica.js. */
K.cappello = () => (acceso() ? pezzi : null);
K.disegnaConiglio = (c, x, y, l, colore, t, cerca = 0, forte = 0, faccia = "") => {
  coniglioNudo(c, x, y, l, colore, t, cerca, forte, faccia); if (!acceso()) return;
  // Segue il dondolio della testa, con lo stesso conto di forme.js.
  const battito = sin(t * (1.8 + 4.2 * cerca)), su = -abs(battito) * (3 + 8 * cerca) - forte * 10;
  c.save(); c.translate(x - l / 2, y - l / 2); c.scale(l / 560, l / 560); c.translate(-50, -50);
  c.translate(330, 560); c.rotate(battito * (0.012 + 0.035 * cerca)); c.translate(-330, -560 + su);
  for (const [tinta, p] of pezzi) { c.fillStyle = tinta; c.fill(p); }
  c.restore();
};

/* ---------- Le onde diventano colline innevate ---------- */
const scenaNuda = K.scena, STELLE = Array.from({ length: 70 }, (_, i) => [abs(sin(i * 12.9898) * 43758.5453) % 1, abs(sin(i * 78.233) * 43758.5453) % 1, 0.5 + (i % 5) * 0.28]);
function abete(c, x, y, l, colore) {
  c.fillStyle = colore; c.beginPath(); c.rect(x - l * 0.03, y - l * 0.12, l * 0.06, l * 0.16);
  for (const [su, largo, alto] of [[0.08, 0.3, 0.42], [0.32, 0.24, 0.38], [0.56, 0.17, 0.44]]) { c.moveTo(x - l * largo, y - l * su); c.quadraticCurveTo(x - l * largo * 0.4, y - l * (su + alto * 0.35), x, y - l * (su + alto)); c.quadraticCurveTo(x + l * largo * 0.4, y - l * (su + alto * 0.35), x + l * largo, y - l * su); c.quadraticCurveTo(x, y - l * (su - 0.05), x - l * largo, y - l * su); }
  c.fill();
}
K.scena = (c, o, dietro) => {
  if (!o.s.neve || !acceso()) return scenaNuda(c, o, dietro);
  const { x, y, w, h, by, amp, wl, s, t } = o, cresta = (i, px) => { const l = wl * (1.25 + i * 0.3), va = i * 1.9 + t * 0.01; return by + i * amp * 2.6 - amp * 0.6 + amp * 2.1 * (sin(px / l * PI * 2 + va) + 0.3 * sin(px / l * PI * 4.2 - va * 1.4)); };
  // Il cielo, il sole e il coniglio sono quelli di sempre; le onde le coprono le colline.
  if (!o.soloOnde) {
    c.save(); c.beginPath(); c.rect(x, y, w, by + amp * 3 - y); c.clip();
    scenaNuda(c, { ...o, by: y + h * 2 }, () => {
      c.fillStyle = "#fff"; for (const [sx, sy, r] of STELLE) { c.globalAlpha = 0.25 + 0.5 * abs(sin(t * 0.7 + sx * 30)); c.beginPath(); c.arc(x + sx * w, y + sy * (by - y) * 0.8, r, 0, 7); c.fill(); } c.globalAlpha = 1;
      dietro?.();
    }); c.restore();
  }
  const passo = max(w / 90, 5);
  for (let i = 0; i < 3; i++) {
    const fondo = K.mescola(K.luce(s, [0.5, 0.34, 0.2][i]), [232, 240, 255], [0.42, 0.66, 0.9][i]), ombra = K.mescola(K.luce(s, 0.12), [150, 172, 214], [0.3, 0.4, 0.42][i]);
    for (let a = 0; a < 7; a++) { const px = (abs(sin((i * 7 + a) * 12.9898) * 43758.5453) % 1) * w; if (w > 900 ? i && px < w * 0.56 : abs(x + px - o.sx) < o.sr * 1.35) continue; const l = (w > 900 ? h : min(h, (by - y) * 2.4)) * (0.075 + i * 0.03) * (0.7 + (a % 3) * 0.24); abete(c, x + px, cresta(i, px) + 4, l, K.scritta(K.mescola(K.luce(s, 0.06), [22, 52, 48], 0.55 - i * 0.05))); }
    const g = c.createLinearGradient(0, by + i * amp * 2.6 - amp * 2, 0, by + i * amp * 2.6 + (y + h - by) * 0.7);
    g.addColorStop(0, K.scritta(fondo)); g.addColorStop(1, K.scritta(ombra)); c.fillStyle = g;
    c.beginPath(); c.moveTo(x, y + h); for (let px = 0; px <= w + passo; px += passo) c.lineTo(x + px, cresta(i, px)); c.lineTo(x + w + passo, y + h); c.closePath(); c.fill();
  }
  // Più in basso si scurisce, così le scritte chiare si leggono.
  const v = c.createLinearGradient(0, by, 0, y + h); v.addColorStop(0, K.scritta(K.luce(s, 0), 0)); v.addColorStop(w > 900 ? 0.5 : 0.12, K.scritta(K.luce(s, 0), 0.52)); v.addColorStop(1, K.scritta(K.luce(s, 0), 0.82)); c.fillStyle = v; c.fillRect(x, by - amp * 3, w, y + h - by + amp * 3);
  if (w > 900) { const l = c.createLinearGradient(x, 0, x + w * 0.5, 0); l.addColorStop(0, K.scritta(K.luce(s, 0), 0.72)); l.addColorStop(0.65, K.scritta(K.luce(s, 0), 0.5)); l.addColorStop(1, K.scritta(K.luce(s, 0), 0)); c.fillStyle = l; const su = o.soloOnde ? by - amp * 3 : y; c.fillRect(x, su, w * 0.5, y + h - su); }
};

/* ---------- Le luci ---------- */
const luci = document.createElementNS(NS, "svg"), COLORI = ["#ff5148", "#ffc53d", "#4fd08a", "#6db7ff", "#fff1cf"]; let bulbi = [];
luci.setAttribute("class", "luminarie"); luci.setAttribute("aria-hidden", "true"); document.body.append(luci);
function appendi() {
  const w = innerWidth - 24, n = max(floor(w / 118), 3), l = (w - 56) / n, cala = 17; let filo = "", dentro = "", k = 0;
  for (let i = 0; i < n; i++) {
    const x = 28 + i * l; filo += `M${x} 9Q${x + l / 2} ${9 + cala * 2} ${x + l} 9`;
    for (const q of [0.2, 0.5, 0.8]) { const bx = x + l * q, by = 9 + cala * 2 * 2 * q * (1 - q), storto = (q - 0.5) * -26; dentro += `<g style="--l:${COLORI[k % 5]};--i:${k % 5}" data-i="${k % 5}" transform="translate(${bx.toFixed(1)} ${by.toFixed(1)}) rotate(${storto.toFixed(0)})"><circle class="alone" fill="url(#alone-${k % 5})" cy="9" r="21"/><rect class="attacco" x="-2.600" y="-1" width="5.200" height="5" rx="1.500"/><path class="bulbo" d="M-3 4C-6.500 8-5 14 0 17C5 14 6.500 8 3 4Z"/><ellipse class="riflesso" cx="-1.500" cy="9" rx="1" ry="2.200"/></g>`; k++; }
  }
  luci.innerHTML = `<defs>${COLORI.map((t, i) => `<radialGradient id="alone-${i}"><stop offset="0" stop-color="${t}" stop-opacity=".62"/><stop offset="1" stop-color="${t}" stop-opacity="0"/></radialGradient>`).join("")}</defs><path class="filo" d="${filo}"/>${dentro}`;
  bulbi = [0, 1, 2, 3, 4].map((i) => $$(`[data-i="${i}"]`, luci));
}
appendi();
/** Con la musica ogni colore segue la sua fascia di suono. */
let accese = false;
function lampeggia() {
  const l = MOTO && K.ascolto?.livelli?.(); if (!l) { if (conta % 60 === 0) luci.dataset.turno = conta / 60 % 5; if (accese) { accese = false; for (const g of bulbi.flat()) g.style.removeProperty("--accesa"); } return; } accese = true; delete luci.dataset.turno;
  bulbi.forEach((g, i) => { const v = stretta((l[[1, 5, 12, 20, 30][i]] - 0.25) * 1.7, 0.12); for (const b of g) b.style.setProperty("--accesa", v.toFixed(2)); });
}

/* ---------- La neve ---------- */
// Cade su un canvas fisso; quella posata sta in un canvas piccolo dentro all'oggetto che la regge, così scorre con lui e si ridisegna solo se cambia.
// Si comincia puliti. Quasi tutti i fiocchi si sciolgono appena toccano; ogni oggetto ne tiene un velo, e quando ha avuto la sua parte non ne prende più.
const tela = document.createElement("canvas"), c = tela.getContext("2d"); tela.className = "neve"; tela.setAttribute("aria-hidden", "true");
const CELLA = 3, RAGGIO = 24, POSA = 0.45, debole = (navigator.hardwareConcurrency || 8) <= 4 || (navigator.deviceMemory || 8) <= 3;
let W = 1, H = 1, fiocchi = [], grani = [], sciolti = [], piani = [], vento = 0, chiaro = false, scritte = [];
// Chi regge la neve: dove si appende, che cosa la regge, altezza massima del velo, raggio degli angoli.
const DOVE = [[".testata", "", 6, 30], [".mini", "", 7, 34], [".scatola", ".app", 11, 24], [".fila-filmati li", ".filmato", 9, 30], [".risposte summary", "", 6, 14], [".apertura .tasto, .scarica .tasto", "", 5, 28], [".solco", "", 4, 24], [".cantante", "", 6, 28]];
const occhio = new IntersectionObserver((v) => { for (const x of v) { if (x.target.piano) x.target.piano.vicino = x.isIntersecting; else x.isIntersecting ? inVista.add(x.target) : inVista.delete(x.target); } });
const inVista = new Set();
/** Un piano: un oggetto coi suoi bordi. Un bordo è una fila di colonnine larghe CELLA; `base` dice di quanto il profilo sta sotto alla riga. */
function piano(el, larga, alta, tetto) { const p = { el, larga, alta, tetto, bordi: [], vicino: false, retto: false, sporco: false, x: 0, y: 0, k: 1 }; el.piano = p; piani.push(p); return p; }
function bordo(p, x, y, base, tetto, giro = 14) {
  const n = base.length, cima = new Float32Array(n);
  for (let i = 0; i < n; i++) { let lato = 0; for (; lato < giro; lato++) if (!(abs(base[i - lato - 1] - base[i - lato]) < 3.4) || !(abs(base[i + lato + 1] - base[i + lato]) < 3.4)) break; cima[i] = isNaN(base[i]) ? 0 : tetto * sqrt(lato / giro) * (0.75 + 0.25 * sin(i * 0.11 + x)); }
  // La parte di neve che gli spetta: finita quella, basta, anche se la si spazza via.
  p.bordi.push({ x, y, n, base, cima, h: new Float32Array(n), mosso: 0, resta: cima.reduce((a, b) => a + b, 0) * 0.6 });
}
const angolo = (n, w, r) => Float32Array.from({ length: n }, (_, i) => { const x = min((i + 0.5) * CELLA, w - (i + 0.5) * CELLA); return x < r ? r - sqrt(max(r * r - (r - x) ** 2, 0)) : 0; });
const lastra = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
/** Il profilo superiore di una parola disegnata: per ogni colonna, dove comincia l'inchiostro. Dentro alle pance e sui tratti bassi no. */
function profilo(w, h, disegna) {
  const lw = lastra.canvas.width = max(round(w / CELLA), 1), lh = lastra.canvas.height = max(round(h), 1); lastra.setTransform(1 / CELLA, 0, 0, 1, 0, 0); disegna(lastra);
  const d = lastra.getImageData(0, 0, lw, lh).data, base = new Float32Array(lw).fill(NaN); let alto = lh;
  for (let i = 0; i < lw; i++) for (let y = 0; y < lh; y++) if (d[(y * lw + i) * 4 + 3] > 110) { base[i] = y; alto = min(alto, y); break; }
  return base.map((v) => (v > alto + h * 0.36 ? NaN : v));
}
function lettere(el) {
  const s = getComputedStyle(el), corpo = parseFloat(s.fontSize), r0 = el.getBoundingClientRect(), giro = document.createTreeWalker(el, NodeFilter.SHOW_TEXT), r = document.createRange(), k = r0.width / el.offsetWidth || 1, p = piano(el, el.offsetWidth, el.offsetHeight, corpo * 0.1);
  for (let n; (n = giro.nextNode());) for (const m of n.data.matchAll(/\S+/g)) {
    r.setStart(n, m.index); r.setEnd(n, m.index + m[0].length); const q = r.getBoundingClientRect(); if (!q.width || q.height > corpo * 1.9 * k) continue;
    const w = q.width / k, h = q.height / k;
    bordo(p, (q.left - r0.left) / k, (q.top - r0.top) / k, profilo(w, h, (l) => {
      l.font = `${s.fontWeight} ${corpo}px ${s.fontFamily}`; l.fontStretch = "semi-expanded"; l.letterSpacing = s.letterSpacing === "normal" ? "0px" : s.letterSpacing;
      const f = l.measureText(m[0]); l.fillStyle = "#000"; l.scale(w / f.width, 1); l.fillText(m[0], 0, f.fontBoundingBoxAscent);
    }), max(corpo * 0.1, 3), 5);
  }
}
function raccogli() {
  occhio.disconnect(); inVista.clear(); for (const p of piani) { p.tela?.remove(); delete p.el.piano; } piani = []; grani = []; sciolti = []; scritte = [];
  if (!acceso() || !MOTO) return;
  for (const [dove, cosa, alto, raggio] of DOVE) for (const el of $$(dove)) {
    const su = cosa ? $(cosa, el) : el, w = su?.offsetWidth; if (!(w > 30)) continue;
    bordo(piano(el, el.offsetWidth, el.offsetHeight, alto), cosa ? su.offsetLeft : 0, cosa ? su.offsetTop : 0, angolo(floor(w / CELLA), w, min(parseFloat(getComputedStyle(su).borderTopLeftRadius) || 0, raggio, su.offsetHeight / 2)), alto);
  }
  for (const el of $$("h1, main h2:not(.nascosto), .piede h2")) if (el.offsetWidth) lettere(el);
  // Il davanzale: il fondo della finestra.
  bordo(piano(soglia, W, 0, 12), 0, 0, new Float32Array(floor(W / CELLA) + 1), 12);
  for (const p of piani) { if (getComputedStyle(p.el).position === "static") p.el.style.position = "relative"; occhio.observe(p.el); }
  for (const e of $$("main p, main h1, main h2, main h3, main li, summary, .app, .tracce li")) if (!e.piano) occhio.observe(e);
  leggi();
}
/** Dove sta ogni oggetto in vista. Si guarda ogni tanto e a pagina ferma: mentre scorre non si posa niente. */
function leggi() {
  for (const p of piani) {
    p.retto = false; if (!p.vicino) continue;
    const r = p.el.getBoundingClientRect(), k = r.width / p.larga; if (r.bottom < -20 || r.top > H + 20) continue;
    let o = 1; for (let e = p.el, i = 0; e && i < 6; e = e.parentElement, i++) { if (e.style.opacity) o *= +e.style.opacity; if (e.inert) o = 0; }
    // Chi è girato, sdraiato o trasparente non ne prende.
    p.retto = o > 0.7 && k > 0.5 && (!p.alta || abs(r.height / (p.alta * k) - 1) < 0.12); p.x = r.left; p.y = r.top; p.k = k;
  }
  scritte.length = 0; for (const e of inVista) { const r = e.getBoundingClientRect(); if (r.width) scritte.push([r.left - 6, r.top - 4, r.right + 6, r.bottom + 4]); }
}
const grano = (x, y, vx, vy, r) => { if (grani.length < 160) grani.push({ x, y, vx, vy, r, a: 1 }); };
/** Aggiunge una manciata morbida attorno a una colonnina, finché ce n'è da dare. */
function posa(p, b, i, quanta) {
  for (let j = -12; j <= 12; j++) { const q = i + j; if (!(b.cima[q] > 0)) continue; const v = min(quanta * (1 - (j / 13) ** 2) ** 2 * (0.8 + random() * 0.4), max(b.cima[q] - b.h[q], 0), b.resta); b.h[q] += v; b.resta -= v; }
  p.sporco = true;
}
/** Dopo una spinta la neve troppo ripida scivola, e dai bordi cade. */
function assesta(p, b) {
  let mossa = false;
  for (let giro = 0; giro < 2; giro++) for (let k = 0; k < b.n; k++) {
    const i = giro ? b.n - 1 - k : k, hi = b.h[i]; if (hi <= 0) continue;
    for (const j of giro ? [i - 1, i + 1] : [i + 1, i - 1]) {
      const vuoto = !(b.cima[j] >= 0) || isNaN(b.base[j]), salto = vuoto ? hi - p.tetto * 0.6 : (hi - b.base[i]) - (b.h[j] - b.base[j]) - 2.3; if (salto <= 0.05) continue;
      const via = min(salto * 0.3, b.h[i]); b.h[i] -= via; mossa = true;
      if (!vuoto) b.h[j] += via; else if (random() < via * 0.3) grano(p.x + (b.x + (j + 0.5) * CELLA) * p.k, p.y + (b.y + (b.base[i] || 0) - hi * 0.5) * p.k, (j - i) * (8 + random() * 22), 10, 0.9 + random());
    }
    // Un mucchio spinto troppo in alto si scioglie piano.
    if (b.h[i] > b.cima[i] * 1.8 + 2) { b.h[i] -= 0.25; mossa = true; }
  }
  b.mosso = mossa ? 2 : b.mosso - 1; p.sporco = true;
}

/* Il dito o il mouse: un disco che scava, spinge di lato e alza fiocchi. */
const mano = { x: -999, y: -999, da: null, vx: 0, vy: 0, forza: 0, passi: [] };
function tocca(x, y) { mano.passi.push([x, y]); if (mano.passi.length > 16) mano.passi.shift(); }
if (MOTO) {
  addEventListener("pointermove", (e) => { if (e.pointerType !== "touch") tocca(e.clientX, e.clientY); }, { passive: true });
  addEventListener("touchmove", (e) => tocca(e.touches[0].clientX, e.touches[0].clientY), { passive: true });
  addEventListener("touchstart", (e) => { mano.da = null; mano.passi.length = 0; tocca(e.touches[0].clientX, e.touches[0].clientY); }, { passive: true });
  document.addEventListener("pointerleave", () => { mano.da = null; });
}
function scava(x, y, vx, vy) {
  const verso = vx < 0 ? -1 : 1;
  for (const p of piani) {
    if (!p.retto || !p.tela || x < p.x - RAGGIO || x > p.x + p.larga * p.k + RAGGIO || y < p.y - RAGGIO - 30 || y > p.y + p.alta * p.k + RAGGIO) continue;
    const px = (x - p.x) / p.k, py = (y - p.y) / p.k;
    for (const b of p.bordi) {
      const c0 = (px - b.x) / CELLA, rc = RAGGIO / CELLA; if (c0 < -rc || c0 > b.n + rc) continue;
      let presa = 0;
      for (let i = max(floor(c0 - rc), 0); i <= min(c0 + rc, b.n - 1); i++) {
        if (!(b.h[i] > 0)) continue;
        const d = (i - c0) / rc, mezzo = RAGGIO * sqrt(max(1 - d * d, 0)), linea = b.y + b.base[i]; if (py + mezzo < linea - b.h[i] || py - mezzo > linea) continue;
        const resta = max(linea - py - mezzo, 0), via = b.h[i] - resta; if (via > 0) { b.h[i] = resta; presa += via; }
      }
      if (presa < 0.3) continue;
      b.mosso = 3; p.sporco = true;
      // Un terzo si ammucchia davanti alla mano, un po' vola, il resto si scioglie.
      const dove = c0 + verso * (rc + 1); let resto = presa * 0.36;
      for (let j = 0; j < 9; j++) { const q = round(dove + verso * j); if (!(b.cima[q] > 0)) break; const v = min(resto * 0.2, 4); b.h[q] += v; resto -= v; }
      for (let j = min(ceil(presa / 5), 7); j > 0; j--) grano(x + verso * random() * RAGGIO, y + (random() - 0.6) * 14, vx * (0.15 + random() * 0.3) + (random() - 0.5) * 80, min(vy * 0.3, 50) - 50 - random() * 130, 0.9 + random() * 1.8);
    }
  }
}
function muoviMano() {
  const passi = mano.passi.splice(0); mano.forza *= 0.9; if (passi.length && !scorre && conta - letto > 8) guarda();
  for (const [x, y] of passi) {
    if (mano.da) {
      const [ax, ay] = mano.da, d = hypot(x - ax, y - ay), n = min(ceil(d / 9), 24), vx = (x - ax) * 60 / passi.length, vy = (y - ay) * 60 / passi.length;
      if (!scorre) for (let i = 1; i <= n; i++) scava(lerp(ax, x, i / n), lerp(ay, y, i / n), vx, vy);
      mano.vx = lerp(mano.vx, vx, 0.5); mano.vy = lerp(mano.vy, vy, 0.5); mano.forza = min(d / 14 + mano.forza, 1);
    }
    mano.da = [x, y]; mano.x = x; mano.y = y;
  }
}

/* Fiocchi, in tre profondità: i lontani piccoli e lenti, i vicini grandi. Toccano gli oggetti solo quelli davanti. */
const nuovo = (f = {}, y = -20) => { const z = random() ** 1.5; return Object.assign(f, { x: random() * (W + 200) - 100, y, z, r: 1.1 + z * 3.1, fase: random() * 99, ox: 0, oy: 0, a: 1, cristallo: z > 0.82 && random() < 0.5, giro: random() * 6, tocca: z > 0.3 }); };
/** Il bordo su cui sta passando un fiocco sceso da y0 a y, se c'è. */
function sotto(x, y0, y) {
  for (const p of piani) {
    if (!p.retto || x < p.x || x > p.x + p.larga * p.k || y < p.y - 40 || y0 > p.y + p.alta * p.k) continue;
    const px = (x - p.x) / p.k, a = (y0 - p.y) / p.k, z = (y - p.y) / p.k;
    for (const b of p.bordi) { const i = floor((px - b.x) / CELLA); if (!(b.cima[i] > 0.8)) continue; const linea = b.y + b.base[i] - b.h[i]; if (a <= linea + 1 && z >= linea) return [p, b, i]; }
  }
}
let tempo = 0, conta = 0, letto = 0, scorre = 0;
function guarda() { letto = conta; leggi(); }
function passo(dt) {
  tempo += dt; conta++; vento = 16 * sin(tempo * 0.13) + 11 * sin(tempo * 0.31 + 2); const attrito = 0.965 ** (dt * 60);
  if (scorre && (scorre -= dt) <= 0) { scorre = 0; guarda(); } else if (!scorre && conta - letto > 40) guarda();
  muoviMano();
  for (const f of fiocchi) {
    const prima = f.y, mx = f.x - mano.x, my = f.y - mano.y;
    if (mano.forza > 0.03 && abs(mx) < 120 && abs(my) < 120) { const k = max(1 - hypot(mx, my) / 120, 0) ** 2 * mano.forza; f.ox = stretta(f.ox + (mano.vx * 0.1 + mx * 1.6) * k, -420, 420); f.oy = stretta(f.oy + (mano.vy * 0.1 + my * 1.6) * k, -420, 420); }
    f.ox *= attrito; f.oy *= attrito; f.x += (vento * (0.4 + f.z) + 13 * sin(tempo * (0.7 + f.z * 0.6) + f.fase) + f.ox) * dt; f.y += (26 + f.z * 70 + f.oy) * dt; f.giro += dt * (0.4 + f.z);
    let sopra = false; if (!scorre) for (const s of scritte) if (f.x > s[0] && f.x < s[2] && f.y > s[1] && f.y < s[3]) { sopra = true; break; }
    f.a += ((sopra ? 0.1 : 1) - f.a) * min(dt * 7, 1);
    if (f.y > H + 20 || f.x < -130 || f.x > W + 130) nuovo(f);
    else if (f.tocca && !scorre && f.y > prima) {
      const s = sotto(f.x, prima, f.y); if (!s) continue;
      // Il primo oggetto è la testata, larga quanto la finestra: quasi tutti le passano dietro, sennò sotto non nevicherebbe.
      const testata = s[0] === piani[0]; if (random() < (testata ? 0.75 : 0.25)) { f.tocca = testata; continue; }
      if (random() < POSA && s[1].resta > 0) posa(...s, f.r * 0.8);
      sciolti.push({ x: f.x, y: f.y, r: f.r, a: f.a }); nuovo(f);
    }
  }
  for (let i = sciolti.length - 1; i >= 0; i--) if ((sciolti[i].a -= dt * 1.6) <= 0) { sciolti[i] = sciolti.at(-1); sciolti.pop(); }
  for (let i = grani.length - 1; i >= 0; i--) {
    const g = grani[i], prima = g.y; g.vy += 560 * dt; g.vx *= 0.985; g.x += g.vx * dt; g.y += g.vy * dt; g.a -= dt * 1.1;
    let via = g.a <= 0 || g.y > H + 10; if (!via && !scorre && g.vy > 60) { const s = sotto(g.x, prima, g.y); if (s) { via = true; if (random() < 0.2) posa(...s, g.r * 0.4); } }
    if (via) { grani[i] = grani.at(-1); grani.pop(); }
  }
  for (const p of piani) if (p.tela && p.vicino) { for (const b of p.bordi) if (b.mosso > 0) assesta(p, b); }
}

/* Disegno */
const batuffolo = document.createElement("canvas"), stella = document.createElement("canvas");
function prepara() {
  const tinta = chiaro ? "121,146,190" : "255,255,255"; batuffolo.width = batuffolo.height = 32; let p = batuffolo.getContext("2d"), g = p.createRadialGradient(16, 16, 0, 16, 16, 16);
  g.addColorStop(0, `rgba(${tinta},1)`); g.addColorStop(0.45, `rgba(${tinta},.9)`); g.addColorStop(1, `rgba(${tinta},0)`); p.fillStyle = g; p.fillRect(0, 0, 32, 32);
  stella.width = stella.height = 48; p = stella.getContext("2d"); p.translate(24, 24); p.strokeStyle = `rgb(${tinta})`; p.lineWidth = 2.6; p.lineCap = "round";
  for (let i = 0; i < 6; i++) { p.rotate(PI / 3); p.beginPath(); p.moveTo(0, 0); p.lineTo(0, -20); p.moveTo(-5, -17); p.lineTo(0, -12); p.lineTo(5, -17); p.stroke(); }
}
/** La neve posata su un oggetto, nel suo canvas: nasce col primo fiocco. */
function dipingi(p) {
  p.sporco = false; const su = ceil(p.tetto * 2.4) + 4, giu = p.bordi.reduce((v, b) => max(v, b.y + b.base.reduce((m, x) => (x > m ? x : m), 0)), 0) + 8, q = min(devicePixelRatio || 1, 2);
  if (!p.tela) { const t = p.tela = document.createElement("canvas"); t.className = "posata"; t.setAttribute("aria-hidden", "true"); t.width = ceil(p.larga * q); t.height = ceil((su + giu) * q); t.style.cssText = `width:${p.larga}px;height:${su + giu}px;top:${-su}px`; p.el.append(t); p.c = t.getContext("2d"); }
  const c = p.c; c.setTransform(q, 0, 0, q, 0, 0); c.clearRect(0, 0, p.larga, su + giu); c.translate(0, su);
  for (const b of p.bordi) {
    const g = c.createLinearGradient(0, b.y - p.tetto, 0, b.y + p.tetto * 2 + 5); g.addColorStop(0, "#fff"); g.addColorStop(0.55, chiaro ? "#eaf1fc" : "#f1f6ff"); g.addColorStop(1, chiaro ? "#a9bfe2" : "#b9cbea"); c.fillStyle = g; c.beginPath(); let da = -1;
    for (let i = 0; i <= b.n; i++) {
      const pieno = b.h[i] > 0.4, x = b.x + (i + 0.5) * CELLA, y = b.y + b.base[i] - b.h[i];
      if (pieno && da < 0) { da = i; c.moveTo(x - CELLA * 0.4, b.y + b.base[i] + 0.6); c.lineTo(x, y); }
      else if (pieno) { const y0 = b.y + b.base[i - 1] - b.h[i - 1]; c.quadraticCurveTo(x - CELLA, y0, x - CELLA / 2, (y0 + y) / 2); }
      else if (da >= 0) { for (let j = i - 1; j >= da; j--) c.lineTo(b.x + (j + 0.5) * CELLA, b.y + b.base[j] + min(b.h[j] * 0.4, 3)); c.closePath(); da = -1; }
    }
    c.fill(); if (chiaro) { c.strokeStyle = "#7d98c680"; c.lineWidth = 0.8; c.stroke(); }
  }
}
function disegna() {
  c.clearRect(0, 0, W, H); const FORZA = chiaro ? 0.62 : 0.9;
  for (const f of fiocchi) { c.globalAlpha = f.a * FORZA * (0.35 + f.z * 0.65); const r = f.r * (f.cristallo ? 2.4 : 1.5); if (f.cristallo) { c.setTransform(Math.cos(f.giro), sin(f.giro), -sin(f.giro), Math.cos(f.giro), f.x, f.y); c.drawImage(stella, -r, -r, r * 2, r * 2); c.setTransform(1, 0, 0, 1, 0, 0); } else c.drawImage(batuffolo, f.x - r, f.y - r, r * 2, r * 2); }
  // Chi si scioglie si allarga e sparisce.
  for (const s of sciolti) { const r = s.r * (2.4 - s.a * 0.9); c.globalAlpha = max(s.a, 0) * FORZA * 0.7; c.drawImage(batuffolo, s.x - r, s.y - r * 0.6, r * 2, r * 1.2); }
  for (const g of grani) { const r = g.r * 1.5; c.globalAlpha = g.a; c.drawImage(batuffolo, g.x - r, g.y - r, r * 2, r * 2); }
  for (const p of piani) if (p.sporco && p.vicino) dipingi(p);
}

/* Il motore: al massimo sessanta volte al secondo; si ferma quando la scheda non si vede, col Natale spento o con le animazioni in pausa. */
let inCoda = 0, ultimo = 0, lenti = 0; const misure = K.neve = { fps: 60, fiocchi: 0, posata: 0 };
const vive = () => MOTO && acceso() && !document.hidden && !radice.classList.contains("quiete");
function gira(ms) {
  inCoda = 0; if (!vive()) { ultimo = 0; return; } sveglia(); if (ms - ultimo < (K.pagina?.fatica() ? 29 : 12.5)) return; // Sul telefono la neve va a trenta: il resto del tempo è di chi scorre.
  const vero = ultimo ? ms - ultimo : 16.7; ultimo = ms;
  if (vero < 200) { misure.fps = lerp(misure.fps, 1000 / vero, 0.05); lenti = vero > (K.pagina?.fatica() ? 48 : 24) ? lenti + 1 : max(lenti - 0.6, 0); if (lenti > 45 && fiocchi.length > 24) { fiocchi.length = floor(fiocchi.length * 0.6); lenti = 0; } }
  passo(min(vero, 40) / 1000); disegna(); if (conta % 5 === 0) lampeggia();
  misure.fiocchi = fiocchi.length; misure.posata = piani.filter((p) => p.tela).length;
}
function sveglia() { if (!inCoda && vive()) inCoda = requestAnimationFrame(gira); }
const soglia = document.createElement("i"); soglia.className = "soglia"; soglia.setAttribute("aria-hidden", "true");
function misura() {
  const larga = daRifare || innerWidth !== W; daRifare = false; W = innerWidth; H = K.pagina?.altezza() || innerHeight; tela.width = W; tela.height = H;
  if (!acceso()) return raccogli();
  document.body.append(tela, soglia); const quanti = MOTO ? round(stretta(W * H / 13000, 24, 110) * (debole || K.pagina?.fatica() ? 0.6 : 1)) : 0;
  while (fiocchi.length < quanti) fiocchi.push(nuovo({}, (random() * 1.3 - 0.5) * H)); fiocchi.length = quanti;
  tinta(); if (larga || !piani.length) { appendi(); raccogli(); } sveglia();
}
function tinta() { const era = chiaro; chiaro = radice.dataset.tema ? radice.dataset.tema === "chiaro" : matchMedia("(prefers-color-scheme: light)").matches; if (era !== chiaro || !tinta.fatta) { tinta.fatta = true; prepara(); for (const p of piani) if (p.tela) p.sporco = true; } }
let attesa = 0, daRifare = false; const dopo = (ms, rifai) => { clearTimeout(attesa); daRifare ||= !!rifai; attesa = setTimeout(misura, ms); };
addEventListener("resize", () => { if (innerWidth !== W || (K.pagina && K.pagina.altezza() !== H)) dopo(180); }); document.addEventListener("visibilitychange", sveglia);
addEventListener("scroll", () => { scorre = 0.4; }, { passive: true });
document.addEventListener("lingua", () => dopo(80, true));
document.addEventListener("stagione", () => { c.clearRect(0, 0, W, H); fiocchi = []; dopo(60, true); });
new MutationObserver(() => { tinta(); sveglia(); }).observe(radice, { attributes: true, attributeFilter: ["data-tema", "class"] });
Promise.all([document.fonts.ready, new Promise((f) => (document.readyState === "complete" ? f() : addEventListener("load", f, { once: true })))]).then(() => dopo(300, true));
})();
