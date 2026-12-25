/* Il Natale della pagina: la neve che cade, si posa e si sposta, le luci, il cappello del coniglio, le colline innevate.
   Si accende da "stagione" in config.js; chi guarda lo spegne dal fiocco in alto e la scelta resta. Lo stile è in css/natale.css.
   La neve: un canvas fisso; ogni bordo ha la sua fila di colonnine alte qualche pixel, a passo fisso di 1/60 di secondo. */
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
    for (let a = 0; a < 7; a++) { const px = (abs(sin((i * 7 + a) * 12.9898) * 43758.5453) % 1) * w; if (i && w > 900 && px < w * 0.56) continue; const l = h * (0.075 + i * 0.03) * (0.7 + (a % 3) * 0.24); abete(c, x + px, cresta(i, px) + 4, l, K.scritta(K.mescola(K.luce(s, 0.06), [22, 52, 48], 0.55 - i * 0.05))); }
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
function lampeggia() {
  const l = MOTO && K.ascolto?.livelli?.(); luci.classList.toggle("suona", !!l); if (!l) return;
  bulbi.forEach((g, i) => { const v = stretta((l[[1, 5, 12, 20, 30][i]] - 0.25) * 1.7, 0.12); for (const b of g) b.style.setProperty("--accesa", v.toFixed(2)); });
}

/* ---------- La neve ---------- */
const tela = document.createElement("canvas"), c = tela.getContext("2d"); tela.className = "neve"; tela.setAttribute("aria-hidden", "true"); document.body.append(tela);
const CELLA = 3, RAGGIO = 27, debole = (navigator.hardwareConcurrency || 8) <= 4 || (navigator.deviceMemory || 8) <= 3;
let W = 1, H = 1, dpr = 1, quanti = 220, fiocchi = [], grani = [], bordi = [], vento = 0, chiaro = false, eraY = scrollY, scritte = [];
// Dove si posa la neve: selettore, altezza massima del mucchio, raggio degli angoli, quanta ce n'è già all'arrivo.
const DOVE = [
  [".testata", 9, 30, 0.7], [".mini", 11, 34, 0.8], [".cassa .copertina", 10, 6, 0.55], [".legno", 9, 8, 0.6], [".app", 17, 24, 0.75], [".filmato", 15, 30, 0.7], [".schermo", 17, 28, 0.8], [".ventaglio article", 14, 36, 0.7],
  [".prova", 20, 48, 0.8], [".risposte details", 9, 14, 0.55], [".disco-scaffale img", 9, 12, 0.6], [".sagoma-album .posto, .sagoma-lista .posto", 15, 24, 0.75], [".finestra", 14, 18, 0.7], [".visualizer", 16, 0, 0.8],
  [".apertura .tasto, .scarica .tasto", 7, 28, 0.6], [".solco", 5, 24, 0.4], [".testi-lato .cantante", 8, 28, 0.6],
];
const occhio = new IntersectionObserver((v) => { for (const x of v) for (const b of x.target.bordi || []) b.vicino = x.isIntersecting; }, { rootMargin: "60px" });
/** Un bordo: colonnine di neve larghe CELLA; `base` è di quanto il profilo sta sotto alla riga (angoli tondi, lettere). */
function bordo(el, tetto, larga, base, piena, altro = {}) {
  const n = base.length, h = new Float32Array(n), cima = new Float32Array(n), seme = random() * 99;
  for (let i = 0; i < n; i++) {
    let lato = 0; const giro = altro.lettere ? 5 : 14; for (; lato < giro; lato++) if (base[i - lato - 1] === undefined || base[i + lato + 1] === undefined || !(abs(base[i - lato - 1] - base[i - lato]) < 3.4) || !(abs(base[i + lato + 1] - base[i + lato]) < 3.4)) break;
    cima[i] = isNaN(base[i]) ? 0 : tetto * sqrt(lato / giro);
    h[i] = cima[i] * piena * (0.55 + 0.3 * sin(i * 0.09 + seme) + 0.2 * sin(i * 0.23 + seme * 2) + 0.1 * random());
  }
  const b = { el, n, larga, base, h, cima, tetto, mosso: 2, vicino: true, sl: 0, x: 0, y: 0, dx: 1, dy: 0, o: 0, ...altro };
  (el.bordi ||= []).push(b); bordi.push(b); return b;
}
/** Due punti invisibili agli angoli: dicono dov'è il bordo di sopra anche quando l'oggetto è inclinato. */
const spigoli = (el) => { const gia = $$(":scope > .spigolo", el); if (gia.length) return gia; return [0, 1].map((i) => { const e = document.createElement("i"); e.className = "spigolo"; e.style.cssText = `position:absolute;top:0;width:0;height:0;${i ? "right:0" : "left:0"}`; el.append(e); return e; }); };
const angolo = (n, w, r) => Float32Array.from({ length: n }, (_, i) => { const x = min((i + 0.5) * CELLA, w - (i + 0.5) * CELLA); return x < r ? r - sqrt(max(r * r - (r - x) ** 2, 0)) : 0; });
const lastra = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
/** Il profilo superiore di una parola disegnata: per ogni colonna, dove comincia l'inchiostro. */
function profilo(w, h, disegna) {
  const lw = lastra.canvas.width = max(round(w / CELLA), 1), lh = lastra.canvas.height = max(round(h), 1); lastra.setTransform(1 / CELLA, 0, 0, 1, 0, 0); disegna(lastra);
  const d = lastra.getImageData(0, 0, lw, lh).data, base = new Float32Array(lw).fill(NaN);
  for (let i = 0; i < lw; i++) for (let y = 0; y < lh; y++) if (d[(y * lw + i) * 4 + 3] > 110) { base[i] = y; break; }
  return base;
}
/** Le lettere dei titoli grandi: una parola, un bordo. */
function lettere(el) {
  const s = getComputedStyle(el), corpo = parseFloat(s.fontSize), r0 = el.getBoundingClientRect(), giro = document.createTreeWalker(el, NodeFilter.SHOW_TEXT), r = document.createRange();
  const kx = r0.width / (el.offsetWidth || 1) || 1;
  for (let n; (n = giro.nextNode());) for (const m of n.data.matchAll(/\S+/g)) {
    r.setStart(n, m.index); r.setEnd(n, m.index + m[0].length); const q = r.getBoundingClientRect(); if (!q.width || q.height > corpo * 1.9) continue;
    const base = profilo(q.width / kx, q.height, (l) => {
      l.font = `${s.fontWeight} ${corpo}px ${s.fontFamily}`; l.fontStretch = "semi-expanded"; l.letterSpacing = s.letterSpacing === "normal" ? "0px" : s.letterSpacing;
      const f = l.measureText(m[0]); l.fillStyle = "#000"; l.scale(q.width / kx / f.width, 1); l.fillText(m[0], 0, f.fontBoundingBoxAscent);
    });
    // Sulle lettere la neve sta in cima: dentro alle pance e sui trattini bassi no.
    const alto = min(...base.filter((v) => !isNaN(v))); for (let i = 0; i < base.length; i++) if (base[i] > alto + corpo * 0.42) base[i] = NaN;
    bordo(el, max(corpo * 0.135, 4), q.width / kx, base, 0.75, { px: (q.left - r0.left) / kx, py: (q.top - r0.top) / kx, lettere: true });
  }
}
function raccogli() {
  for (const b of bordi) { delete b.el.bordi; occhio.unobserve(b.el); }
  bordi = [];
  if (!acceso()) return;
  for (const [dove, alto, raggio, piena] of DOVE) for (const el of $$(dove)) {
    const w = el.offsetWidth || el.clientWidth; if (w < 30 || (W < 900 && el.matches(".finestra"))) continue;
    const r = min(parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0, raggio || 0, el.offsetHeight / 2 || 99);
    bordo(el, alto, w, angolo(floor(w / CELLA), w, r), piena, { ferma: el.matches(".testata, .mini"), spigoli: el.matches(".copertina, .finestra, .filmato") ? spigoli(el) : null });
  }
  for (const el of $$("h1, main h2:not(.nascosto), .piede h2, .moto .aspetti h3")) lettere(el);
  const firma = $(".scrittona"), fw = firma.getBoundingClientRect(), k = fw.width / 395, tratti = $$("#scritta path").concat($("#scritta").matches("path") ? [$("#scritta")] : []);
  if (tratti.length) bordo(firma, 22, fw.width, profilo(fw.width, fw.height, (l) => { l.scale(k, k); l.translate(-4, 52.5); l.fillStyle = "#000"; for (const p of tratti) { l.save(); const m = p.transform?.baseVal.consolidate()?.matrix; if (m) l.transform(m.a, m.b, m.c, m.d, m.e, m.f); l.fill(new Path2D(p.getAttribute("d"))); l.restore(); } }), 0.75, { lettere: true });
  // Il fondo della finestra: come sul davanzale.
  const n = floor(W / CELLA) + 2; const terra = bordo(document.createElement("i"), min(26, H * 0.03), W, new Float32Array(n), 0.55, { suolo: true });
  for (let i = 0; i < n; i++) terra.cima[i] = terra.tetto;
  for (const el of new Set(bordi.map((b) => b.el))) if (el.isConnected) occhio.observe(el);
  leggi();
}
/** Dove sta ogni bordo adesso, e quanto si vede il suo elemento. */
function leggi() {
  for (const b of bordi) {
    if (b.suolo) { b.x = 0; b.y = H; b.o = 1; b.dx = 1; continue; }
    if (!b.vicino) { b.o = 0; continue; }
    const r = b.el.getBoundingClientRect(), k = r.width / (b.lettere && b.px !== undefined ? b.el.offsetWidth : b.larga), ow = b.el.offsetWidth || b.larga, oh = b.el.offsetHeight || r.height;
    // Se è girato, sdraiato o trasparente, non regge la neve.
    let o = r.width > 20 && abs((r.height / r.width) / (oh / ow) - 1) < (b.spigoli ? 0.4 : 0.16) ? 1 : 0;
    for (let e = b.el, i = 0; o && e && i < 6; e = e.parentElement, i++) { if (e.style.opacity) o *= +e.style.opacity; if (e.style.visibility === "hidden" || e.inert) o = 0; }
    if (b.el.matches(".mini.via")) o = 0;
    let x = r.left + (b.px || 0) * k, y = r.top + (b.py || 0) * k, dx = k; b.sl = 0;
    if (b.spigoli && o) { const p = b.spigoli[0].getBoundingClientRect(), q = b.spigoli[1].getBoundingClientRect(), l = q.left - p.left; if (l < b.larga * 0.5 || abs(q.top - p.top) > l * 0.3) o = 0; else { x = p.left; y = p.top; dx = l / b.larga; b.sl = (q.top - p.top) / b.n; } }
    // Uno strattone (un disco che si sfoglia, un pannello che si apre) la fa cadere.
    if (!b.ferma && b.o > 0.5 && (o < 0.5 || abs(y - b.y - spinta) > 9 || abs(x - b.x) > 14) && y > 0 && y < H) scrolla(b);
    b.x = x; b.y = y; b.dx = dx; b.o = o > 0.6 ? 1 : max(o - 0.2, 0);
  }
}
let spinta = 0;
function scrolla(b) { for (let i = 0; i < b.n; i += 2) if (b.h[i] > 1) { if (random() < 0.35) grano(b.x + i * CELLA * b.dx, b.y + b.sl * i + (b.base[i] || 0) - b.h[i], (random() - 0.5) * 50, random() * 40, 0.8 + b.h[i] * 0.16); b.h[i] *= 0.35; if (b.h[i + 1]) b.h[i + 1] *= 0.35; } b.mosso = 2; }
const grano = (x, y, vx, vy, r) => { if (grani.length < 700) grani.push({ x, y, vx, vy, r, su: y }); };
/** Aggiunge neve attorno a una colonnina. */
function posa(b, i, quanta) {
  for (let j = -3; j <= 3; j++) { const q = i + j; if (q < 0 || q >= b.n || isNaN(b.base[q])) continue; b.h[q] = min(b.h[q] + quanta * [1, 0.8, 0.45, 0.18][abs(j)], b.cima[q] * (b.scavata ? 1.9 : 1)); }
  b.mosso = 2;
}
/** La neve troppo ripida scivola, e da un bordo cade. */
function assesta(b) {
  const PENDIO = 2.3; let mossa = false;
  for (let giro = 0; giro < 2; giro++) for (let k = 0; k < b.n; k++) {
    const i = giro ? b.n - 1 - k : k, hi = b.h[i]; if (hi <= 0) continue;
    for (const j of giro ? [i - 1, i + 1] : [i + 1, i - 1]) {
      const vuoto = j < 0 || j >= b.n || isNaN(b.base[j]), salto = vuoto ? hi - b.tetto * 0.5 : (hi - b.base[i]) - (b.h[j] - b.base[j]) - PENDIO;
      if (salto <= 0.05) continue;
      const via = min(salto * 0.3, b.h[i]); b.h[i] -= via; mossa = true;
      if (!vuoto) b.h[j] += via; else if (!b.suolo && random() < via * 0.5) grano(b.x + (j + 0.5) * CELLA * b.dx, b.y + b.sl * i + (b.base[i] || 0) - hi * 0.5, (j - i) * (8 + random() * 22), 10, 0.9 + random() * 1.3);
    }
    // Un mucchio spinto troppo in alto si spiana piano piano.
    if (b.h[i] > b.cima[i] * 2.3 + 2) { b.h[i] -= 0.4; mossa = true; }
  }
  b.mosso = mossa ? 2 : b.mosso - 1;
}

/* Il dito o il mouse: un disco che scava, spinge di lato e alza fiocchi. */
const mano = { x: -999, y: -999, da: null, vx: 0, vy: 0, forza: 0 };
function tocca(x, y) { mano.passi = (mano.passi || []).concat([[x, y]]).slice(-24); }
if (MOTO) {
  addEventListener("pointermove", (e) => { if (e.pointerType !== "touch") tocca(e.clientX, e.clientY); }, { passive: true });
  addEventListener("touchmove", (e) => tocca(e.touches[0].clientX, e.touches[0].clientY), { passive: true });
  addEventListener("touchstart", (e) => { mano.da = null; mano.passi = []; tocca(e.touches[0].clientX, e.touches[0].clientY); }, { passive: true });
  document.addEventListener("pointerleave", () => { mano.da = null; });
}
function scava(x, y, vx, vy) {
  const verso = vx < 0 ? -1 : 1;
  for (const b of bordi) {
    if (!b.o || y < b.y - RAGGIO - b.tetto * 3 || y > b.y + (b.lettere ? 160 : 60) + RAGGIO) continue;
    const c0 = (x - b.x) / (CELLA * b.dx), rc = RAGGIO / (CELLA * b.dx); if (c0 < -rc || c0 > b.n + rc) continue;
    let presa = 0;
    for (let i = max(floor(c0 - rc), 0); i <= min(c0 + rc, b.n - 1); i++) {
      if (!(b.h[i] > 0)) continue;
      const d = (i - c0) / rc, mezzo = RAGGIO * sqrt(max(1 - d * d, 0)), linea = b.y + b.sl * (i) + b.base[i], sotto = y + mezzo, sopra = y - mezzo;
      if (sotto < linea - b.h[i] || sopra > linea) continue;
      const resta = max(linea - sotto, 0.5), via = b.h[i] - resta; if (via <= 0) continue;
      b.h[i] = resta; presa += via;
    }
    if (presa < 0.4) continue;
    b.scavata = true; b.mosso = 3;
    // Metà si ammucchia davanti alla mano, il resto vola.
    const v = hypot(vx, vy), vola = stretta(0.25 + v / 2600, 0.25, 0.7), dove = c0 + verso * (rc + 1); let resto = presa * (1 - vola);
    for (let j = 0; j < 9; j++) { const q = round(dove + verso * j); if (q < 0 || q >= b.n || isNaN(b.base[q])) break; const p = min(resto * 0.2, 5); b.h[q] += p; resto -= p; }
    for (let j = min(ceil((presa * vola + resto) / 3), 14); j > 0; j--) grano(x + verso * random() * RAGGIO, y + (random() - 0.6) * 14, vx * (0.2 + random() * 0.4) + (random() - 0.5) * 90, min(vy * 0.35, 60) - 60 - random() * 150, 0.9 + random() * 2);
  }
}
function muoviMano() {
  const passi = mano.passi || []; mano.passi = []; mano.forza *= 0.9;
  for (const [x, y] of passi) {
    if (mano.da) {
      const [ax, ay] = mano.da, d = hypot(x - ax, y - ay), n = min(ceil(d / 9), 40), vx = (x - ax) * 60 / passi.length, vy = (y - ay) * 60 / passi.length;
      for (let i = 1; i <= n; i++) scava(lerp(ax, x, i / n), lerp(ay, y, i / n), vx, vy);
      mano.vx = lerp(mano.vx, vx, 0.5); mano.vy = lerp(mano.vy, vy, 0.5); mano.forza = min(d / 14 + mano.forza, 1);
    }
    mano.da = [x, y]; mano.x = x; mano.y = y;
  }
}

/* Fiocchi, in tre profondità: i lontani piccoli e lenti, i vicini grandi. Si posano solo quelli di mezzo e davanti. */
const nuovo = (f = {}, y = -20) => { const z = random() ** 1.5; return Object.assign(f, { x: random() * (W + 200) - 100, y, z, r: 1.1 + z * 3.3, fase: random() * 99, ox: 0, oy: 0, a: 1, cristallo: z > 0.82 && random() < 0.55, giro: random() * 6 }); };
function impara() {
  // I testi in vista: dove passano, i fiocchi si fanno quasi trasparenti.
  scritte = $$("main p, main h1, main h2, main h3, main li, main dt, main dd, summary, figcaption, .app, .tracce li").filter((e) => { const r = e.getBoundingClientRect(); if (!r.width || r.bottom < 0 || r.top > H) return false; for (let x = e, i = 0; x && i < 5; x = x.parentElement, i++) if (x.style.opacity && +x.style.opacity < 0.3) return false; return true; }).slice(0, 90).map((e) => { const r = e.getBoundingClientRect(); return [r.left - 6, r.top - 4, r.right + 6, r.bottom + 4]; });
}
let tempo = 0, conta = 0;
function passo() {
  const dt = 1 / 60; tempo += dt; vento = 16 * sin(tempo * 0.13) + 11 * sin(tempo * 0.31 + 2);
  muoviMano();
  for (const f of fiocchi) {
    const prima = f.y, vy = 26 + f.z * 74;
    const mx = f.x - mano.x, my = f.y - mano.y, d = hypot(mx, my);
    if (mano.forza > 0.03 && d < 120) { const k = (1 - d / 120) ** 2 * mano.forza; f.ox += (mano.vx * 0.1 + mx * 1.6) * k; f.oy += (mano.vy * 0.1 + my * 1.6) * k; }
    f.ox *= 0.965; f.oy *= 0.965; f.ox = stretta(f.ox, -460, 460); f.oy = stretta(f.oy, -460, 460);
    f.x += (vento * (0.4 + f.z) + 13 * sin(tempo * (0.7 + f.z * 0.6) + f.fase) + f.ox) * dt; f.y += (vy + f.oy) * dt; f.giro += dt * (0.4 + f.z);
    let sopra = false; for (const s of scritte) if (f.x > s[0] && f.x < s[2] && f.y > s[1] && f.y < s[3]) { sopra = true; break; }
    f.a = lerp(f.a, sopra ? 0.1 : 1, 0.12);
    if (f.y > H + 20 || f.x < -130 || f.x > W + 130) nuovo(f); else if (f.y < -60) f.y = -20;
    else if (f.z > 0.3 && f.y > prima) for (const b of bordi) {
      if (!b.o || f.x < b.x || f.x > b.x + b.n * CELLA * b.dx || f.y < b.y - 40) continue;
      const i = floor((f.x - b.x) / (CELLA * b.dx)), linea = b.y + b.sl * (i) + b.base[i] - b.h[i]; if (!(prima <= linea + 1 && f.y >= linea)) continue;
      if (b.cima[i] < 1.5) continue;
      posa(b, i, f.r * 0.42); nuovo(f); break;
    }
  }
  for (let i = grani.length - 1; i >= 0; i--) {
    const g = grani[i], prima = g.y; g.vy += 620 * dt; g.vx *= 0.985; g.x += g.vx * dt; g.y += g.vy * dt; let via = g.y > H + 10;
    if (!via && g.vy > 0) for (const b of bordi) { if (!b.o || g.x < b.x || g.x > b.x + b.n * CELLA * b.dx) continue; const k = floor((g.x - b.x) / (CELLA * b.dx)), linea = b.y + b.sl * (k) + b.base[k] - b.h[k]; if (prima <= linea + 1 && g.y >= linea && linea > g.su + 2) { posa(b, k, g.r * 0.5); via = true; break; } }
    if (via) { grani[i] = grani.at(-1); grani.pop(); }
  }
  for (const b of bordi) if (b.mosso > 0 && b.o) assesta(b);
  if (++conta % 14 === 0) impara();
}

/* Disegno */
const batuffolo = document.createElement("canvas"), stella = document.createElement("canvas");
function prepara() {
  const tinta = chiaro ? "121,146,190" : "255,255,255"; batuffolo.width = batuffolo.height = 32; let p = batuffolo.getContext("2d"), g = p.createRadialGradient(16, 16, 0, 16, 16, 16);
  g.addColorStop(0, `rgba(${tinta},1)`); g.addColorStop(0.45, `rgba(${tinta},.9)`); g.addColorStop(1, `rgba(${tinta},0)`); p.fillStyle = g; p.fillRect(0, 0, 32, 32);
  stella.width = stella.height = 48; p = stella.getContext("2d"); p.translate(24, 24); p.strokeStyle = `rgb(${tinta})`; p.lineWidth = 2.6; p.lineCap = "round";
  for (let i = 0; i < 6; i++) { p.rotate(PI / 3); p.beginPath(); p.moveTo(0, 0); p.lineTo(0, -20); p.moveTo(-5, -17); p.lineTo(0, -12); p.lineTo(5, -17); p.stroke(); }
}
function disegna(sciolta = 1) {
  c.setTransform(dpr, 0, 0, dpr, 0, 0); c.clearRect(0, 0, W, H);
  const FORZA = chiaro ? 0.62 : 0.9;
  if (MOTO) for (const f of fiocchi) { c.globalAlpha = f.a * FORZA * (0.35 + f.z * 0.65) * sciolta; const r = f.r * (f.cristallo ? 2.4 : 1.5); if (f.cristallo) { c.save(); c.translate(f.x, f.y); c.rotate(f.giro); c.drawImage(stella, -r, -r, r * 2, r * 2); c.restore(); } else c.drawImage(batuffolo, f.x - r, f.y - r, r * 2, r * 2); }
  c.globalAlpha = 1;
  for (const b of bordi) {
    if (!b.o || b.y < -60 || (b.y > H + 40 && !b.suolo)) continue;
    const passoX = CELLA * b.dx, alto = b.lettere ? b.tetto : b.tetto * 1.3, fondo = b.lettere ? min(...b.base.filter((v) => !isNaN(v))) : 0;
    const g = c.createLinearGradient(0, b.y + fondo - alto, 0, b.y + fondo + (b.lettere ? b.tetto * 2.4 : 5)); g.addColorStop(0, "#ffffff"); g.addColorStop(0.55, chiaro ? "#eaf1fc" : "#f1f6ff"); g.addColorStop(1, chiaro ? "#a9bfe2" : "#b9cbea");
    c.fillStyle = g; c.globalAlpha = b.o * sciolta; c.beginPath(); let aperto = -1;
    const chiudi = (fine) => { if (aperto < 0) return; for (let i = fine; i >= aperto; i--) c.lineTo(b.x + (i + 0.5) * passoX, b.y + b.sl * (i) + b.base[i] + min(b.h[i] * 0.45, b.lettere ? 3 : 4)); c.closePath(); aperto = -1; };
    for (let i = 0; i < b.n; i++) {
      const pieno = b.h[i] * sciolta > 0.45 && !isNaN(b.base[i]);
      if (!pieno) { chiudi(i - 1); continue; }
      const x = b.x + (i + 0.5) * passoX, y = b.y + b.sl * (i) + b.base[i] - b.h[i] * sciolta;
      if (aperto < 0) { aperto = i; c.moveTo(x - passoX * 0.4, b.y + b.sl * (i) + b.base[i] + 1); c.lineTo(x, y); }
      else { const y0 = b.y + b.sl * (i - 1) + b.base[i - 1] - b.h[i - 1] * sciolta; c.quadraticCurveTo(x - passoX, y0, x - passoX / 2, (y0 + y) / 2); }
    }
    chiudi(b.n - 1); c.fill();
    if (chiaro) { c.strokeStyle = "#7d98c6"; c.globalAlpha *= 0.5; c.lineWidth = 0.8; c.stroke(); }
  }
  c.globalAlpha = sciolta; c.fillStyle = chiaro ? "#dbe6f7" : "#fff"; if (grani.length) { c.beginPath(); for (const p of grani) { c.moveTo(p.x + p.r, p.y); c.arc(p.x, p.y, p.r, 0, 7); } c.fill(); if (chiaro) { c.strokeStyle = "#7d98c688"; c.lineWidth = 0.7; c.stroke(); } }
  // Ogni tanto un cristallo luccica.
  c.fillStyle = "#fff"; for (let i = 0; i < 7; i++) { const b = bordi[floor(tempo * 0.35 + i * 0.7 + i * 37) % (bordi.length || 1)], q = (tempo * 0.35 + i * 0.7) % 1; if (!b?.o || chiaro || !MOTO) continue; const k = (i * 61 + floor(tempo * 0.35 + i * 0.7) * 29) % b.n; if (!(b.h[k] > 3)) continue; const x = b.x + k * CELLA * b.dx, y = b.y + b.sl * (k) + b.base[k] - b.h[k] * 0.6, r = sin(q * PI) * 5; c.globalAlpha = sin(q * PI) * sciolta; c.beginPath(); c.moveTo(x, y - r); c.quadraticCurveTo(x, y, x + r, y); c.quadraticCurveTo(x, y, x, y + r); c.quadraticCurveTo(x, y, x - r, y); c.quadraticCurveTo(x, y, x, y - r); c.fill(); }
  c.globalAlpha = 1;
}

/* Il motore della neve: si ferma quando la scheda non si vede o le animazioni sono spente. */
let inCoda = 0, ultimo = 0, avanzo = 0, lenti = 0, spegne = 0; const misure = K.neve = { fps: 60, fiocchi: 0, bordi: 0 };
const animata = () => MOTO && !radice.classList.contains("quiete");
function gira(ms) {
  inCoda = 0; if (!acceso() && !spegne) return c.clearRect(0, 0, tela.width, tela.height); if (document.hidden) { ultimo = 0; return; }
  const vero = ultimo ? ms - ultimo : 16.7, dt = min(vero, 50); ultimo = ms;
  if (vero < 200) { misure.fps = lerp(misure.fps, 1000 / max(vero, 1), 0.05); lenti = vero > 23 ? lenti + 1 : max(lenti - 0.6, 0); if (lenti > 90 && fiocchi.length > 60) { fiocchi.length = floor(fiocchi.length * 0.7); lenti = 0; if (dpr > 1) { dpr = 1; tela.width = round(W * dpr); tela.height = round(H * dpr); } } }
  spinta = eraY - scrollY; eraY = scrollY; leggi();
  if (spinta) { for (const f of fiocchi) { if (abs(spinta) < H * 0.8) f.y += spinta * (0.35 + f.z * 0.65); if (f.y < -40) f.y += H + 50; else if (f.y > H + 30) f.y -= H + 50; } if (abs(spinta) > H) grani.length = 0; for (const g of grani) { g.y += spinta; g.su += spinta; } for (const s of scritte) { s[1] += spinta; s[3] += spinta; } }
  if (animata()) { avanzo += dt / 1000; for (let i = 0; avanzo >= 1 / 60 && i < 3; i++) { avanzo -= 1 / 60; passo(); } avanzo = min(avanzo, 1 / 60); }
  if (spegne) { const q = 1 - (ms - spegne) / 700; if (q <= 0) { spegne = 0; bordi = []; grani = []; c.clearRect(0, 0, tela.width, tela.height); return; } disegna(q); } else disegna();
  if (conta % 3 === 0) lampeggia();
  misure.fiocchi = fiocchi.length; misure.bordi = bordi.filter((b) => b.o).length;
  if (acceso() || spegne) sveglia();
}
function sveglia() { if (!inCoda && MOTO) inCoda = requestAnimationFrame(gira); }
/** Con meno movimento la neve è posata e ferma: si ridisegna solo quando la pagina si sposta. */
function ferma() { if (MOTO || !acceso()) return; requestAnimationFrame(() => { spinta = 0; for (const b of bordi) b.ferma = true; leggi(); disegna(); }); }
function misura() {
  W = innerWidth; H = innerHeight; dpr = min(devicePixelRatio || 1, debole ? 1 : 1.5); tela.width = round(W * dpr); tela.height = round(H * dpr);
  quanti = round(stretta(W * H / 5000, 70, 300) * (debole ? 0.5 : 1)); while (fiocchi.length < quanti) fiocchi.push(nuovo({}, random() * H)); fiocchi.length = quanti;
  appendi(); vesti();
}
function vesti() { chiaro = radice.dataset.tema ? radice.dataset.tema === "chiaro" : matchMedia("(prefers-color-scheme: light)").matches; prepara(); raccogli(); ferma(); sveglia(); }
let attesa = 0; const dopo = (ms = 60) => { clearTimeout(attesa); attesa = setTimeout(misura, ms); };
addEventListener("resize", () => dopo(180)); addEventListener("scroll", ferma, { passive: true }); document.addEventListener("visibilitychange", sveglia);
document.addEventListener("lingua", () => dopo());
document.addEventListener("stagione", () => { if (acceso()) { spegne = 0; dopo(); } else { spegne = performance.now(); if (!MOTO) c.clearRect(0, 0, tela.width, tela.height); sveglia(); } });
new MutationObserver(() => { const era = chiaro; chiaro = radice.dataset.tema ? radice.dataset.tema === "chiaro" : matchMedia("(prefers-color-scheme: light)").matches; if (era !== chiaro) { prepara(); ferma(); } }).observe(radice, { attributes: true, attributeFilter: ["data-tema"] });
Promise.all([document.fonts.ready, new Promise((f) => (document.readyState === "complete" ? f() : addEventListener("load", f, { once: true })))]).then(() => dopo(MOTO ? 300 : 60));
})();
