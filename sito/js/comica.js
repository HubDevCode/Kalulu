/* La scena comica della ricerca, e l'app minimale.
   La ricerca va da sola come un filmato, e ricomincia: ogni istante si calcola dal secondo del copione, quindi si ferma, riprende e si
   rivede da qualunque punto. Scorrendo si fa solo entrare il primo telefono. I telefoni sono CSS in 3D, l'attore un canvas
   sopra di loro: `punto` ripete il conto del CSS per sapere dove cadono sullo schermo un tasto o un bordo.
   Senza movimento si vede il coniglio accanto alla canzone trovata, fermo. */
(() => {
const { K } = window, { pagina, T } = K, { brani, tavole } = pagina, { spazio, leggi, vesti } = pagina.novita;
const { sin, cos, abs, min, max, round, floor, exp, sqrt, PI } = Math, TAU = PI * 2;
const $ = (s, da = document) => da.querySelector(s), $$ = (s, da = document) => [...da.querySelectorAll(s)];
const radice = document.documentElement, MOTO = radice.classList.contains("moto");
const stretta = (x, a = 0, b = 1) => min(max(x, a), b), tra = (x, a, b) => stretta((x - a) / (b - a)), dolce = (t) => t * t * (3 - 2 * t), lerp = (a, b, k) => a + (b - a) * k;
const parte = (x, a, b) => dolce(tra(x, a, b)), cade = (t) => t * t, frena = (t) => 1 - (1 - t) ** 3, oltre = (t) => 1 + 2.7 * (t - 1) ** 3 + 1.7 * (t - 1) ** 2, dritto = (t) => t;
/** Un valore che passa per dei punti nel tempo: [secondo, valore, come ci arriva]. */
const via = (t, ...punti) => {
  if (t <= punti[0][0]) return punti[0][1];
  for (let i = 1; i < punti.length; i++) if (t < punti[i][0]) { const [a, da] = punti[i - 1], [b, a2, come = dolce] = punti[i]; return lerp(da, a2, come((t - a) / (b - a))); }
  return punti.at(-1)[1];
};
/** Una molla colpita al secondo zero, che si spegne. */
const molla = (t, giri, smorza) => (t < 0 ? 0 : exp(-smorza * t) * sin(TAU * giri * t));
const colore = (t0, n) => K.scritta(tavole[t0.ora || t0.brano][chiaro() ? 1 : 0][K.RUOLI.indexOf(n)]);
const chiaro = () => (radice.dataset.tema || (matchMedia("(prefers-color-scheme: light)").matches ? "chiaro" : "scuro")) === "chiaro";
const quieta = () => radice.classList.contains("quiete");

/* ---------- L'attore ---------- */
// La testa è quella di forme.js, nelle sue misure; sotto ci sono un corpo, le zampe e i piedi. Il terreno sta a 800, la punta delle orecchie a 89.
const { ORECCHIO, ARCO, NASO, OCCHIO, BOCCA, LINGUA, RIGA, STRIZZA } = K.PEZZI, TERRA = 800, ALTO = 711;
const PELO = "#fff3e8", OMBRA = "#f1d8c8", TRATTO = "#2b1c2e", ROSA = "#ffb3b8";
// Il codice vero di «Take On Me»: 23 barre, ognuna alta uno di otto livelli.
const BARRE = [0, 2, 5, 5, 6, 0, 3, 7, 0, 7, 6, 7, 1, 7, 5, 4, 4, 6, 7, 7, 6, 7, 0];
const ruota = (x, y, cx, cy, a) => { const s = sin(a), c = cos(a), dx = x - cx, dy = y - cy; return [cx + dx * c - dy * s, cy + dx * s + dy * c]; };
function percorso(forma, dove) {
  const p = new Path2D(); let i = 0;
  while (i < forma.length) { const o = forma[i++], v = []; while (typeof forma[i] === "number") v.push(...dove(forma[i++], forma[i++])); o === "M" ? p.moveTo(...v) : o === "L" ? p.lineTo(...v) : o === "Q" ? p.quadraticCurveTo(...v) : o === "C" ? p.bezierCurveTo(...v) : p.closePath(); }
  return p;
}
/** Il cartello col codice, centrato in x y. */
function cartello(c, x, y, l) {
  const h = l * 0.3; c.save(); c.translate(x, y); c.fillStyle = "#0b0b0d"; c.strokeStyle = TRATTO; c.lineWidth = 8;
  c.beginPath(); c.roundRect(-l / 2, -h / 2, l, h, h * 0.2); c.fill(); c.stroke(); c.strokeStyle = "#fff"; c.lineWidth = 2.5; c.beginPath(); c.roundRect(-l / 2 + 5, -h / 2 + 5, l - 10, h - 10, h * 0.16); c.globalAlpha = 0.3; c.stroke(); c.globalAlpha = 1;
  const r = h * 0.29, cx = -l / 2 + h * 0.52; c.fillStyle = "#fff"; c.beginPath(); c.arc(cx, 0, r, 0, TAU); c.fill();
  c.strokeStyle = "#0b0b0d"; c.lineCap = "round"; [[0.62, -0.3, 0.17], [0.5, 0.02, 0.14], [0.38, 0.32, 0.11]].forEach(([w, a, s]) => { c.lineWidth = r * s; c.beginPath(); c.moveTo(cx - r * w, r * a); c.quadraticCurveTo(cx, r * (a - 0.24), cx + r * w, r * (a + 0.08)); c.stroke(); });
  const da = cx + r + h * 0.16, passo = (l / 2 - h * 0.2 - da) / 23; c.fillStyle = "#fff"; BARRE.forEach((n, i) => { const a = h * 0.66 * (11 + 7 * n) / 60; c.beginPath(); c.roundRect(da + i * passo, -a / 2, passo * 0.54, a, passo * 0.27); c.fill(); });
  c.restore();
}
/** Disegna il coniglio coi piedi in x y; `k` è quanto è grande una sua unità. Tutto il resto è la posa. */
function attore(c, o) {
  const { x, y, k, sx = 1, sy = 1, giro = 0, capo = 0, volto = 0, su = 0, siede = 0, orecchie = [0, 0], tira = 0, occhi = "aperti", sguardo = [0, 0], palpebra = 1, bocca = "sorriso", apre = 0, mani = [null, null], piedi = [0, 0], cuffie = "#a48bff", codice = 0, t = 0, vela = 1, testa = 0 } = o;
  c.save(); c.globalAlpha *= vela; c.translate(x, y); c.scale(k * sx, k * sy);
  if (giro) { c.translate(0, -330); c.rotate(giro); c.translate(0, 330); }
  c.translate(-330, -TERRA); c.lineCap = c.lineJoin = "round"; c.strokeStyle = TRATTO; c.lineWidth = 15;
  const ovale = (cx, cy, w, h, dentro, a = 0, orlo = true) => { c.beginPath(); c.ellipse(cx, cy, max(w, 0.1), max(h, 0.1), a, 0, TAU); if (dentro) { c.fillStyle = dentro; c.fill(); } if (orlo) c.stroke(); };
  // I piedi: seduto si vedono le piante.
  for (const s of [-1, 1]) {
    const i = s < 0 ? 0 : 1, px = 330 + s * lerp(54, 104, siede), py = lerp(778, 762, siede) - piedi[i];
    ovale(px, py, lerp(56, 42, siede), lerp(24, 50, siede), PELO, s * 0.18 * siede);
    if (siede > 0.4) { ovale(px, py + 12, 17, 19, ROSA, 0, false); for (const d of [-20, 0, 20]) ovale(px + d, py - 19 - (d ? 0 : 6), 7, 8, ROSA, 0, false); }
  }
  const pancia = lerp(642, 672, siede), larga = lerp(106, 118, siede), alta = lerp(148, 118, siede), giu = lerp(0, 52, siede) + testa;
  ovale(330, pancia, larga, alta, PELO); ovale(330 + volto * 10, pancia + 22, larga * 0.6, alta * 0.62, OMBRA, 0, false);
  const braccio = (s) => {
    const i = s < 0 ? 0 : 1, m = mani[i] || [330 + s * 134, pancia + 62], sp = [330 + s * 86, 566 + giu * 0.8], lungo = Math.hypot(m[0] - sp[0], m[1] - sp[1]), piega = max(0, 1 - lungo / 330) * 74, g = [(sp[0] + m[0]) / 2 + s * piega, (sp[1] + m[1]) / 2 + piega * 0.7];
    const tira2 = stretta(260 / max(lungo, 1), 0.62, 1);
    for (const [col, w] of [[TRATTO, 66 * tira2], [PELO, 66 * tira2 - 30]]) { c.strokeStyle = col; c.lineWidth = w; c.beginPath(); c.moveTo(...sp); c.quadraticCurveTo(...g, ...m); c.stroke(); }
    c.strokeStyle = TRATTO; c.lineWidth = 15; ovale(m[0], m[1], 35, 33, PELO); c.strokeStyle = PELO; c.lineWidth = 66 * tira2 - 32; c.beginPath(); c.moveTo(lerp(m[0], g[0], 0.24), lerp(m[1], g[1], 0.24)); c.lineTo(lerp(m[0], g[0], 0.1), lerp(m[1], g[1], 0.1)); c.stroke(); c.strokeStyle = TRATTO; c.lineWidth = 15;
  };
  const davanti = codice > 0.02 || mani.some((m) => m && m[1] < 560); if (!davanti) { braccio(-1); braccio(1); }
  // La testa gira sul collo; il viso scivola di lato e fa sembrare che si volti.
  c.save(); c.translate(330, 500 + giu); c.rotate(capo); c.translate(-330, -500);
  const viso = (px, py) => [330 + (px - 330) * (1 - 0.1 * abs(volto)) + 36 * volto, py + 16 * su], lato = (px, py) => [px - 9 * volto, py - 4 * su], altro = (f) => (px, py) => f(660 - px, py);
  for (const s of [0, 1]) {
    const a = -orecchie[s], piega = (px, py) => { const b = stretta((292 - py) / 200), q = ruota(px, 285 + (py - 285) * (1 + tira * b), 262, 285, a * b ** 0.75); return lato(s ? 660 - q[0] : q[0], q[1]); };
    const p = percorso(ORECCHIO, piega); c.fillStyle = PELO; c.fill(p); c.stroke(p);
    c.strokeStyle = ROSA; c.lineWidth = 24; c.beginPath(); c.moveTo(...piega(258, 246)); c.quadraticCurveTo(...piega(238, 172), ...piega(206, 128)); c.stroke(); c.strokeStyle = TRATTO; c.lineWidth = 15;
  }
  ovale(330, 392, 126, 113, PELO);
  for (const s of [-1, 1]) ovale(...viso(330 + s * 84, 430), 24, 15, "#ffb3b870", 0, false);
  const arco = percorso(ARCO, lato); c.fillStyle = PELO; c.fill(arco); c.lineWidth = 38; c.stroke(arco); c.strokeStyle = cuffie; c.lineWidth = 14; c.stroke(arco); c.strokeStyle = TRATTO; c.lineWidth = 15;
  for (const s of [-1, 1]) ovale(...lato(330 + s * (134 - 8 * s * volto), 362), 32, 52, cuffie, s * 0.08);
  const occhio = (s) => viso(330 + s * 51, 376), riempi = (forma, f, col = TRATTO) => { c.fillStyle = col; c.fill(percorso(forma, f)); }, linea = (forma, f) => c.stroke(percorso(forma, f));
  if (occhi === "aperti") for (const s of [-1, 1]) { const [ex, ey] = occhio(s), px = ex + sguardo[0] * 9, py = ey + sguardo[1] * 8; ovale(px, py, 14, 20 * max(palpebra, 0.12), TRATTO, 0, false); if (palpebra > 0.5) ovale(px + 4, py - 7, 5, 6, "#fff", 0, false); }
  else if (occhi === "stupiti") for (const s of [-1, 1]) { const [ex, ey] = occhio(s); c.lineWidth = 11; ovale(ex, ey - 4, 33, 38, "#fff"); ovale(ex + sguardo[0] * 13, ey - 4 + sguardo[1] * 14, 10, 11, TRATTO, 0, false); c.lineWidth = 15; }
  else if (occhi === "terrore") for (const s of [-1, 1]) { // Occhi enormi, pupille piccolissime e sopracciglia in su.
    const [ex, ey] = occhio(s); c.lineWidth = 11; ovale(ex, ey - 6, 38, 45, "#fff"); ovale(ex + sguardo[0] * 17 + sin(t * 47 + s) * 1.6, ey - 6 + sguardo[1] * 20, 6.5, 7.5, TRATTO, 0, false); c.lineWidth = 12; c.beginPath(); c.moveTo(ex + s * 40, ey - 50); c.lineTo(ex - s * 14, ey - 76); c.stroke(); c.lineWidth = 15;
  }
  else if (occhi === "strabici") for (const s of [-1, 1]) { const [ex, ey] = occhio(s); c.lineWidth = 11; ovale(ex, ey - 2, 33, 34, "#fff"); ovale(ex - s * 14 + 4 * sin(t * 9), ey + s * 9 + 4 * cos(t * 9), 10, 11, TRATTO, 0, false); c.lineWidth = 15; }
  else if (occhi === "spirali") for (const s of [-1, 1]) { const [ex, ey] = occhio(s); c.lineWidth = 10; ovale(ex, ey - 2, 35, 36, "#fff"); c.lineWidth = 7; c.beginPath(); for (let i = 0; i <= 34; i++) { const a = i / 34 * TAU * 2.3 + t * 9 * s, r = 2 + i * 0.74; i ? c.lineTo(ex + cos(a) * r, ey - 2 + sin(a) * r) : c.moveTo(ex + cos(a) * r, ey - 2 + sin(a) * r); } c.stroke(); c.lineWidth = 15; }
  else if (occhi === "strizzati") { linea(STRIZZA, viso); linea(STRIZZA, altro((px, py) => { const p = viso(px, py); return [660 - p[0] + 72 * volto, p[1]]; })); }
  else if (occhi === "felici") for (const s of [-1, 1]) { const [ex, ey] = occhio(s); c.beginPath(); c.moveTo(ex - 22, ey + 10); c.quadraticCurveTo(ex, ey - 24, ex + 22, ey + 10); c.stroke(); }
  else for (const s of [-1, 1]) { const [ex, ey] = occhio(s); c.beginPath(); c.moveTo(ex - 21, ey - 3); c.quadraticCurveTo(ex, ey + 17, ex + 21, ey - 3); c.stroke(); }
  riempi(NASO, viso); const [bx, by] = viso(330, 456); c.lineWidth = 12;
  if (bocca === "sorriso" || bocca === "lingua") { if (bocca === "lingua") { const p = percorso(LINGUA, viso); c.fillStyle = "#ff8b95"; c.fill(p); c.stroke(p); linea(RIGA, viso); } linea(BOCCA, viso); linea(BOCCA, (px, py) => viso(660 - px, py)); }
  else if (bocca === "o") ovale(bx, by + 8, 13 + 7 * apre, 13 + 22 * apre, "#7a2136");
  else if (bocca === "canta") { const h = 9 + 36 * apre, w = 34 - 8 * apre; ovale(bx, by + h * 0.55, w, h, "#7a2136"); if (h > 20) { c.save(); c.beginPath(); c.ellipse(bx, by + h * 0.55, w - 5, h - 5, 0, 0, TAU); c.clip(); ovale(bx, by + h * 1.32, w * 0.8, h * 0.55, "#ff8b95", 0, false); c.restore(); } }
  else if (bocca === "denti") { c.beginPath(); c.moveTo(bx - 52, by - 12); c.quadraticCurveTo(bx, by + 6, bx + 52, by - 12); c.quadraticCurveTo(bx + 40, by + 40, bx, by + 42); c.quadraticCurveTo(bx - 40, by + 40, bx - 52, by - 12); c.closePath(); c.fillStyle = "#fff"; c.fill(); c.stroke(); c.lineWidth = 6; for (const d of [-24, 0, 24]) { c.beginPath(); c.moveTo(bx + d, by - 2 + (d ? -2 : 0)); c.lineTo(bx + d * 0.9, by + 34 - abs(d) * 0.2); c.stroke(); } }
  else if (bocca === "urlo") { const h = 26 + 26 * apre, w = 50 + 4 * sin(t * 41); c.beginPath(); c.moveTo(bx - w, by + h); for (let i = 1; i <= 12; i++) c.lineTo(bx - w + i * w / 6, by + h + sin(i * 1.6 + t * 38) * 5); c.quadraticCurveTo(bx + w * 0.9, by - 14, bx, by - 14); c.quadraticCurveTo(bx - w * 0.9, by - 14, bx - w, by + h); c.closePath(); c.fillStyle = "#7a2136"; c.fill(); c.save(); c.clip(); ovale(bx, by + h + 6, w * 0.6, h * 0.42, "#ff8b95", 0, false); c.restore(); c.stroke(); }
  else if (bocca === "onda") { c.beginPath(); for (let i = 0; i <= 24; i++) { const px = bx - 42 + i * 3.5, py = by + 8 + sin(i * 0.95 + t * 34) * 8; i ? c.lineTo(px, py) : c.moveTo(px, py); } c.stroke(); }
  c.lineWidth = 15;
  const berretto = K.cappello?.(); if (berretto) { c.save(); c.translate(-9 * volto, -6 + (o.berretto || 0)); for (const [tinta, p] of berretto) { c.fillStyle = tinta; c.fill(p); } c.restore(); }
  c.restore();
  if (codice > 0.02) cartello(c, 330, lerp(780, 702, codice), 400 * lerp(0.5, 1, codice));
  if (davanti) { braccio(-1); braccio(1); }
  c.restore();
}
const nota = (c, x, y, g, col, a = 0, doppia = false) => {
  c.save(); c.translate(x, y); c.rotate(a); c.fillStyle = c.strokeStyle = col; c.lineCap = c.lineJoin = "round"; c.lineWidth = g * 0.34;
  c.beginPath(); c.ellipse(0, 0, g, g * 0.74, -0.35, 0, TAU); c.fill(); c.beginPath(); c.moveTo(g * 0.86, -g * 0.2); c.lineTo(g * 0.86, -g * 3.5);
  if (doppia) { c.lineTo(g * 3.5, -g * 4); c.lineTo(g * 3.5, -g * 0.7); c.stroke(); c.beginPath(); c.ellipse(g * 2.64, -g * 0.5, g, g * 0.74, -0.35, 0, TAU); c.fill(); } else { c.quadraticCurveTo(g * 1.1, -g * 2.5, g * 2.1, -g * 2.2); c.stroke(); }
  c.restore();
};
const stella = (c, x, y, r, col, a = 0) => { c.save(); c.translate(x, y); c.rotate(a); c.fillStyle = col; c.strokeStyle = TRATTO; c.lineWidth = r * 0.22; c.lineJoin = "round"; c.beginPath(); for (let i = 0; i < 10; i++) { const q = i / 10 * TAU - PI / 2, d = i % 2 ? r * 0.46 : r; i ? c.lineTo(cos(q) * d, sin(q) * d) : c.moveTo(cos(q) * d, sin(q) * d); } c.closePath(); c.stroke(); c.fill(); c.restore(); };
const scritto = (c, che, x, y, g, col, a = 0) => { c.save(); c.translate(x, y); c.rotate(a); c.font = `850 ${g}px "Google Sans Flex", system-ui, sans-serif`; c.textAlign = "center"; c.lineJoin = "round"; c.lineWidth = g * 0.16; c.strokeStyle = TRATTO; c.strokeText(che, 0, 0); c.fillStyle = col; c.fillText(che, 0, 0); c.restore(); };
const zampetta = (t, f, a = 1) => abs(sin(t * f)) * a;

/* ---------- La ricerca ---------- */
/** I momenti del copione, in secondi. */
const Q = { cade: 0.55, tonfo: 1.2, schizza: 1.36, atterra: 1.92, scuote: 2.95, sveglio: 3.95, canta: 4.45, zitto: 7.6, trovato: 8.4, seduto: 9.05, spinge: 10.75, via: 12.3, secondo: 12.2, buca: 13.35, spia: 13.6, esce: 14.95, tasto: 16.95, volta: 17.55, posa: 18.1, scatto: 19.6, rivolta: 20.6, eccolo: 21.7, ferma: 23.6, traballa: 25, paura: 25.45, crolla: 25.95, botta: 26.35, buca2: 26.95, giu: 27.25, tuffa: 27.4, sparito: 28.15, chiude: 28.2, fine: 28.8 };
/** Ricominciando, il primo telefono rientra da solo: ci mette questi secondi, prima dello zero. */
const RIENTRO = 1.2;
function ricerca() {
  const atto = $(".atto-canticchia"), fermo = $(".fermo", atto), palco = $(".g-palco", atto), tela = $(".g-attore", atto), c = tela.getContext("2d"), sotto = $(".g-ombre", atto), d = sotto.getContext("2d"), passi = $$(".passi li", atto), lampo = $(".g-lampo", atto);
  const tasto = $(".g-tasto", atto), giro = $(".g-giro", tasto), t0 = pagina.tappe.find((x) => x.el === atto), CANTA = "africa", CODICE = "takeonme", PRIMA = "flowers", FUOCO = 1500;
  const tel = $$(".g-tel", atto).map((el) => ({ el, stato: "", foto: $(".g-foto", el), fronte: $(".g-fronte", el) }));
  [[tel[0], CANTA], [tel[1], CODICE]].forEach(([f, k]) => { vesti($(".g-arte", f.el), k); $(".g-titolo", f.el).textContent = brani[k].titolo; $(".g-artista", f.el).textContent = brani[k].artista; });
  let z = null, dpr = 1, tempo = 0, ultimo = 0, fermato = false, pronto = false, la = 200, lb = 200, xb = 0, xc = 0, xa = 0, xg = 0, suolo = 0, ka = 0.3, kb = 0.3, SUZ = 0;
  function misura() {
    if (MOTO) z = spazio(atto); else { const w = palco.clientWidth; z = { W: w, H: 460, largo: w > 700, cx: w / 2, cy: 230, w, h: 440 }; }
    dpr = min(devicePixelRatio || 1, pagina.fatica() > 1 ? 1 : 1.6); for (const e of [tela, sotto]) { e.width = round(z.W * dpr); e.height = round(z.H * dpr); }
    palco.style.perspective = `${FUOCO}px`; palco.style.perspectiveOrigin = `${z.cx}px ${z.cy}px`;
    la = min(z.w * 0.5, z.h * (z.largo ? 0.5 : 0.46), 320); lb = min(z.h / 2.3, z.w * 0.37, 290); suolo = z.h * 0.47;
    xb = z.w * (z.largo ? 0.2 : 0.235); xc = -z.w * (z.largo ? 0.17 : 0.225);
    ka = min(la * 0.95, z.w * 0.46) / ALTO; kb = min(lb * 1.4, z.h * 0.62, z.w * 0.52) / ALTO;
    // In piedi il primo telefono deve starci tutto: si allontana quanto serve. Il coniglio sta alla sua sinistra.
    SUZ = FUOCO * (1 - la / min(la, z.h * 0.88 / 2.1, z.w * 0.4)); xa = z.w * (z.largo ? 0.15 : 0.19); xg = -z.w * (z.largo ? 0.24 : 0.29);
    [la, lb].forEach((l, i) => { const e = tel[i].el; e.style.setProperty("--l", `${round(l)}px`); e.style.left = `${z.cx}px`; e.style.top = `${z.cy}px`; });
    if (MOTO) { tasto.style.left = z.largo ? "" : "var(--lato)"; tasto.style.right = z.largo ? "var(--lato)" : ""; tasto.style.top = `${round(z.largo ? z.cy + z.h / 2 - 56 : z.cy - z.h / 2)}px`; }
    pronto = true;
  }
  /** Dove cade sulla finestra un punto del telefono: gli stessi giri del CSS, dall'ultimo al primo. Torna anche quanto è ingrandito. */
  function punto(p, x, y, zz = 0) {
    const g = PI / 180, a = p.rz * g, b = p.ry * g, e = p.rx * g; let X = x * cos(a) - y * sin(a), Y = x * sin(a) + y * cos(a), Z = zz;
    [X, Z] = [X * cos(b) + Z * sin(b), -X * sin(b) + Z * cos(b)]; [Y, Z] = [Y * cos(e) - Z * sin(e), Y * sin(e) + Z * cos(e)];
    const f = FUOCO / (FUOCO - (Z + p.z)); return [z.cx + (X + p.x) * f, z.cy + (Y + p.y) * f, f];
  }
  /** Il primo telefono: sdraiato con lo schermo in su, poi in piedi, poi ruspa. */
  function primo(t, e) {
    const botta = molla(t - Q.tonfo, 3.4, 5.5), alzato = via(t, [Q.trovato + 0.05, 0], [Q.seduto - 0.05, 1, oltre]), basso = z.h * (z.largo ? 0.17 : 0.15);
    const rincorsa = via(t, [Q.spinge - 0.45, 0], [Q.spinge, 1]), corre = tra(t, Q.spinge, Q.via) ** 2.1, canta = parte(t, Q.canta, Q.canta + 0.3) * (1 - parte(t, Q.zitto - 0.2, Q.zitto)) * sin(t * 9.2);
    const x = z.w * 0.07 * rincorsa - (z.cx + xa + la * 2.1) * corre;
    return {
      x: lerp(z.w * 0.7, xa, e) + x, y: lerp(z.h * 0.95, basso, e) * (1 - alzato) + alzato * z.h * 0.03 + botta * la * 0.12 + canta * 3, z: lerp(-500, 0, e) + SUZ * alzato,
      rx: lerp(lerp(-20, 57, e), 5, alzato) + botta * 9, ry: lerp(-250, 0, e) + alzato * lerp(-17, 14, rincorsa) - 24 * parte(corre, 0, 0.12), rz: lerp(70, 11, e) * (1 - alzato) + botta * 5 + canta * 0.7 + 9 * rincorsa - 25 * parte(corre, 0, 0.1) + (corre > 0 ? sin(t * 30) * 1.4 : 0),
    };
  }
  /** Il secondo: arriva girando su sé stesso, poi si volta per scattare e torna a mostrare lo schermo. */
  function altro(t) {
    if (t >= Q.traballa) return finale(t);
    const a = tra(t, Q.secondo, Q.secondo + 0.95), entra = oltre(a), atterra = molla(t - Q.secondo - 0.8, 2.6, 5), premuto = molla(t - Q.tasto, 5, 8), su = parte(t, Q.volta - 0.1, Q.volta + 0.4) * (1 - parte(t, Q.rivolta + 0.2, Q.rivolta + 0.8)), scossa = molla(t - Q.scatto, 9, 7), gioia = zampetta(t - Q.eccolo, 6.3, exp(-(t - Q.eccolo) * 1.2)) * (t > Q.eccolo);
    const voltato = via(t, [Q.volta, -19], [Q.volta + 0.62, 140, oltre], [Q.rivolta, 140], [Q.rivolta + 0.7, 341, oltre]);
    return { x: lerp(z.W - z.cx + lb * 1.6, xb, entra), y: suolo - lb * 1.05 - abs(sin(a * PI * 2)) * z.h * 0.12 * (1 - a) - su * z.h * 0.035 - gioia * z.h * 0.06 - (su > 0.9 ? sin(t * 5) * 3 : 0), z: 0, rx: atterra * 7 + premuto * 5, ry: lerp(-400, 0, frena(a)) + voltato, rz: atterra * 6 + scossa * 3.5 + premuto * 2 };
  }
  /** Il finale: traballa, si appoggia sul coniglio, e quando la terra si apre gli va dietro a testa in giù. */
  function finale(t) {
    const g = PI / 180, sx = xb - lb / 2, spazio2 = max(sx - xc - 96 * kb, lb * 0.12), testa = 668 * kb, tocca = -Math.atan2(spazio2, testa) / g, sicuro = max(tocca, -46);
    const ondeggia = parte(t, Q.traballa, Q.crolla) * 5.5 * sin((t - Q.traballa) * 13), regge = t > Q.botta ? molla(t - Q.botta, 4, 6) * 5 + sin(t * 52) * 0.8 + 2 * sin(t * 9) : 0;
    const rz = t < Q.crolla ? ondeggia : via(t, [Q.crolla, 0], [Q.botta, sicuro, cade], [Q.giu, sicuro]) + regge, a = rz * g, perno = rz <= 0 ? -1 : 1;
    // Gira attorno allo spigolo su cui si appoggia.
    const px = xb + perno * lb / 2, X = -perno * lb / 2, Y = -lb * 1.05, x = px + X * cos(a) - Y * sin(a), y = suolo + X * sin(a) + Y * cos(a), ry = lerp(-19, 0, parte(t, Q.crolla, Q.botta));
    if (t < Q.giu) return { x, y, z: 0, rx: 0, ry, rz };
    const q = tra(t, Q.giu, Q.tuffa + 0.12), v = tra(t, Q.tuffa + 0.02, Q.sparito), alto = suolo - lb * 1.05 - lb * 0.25;
    return { x: lerp(x, xc, dolce(q)), y: lerp(lerp(y, alto, dolce(q)), suolo + lb * 1.25, cade(v)), z: 0, rx: 0, ry: 0, rz: lerp(sicuro, -180, dolce(q)) + 6 * sin(v * PI) };
  }
  const posa = (f, p) => { f.el.style.transform = `translate3d(${p.x.toFixed(1)}px,${p.y.toFixed(1)}px,${p.z.toFixed(1)}px) rotateX(${p.rx.toFixed(2)}deg) rotateY(${p.ry.toFixed(2)}deg) rotateZ(${p.rz.toFixed(2)}deg)`; };
  const mette = (f, s) => { if (f.stato === s) return false; f.stato = s; f.el.dataset.stato = s; return true; };
  const vedi = (f, si) => { if (f.si !== si) { f.si = si; f.el.style.visibility = si ? "visible" : "hidden"; } };
  const cuffie = () => colore(t0, "primary"), batte = (t) => (t % 2.9 < 0.13 ? 0.1 : 1);
  const POSA = (t) => ({ codice: 1, mani: [[140, 650], [520, 650]], bocca: "denti", occhi: "felici", capo: 0.1 * sin(t * 2.2) - 0.1, orecchie: [0.1, 0.42] });
  /** Quello che vede la fotocamera: prima un naso troppo vicino, poi la foto. */
  function inquadra(scatto) {
    const g = tel[1].foto, q = g.getContext("2d"), w = g.width, h = g.height, s = q.createLinearGradient(0, 0, 0, h); s.addColorStop(0, "#6a5a86"); s.addColorStop(1, "#2c2340"); q.setTransform(1, 0, 0, 1, 0, 0); q.fillStyle = s; q.fillRect(0, 0, w, h);
    if (scatto) { q.fillStyle = "#ffffff22"; q.beginPath(); q.ellipse(w / 2, h * 0.95, w * 0.42, h * 0.07, 0, 0, TAU); q.fill(); attore(q, { x: w / 2, y: h * 1.02, k: h * 0.92 / ALTO, ...POSA(0), occhi: "strabici", bocca: "lingua", cuffie: "#a48bff", t: 0.2 }); }
    else attore(q, { x: w * 0.56, y: h * 2.3, k: h * 2.7 / ALTO, volto: -0.3, su: -0.6, occhi: "stupiti", sguardo: [-0.4, 0.3], bocca: "o", apre: 0.3, cuffie: "#a48bff" });
  }
  /** Il coniglio secondo per secondo. Niente quando è fuori scena. */
  function coniglio(t, A, B) {
    const h2 = la * 1.05, bottone = punto(A, 0, -la * 0.16), terra = z.cy + suolo, qui = z.cx + xg, base = { cuffie: cuffie(), t, k: ka };
    if (t < Q.cade) return null;
    if (t < Q.tonfo) { // Cade dal cielo, con le orecchie al vento.
      const q = tra(t, Q.cade, Q.tonfo); return { ...base, x: bottone[0] + sin(q * 5) * la * 0.05, y: lerp(-10, bottone[1], cade(q)), sx: 1 - 0.13 * q, sy: 1 + 0.2 * q, giro: 0.14 * sin(q * 9), orecchie: [-0.32 + 0.1 * sin(t * 40), -0.32 - 0.1 * sin(t * 40)], tira: 0.35, occhi: "stupiti", sguardo: [0, 1], bocca: "o", apre: 1, mani: [[150 + 26 * sin(t * 38), 400], [510 + 26 * cos(t * 38), 400]], piedi: [24 * sin(t * 30), -24 * sin(t * 30)], berretto: -70 * q };
    }
    if (t < Q.schizza) { const q = tra(t, Q.tonfo, Q.schizza), giu = sin(q * PI); return { ...base, x: bottone[0], y: bottone[1], siede: 0.6, sx: 1 + 0.5 * giu, sy: 1 - 0.52 * giu, occhi: "strizzati", bocca: "onda", orecchie: [0.9, 0.9], mani: [[120, 700], [540, 700]] }; }
    if (t < Q.atterra) { // Lo schermo lo rimanda su, e finisce a terra di fianco, a sinistra.
      const q = tra(t, Q.schizza, Q.atterra); return { ...base, x: lerp(bottone[0], qui, q), y: lerp(bottone[1], terra, q * q * 0.6 + q * 0.4) - sin(q * PI) * z.h * 0.24, siede: 0.6 + 0.4 * q, giro: -TAU * dolce(q), occhi: "stupiti", bocca: "o", apre: 1, orecchie: [0.5 + 0.4 * sin(t * 30), 0.5 - 0.4 * sin(t * 30)], tira: 0.2, mani: [[140, 470 + 40 * sin(t * 34)], [520, 470 - 40 * sin(t * 34)]], berretto: -90 * sin(q * PI) };
    }
    if (t < Q.trovato) {
      const s = t - Q.atterra, colpo = molla(s + 0.06, 3.2, 5.2), siede = via(t, [Q.sveglio + 0.05, 1], [Q.canta - 0.05, 0, oltre]), o = { ...base, x: qui, y: terra, siede, sx: 1 + 0.36 * colpo, sy: 1 - 0.42 * colpo };
      if (t < Q.scuote) { const w = min(s * 2, 1); return { ...o, capo: 0.24 * sin(t * 5.4) * w, volto: 0.5 * cos(t * 5.4) * w, su: 0.4 * sin(t * 5.4), occhi: "strabici", bocca: s < 0.3 ? "o" : "lingua", apre: 0.4, orecchie: [0.75 + 0.2 * sin(t * 6), 1.15 + 0.2 * cos(t * 6)], berretto: max(0, 1 - s * 4) * -120 }; }
      if (t < Q.sveglio) { // Come un cane appena uscito dall'acqua.
        const q = t - Q.scuote, f = min(tra(q, 0, 0.18), 1 - tra(q, 0.72, 1)), a = q * TAU * 7.2; return { ...o, scuote: f, capo: 0.5 * sin(a) * f, volto: 1.1 * sin(a + 0.5) * f, testa: -10 * f, orecchie: [0.9 - 1.05 * sin(a - 1.1) * f, 0.9 + 1.05 * sin(a - 1.1) * f], tira: 0.28 * f, occhi: "strizzati", bocca: "onda", mani: [[214 - 20 * f, 742], [446 + 20 * f, 742]], giro: 0.05 * sin(a - 0.8) * f, sx: 1 + 0.05 * sin(a * 2) * f };
      }
      if (t < Q.canta) { const q = tra(t, Q.sveglio, Q.canta); return { ...o, occhi: q < 0.55 ? "stupiti" : "aperti", palpebra: 1, sguardo: [1, 0.4], volto: 0.75 * parte(q, 0, 0.4), su: 0.3, bocca: q < 0.55 ? "o" : "sorriso", orecchie: [-0.12 * oltre(q), -0.12 * oltre(q)], tira: 0.12 * sin(q * PI) }; }
      if (t < Q.zitto) { // Canta verso il telefono come se ci fosse uno stadio.
        const q = t - Q.canta, voce = 0.5 + 0.5 * sin(q * 8.2) * cos(q * 2.7), acuto = pieno2(q, 1.75, 2.15, 2.75, 3.05), dondola = sin(q * 4.6); return { ...o, x: qui + dondola * la * 0.03, sx: 1 - 0.03 * voce, sy: 1 + 0.05 * voce + 0.08 * acuto, giro: 0.05 + 0.03 * dondola - 0.08 * acuto, capo: 0.1 * dondola - 0.12 * acuto, volto: 0.75 + 0.2 * dondola - 0.3 * acuto, su: -0.2 - 0.9 * acuto, bocca: "canta", apre: max(voce, acuto), occhi: acuto > 0.3 ? "strizzati" : "chiusi", orecchie: [0.2 + 0.18 * dondola, 0.2 - 0.18 * dondola], mani: [[lerp(200, 262, voce), 640], [lerp(520, 566, voce) + 20 * dondola, lerp(560, 390, max(voce * 0.6, acuto))]], piedi: [zampetta(q, 4.6, 14) * (dondola > 0), zampetta(q, 4.6, 14) * (dondola < 0)] };
      }
      const q = tra(t, Q.zitto, Q.trovato); return { ...o, su: 0.3, volto: 0.85, occhi: "aperti", sguardo: [1, 0.5 + 0.3 * sin(t * 4)], bocca: "sorriso", orecchie: [-0.1, 0.9 * parte(q, 0, 0.3)], mani: [[262, 560], [452, 700]], piedi: [0, zampetta(t, 13, 20)], capo: 0.1, giro: 0.05 };
    }
    // Il telefono si alza e dice che canzone era; lui salta di gioia, poi lo vede arrivare e rotola via come una palla.
    const r = 300 * ka, muso = punto(A, -la / 2, h2 * 0.75)[0] - r * 0.95, preso = t > Q.spinge ? tra(qui - muso, 0, r * 0.7) : 0;
    if (t < Q.spinge || (preso <= 0 && t < Q.via)) {
      const s = t - Q.trovato, paura = parte(t, Q.spinge - 0.45, Q.spinge - 0.3), festa = parte(s, 0.05, 0.2) * (1 - paura), salto = abs(sin(s * TAU * 1.1)) * festa;
      return { ...base, x: qui - paura * la * 0.04 * abs(sin(t * 32)), y: terra - salto * z.h * 0.12, sx: 1 - 0.07 * salto, sy: 1 + 0.09 * salto - 0.05 * festa * (1 - salto), volto: lerp(0.5, 0.95, paura), giro: -0.1 * paura, occhi: paura > 0.5 ? "stupiti" : "felici", sguardo: [1, 0], bocca: paura > 0.5 ? "o" : "canta", apre: paura > 0.5 ? 0.6 : 0.5 + 0.3 * sin(t * 9), capo: 0.1 * sin(t * 6.4) * festa, orecchie: [0.15 + 0.2 * sin(t * 12) * festa - 0.25 * paura, 0.15 - 0.2 * sin(t * 12) * festa - 0.25 * paura], tira: 0.15 * paura, mani: [[lerp(196, 150, festa), lerp(lerp(676, 560, paura), 420 + 40 * sin(t * 13), festa)], [lerp(lerp(464, 540, paura), 510, festa), lerp(lerp(676, 540, paura), 420 - 40 * sin(t * 13), festa)]] };
    }
    if (t < Q.via + 0.2) {
      const x = min(qui, muso), rimbalza = abs(sin((t - Q.spinge) * 9)) * r * 0.22 * preso;
      return { ...base, x, y: terra - rimbalza, siede: preso, rotola: preso, giro: -max(0, qui - x) / r * 1.15, occhi: "spirali", bocca: "o", apre: 0.8, orecchie: [0.9 + 0.4 * sin(t * 25), 0.9 - 0.4 * sin(t * 25)], mani: [[214, 620], [446, 620]] };
    }
    if (t < Q.spia) return null;
    const casa = { ...base, x: z.cx + xc, y: terra, k: kb, palpebra: batte(t) };
    if (t < Q.esce) { // Spunta da una buca: prima le orecchie, poi gli occhi.
      const fuori = via(t, [Q.spia, 0], [Q.spia + 0.3, 0.3, oltre], [Q.spia + 0.55, 0.3], [Q.spia + 0.8, 0.62, oltre], [Q.esce - 0.12, 0.62], [Q.esce, 0.5]), volto = via(t, [Q.spia + 0.8, 0], [Q.spia + 0.95, -1], [Q.spia + 1.15, -1], [Q.spia + 1.27, 1]); return { ...casa, buca: 1, y: terra + (1 - fuori) * ALTO * kb, volto, sguardo: [volto, 0], orecchie: [0.1 * sin(t * 14) - 0.05, -0.05 - 0.1 * sin(t * 14)], bocca: "sorriso", mani: [[206, 560], [454, 560]] };
    }
    const vicino = via(t, [Q.esce + 0.95, 0], [Q.esce + 1.35, 1], [Q.volta, 1], [Q.volta + 0.4, 0]), passo = z.w * (z.largo ? 0.05 : 0.03), x = casa.x + passo * vicino, saltello = (t > Q.esce + 0.95 && t < Q.esce + 1.35) || (t > Q.volta && t < Q.volta + 0.4) ? abs(sin((t - Q.esce - 0.95) * PI / 0.2)) * 60 * kb : 0;
    if (t < Q.esce + 0.5) { const q = tra(t, Q.esce, Q.esce + 0.42), dopo = molla(t - Q.esce - 0.42, 3, 7); return { ...casa, y: terra + (1 - q) * 0.5 * ALTO * kb * (1 - q) - sin(q * PI) * z.h * 0.2, sx: 1 - 0.1 * sin(q * PI) + 0.2 * dopo, sy: 1 + 0.12 * sin(q * PI) - 0.24 * dopo, buca: q < 0.3 ? 1 : 0, orecchie: [q < 0.5 ? 0.5 : -0.2 * (1 - q), q < 0.5 ? 0.5 : -0.2 * (1 - q)], volto: q, occhi: "aperti", bocca: "o", apre: 0.2, mani: [[170, 470], [490, 470]] }; }
    if (t < Q.volta) { // Curioso: piega la testa, annusa, e poi non resiste.
      const stende = via(t, [Q.tasto - 0.42, 0], [Q.tasto - 0.24, -0.12], [Q.tasto, 1, cade], [Q.tasto + 0.1, 1], [Q.tasto + 0.38, 0]), [bx, by] = punto(B, 0, lb * 0.245), mano = [330 + (bx - x) / kb, TERRA + (by - terra) / kb], annusa = t < Q.tasto - 0.4 ? sin(t * 22) * 0.12 : 0, sorpreso = t > Q.tasto + 0.12;
      return { ...casa, x, y: terra - saltello, volto: 0.95, su: 0.1 + annusa, capo: via(t, [Q.esce + 0.5, 0], [Q.esce + 0.7, 0.3], [Q.tasto - 0.4, 0.22], [Q.tasto, 0.05]), giro: 0.09 * max(stende, 0), sguardo: [1, 0.25], occhi: sorpreso ? "stupiti" : "aperti", bocca: sorpreso ? "o" : "sorriso", apre: 0.35, orecchie: [via(t, [Q.esce + 0.5, 0], [Q.esce + 0.75, 0.55], [Q.tasto, 0]), -0.1], curioso: pieno2(t, Q.esce + 0.55, Q.esce + 0.7, Q.tasto - 0.7, Q.tasto - 0.5), mani: [null, abs(stende) > 0.01 ? [lerp(470, mano[0], stende), lerp(690, mano[1], stende)] : null] };
    }
    const tira = parte(t, Q.posa - 0.1, Q.posa + 0.18);
    if (t < Q.scatto) { const p = POSA(t), ritocco = pieno2(t, Q.posa + 0.35, Q.posa + 0.5, Q.posa + 0.8, Q.posa + 0.95); return { ...casa, x, y: terra - saltello, volto: 0.55, occhi: tira > 0.5 ? p.occhi : "stupiti", bocca: tira > 0.5 ? p.bocca : "o", apre: 0.3, codice: tira, capo: p.capo * tira, orecchie: [lerp(-0.1, p.orecchie[0], tira), lerp(-0.1, p.orecchie[1], tira) - 0.4 * ritocco], sx: 1 + 0.03 * sin(t * 6), mani: tira > 0.05 ? [p.mani[0], [lerp(p.mani[1][0], 480, ritocco), lerp(p.mani[1][1], 220 + 18 * sin(t * 30), ritocco)]] : [null, null] }; }
    if (t < Q.eccolo) { const s = t - Q.scatto, colpo = molla(s, 4, 5), p = POSA(Q.scatto), torna = parte(t, Q.rivolta + 0.35, Q.rivolta + 0.75); return { ...casa, ...p, x: x - colpo * 12, sx: 1 + 0.1 * colpo, sy: 1 - 0.1 * colpo, occhi: torna > 0.5 ? "aperti" : s < 0.12 ? "strizzati" : "spirali", bocca: torna > 0.5 ? "sorriso" : "denti", volto: 0.55 + 0.35 * torna, sguardo: [1, 0], capo: 0.08 * sin(t * 4) * (1 - torna), codice: 1, orecchie: [lerp(1.2, 0, torna) + 0.1 * colpo, lerp(1.2, -0.1, torna) - 0.1 * colpo] }; }
    if (t >= Q.paura) {
      if (t > Q.giu + 0.5) return null;
      const nota2 = parte(t, Q.paura, Q.paura + 0.12), sotto2 = tra(t, Q.botta - 0.03, Q.botta + 0.06), colpo = molla(t - Q.botta, 3.4, 4.5), guarda = parte(t, Q.buca2 + 0.05, Q.buca2 + 0.15), q = tra(t, Q.giu, Q.giu + 0.42), trema = sin(t * 57) * 5 * kb * nota2;
      return { ...casa, k: kb, x: casa.x + trema, y: terra + cade(q) * ALTO * kb * 1.25, buca: t > Q.buca2 ? 2 : 0, sx: 1 + 0.16 * sotto2 * (1 - q) + 0.2 * colpo - 0.16 * q, sy: 1 - 0.14 * sotto2 * (1 - q) - 0.26 * colpo + 0.26 * q, giro: -0.09 * nota2 * (1 - sotto2), volto: lerp(0.35, 0.85, nota2) * (1 - guarda * 0.8), su: lerp(-0.9, 1, guarda), occhi: nota2 > 0.4 ? "terrore" : "aperti", sguardo: [lerp(0.8, 0, guarda), lerp(-0.7, 0.9, guarda)], bocca: nota2 > 0.4 ? "urlo" : "o", apre: 0.5 + 0.5 * max(sotto2, q), orecchie: [lerp(-0.2, 1.05, sotto2) * (1 - q) - 0.35 * q, lerp(-0.2, 1.25, sotto2) * (1 - q) - 0.35 * q], tira: 0.3 * q, testa: 12 * sotto2, berretto: -110 * q, sudore: nota2 * (1 - q),
        mani: [[lerp(lerp(206, 236, nota2), 214, sotto2), lerp(lerp(676, 478, nota2), 236, sotto2) + 9 * sin(t * 49)], [lerp(lerp(464, 424, nota2), 500, sotto2), lerp(lerp(676, 478, nota2), 250, sotto2) - 9 * sin(t * 49)]] };
    }
    // È lui: salti di gioia, e poi resta lì a ballare finché il telefono non perde l'equilibrio.
    const s = t - Q.eccolo, gioia = 1 - parte(t, Q.eccolo + 1.1, Q.eccolo + 1.5), salto = abs(sin(s * TAU * 1.05)), balla = sin(t * 5.2);
    return { ...casa, x, y: terra - salto * z.h * 0.12 * gioia, sx: 1 + (0.1 - 0.16 * salto) * gioia, sy: 1 - (0.12 - 0.2 * salto) * gioia + 0.02 * balla, volto: lerp(0.35 + 0.2 * balla, 0.5, gioia), capo: 0.09 * balla, codice: 1 - parte(t, Q.eccolo + 0.05, Q.eccolo + 0.25), occhi: gioia > 0.5 ? "felici" : balla > 0.92 ? "chiusi" : "felici", bocca: gioia > 0.5 ? "canta" : "sorriso", apre: 0.8, orecchie: [0.12 + 0.16 * balla - 0.3 * salto * gioia, 0.12 - 0.16 * balla - 0.3 * salto * gioia], mani: [[lerp(196 - 12 * balla, 152, gioia), lerp(676 + 22 * balla, 420, gioia)], [lerp(464 - 12 * balla, 508, gioia), lerp(676 - 22 * balla, 420, gioia)]], piedi: [balla > 0 ? 12 * balla * (1 - gioia) : 0, balla < 0 ? -12 * balla * (1 - gioia) : 0] };
  }
  const pieno2 = (t, a, b, e, f) => parte(t, a, b) * (1 - parte(t, e, f));
  /** Tutto quello che si vede in un istante: `e` quanto è entrato il primo telefono. */
  function disegna(t, e) {
    const A = primo(t, e), B = altro(t), siA = t < Q.via && e > 0.01, siB = t >= Q.secondo && t < Q.sparito;
    vedi(tel[0], siA); vedi(tel[1], siB); if (siA) posa(tel[0], A); if (siB) posa(tel[1], B);
    mette(tel[0], t < Q.tonfo ? "cerca" : t < Q.zitto ? "ascolta" : t < Q.trovato ? "pensa" : "trovato");
    const nuovo = t < Q.tasto + 0.08 ? "cerca" : t < Q.scatto ? "camera" : t < Q.eccolo ? "foto" : "trovato"; if (mette(tel[1], nuovo) && (nuovo === "camera" || nuovo === "foto")) inquadra(nuovo === "foto");
    tel[1].el.classList.toggle("premuto", abs(t - Q.tasto - 0.04) < 0.12);
    const ora = t < Q.trovato ? PRIMA : t < Q.secondo ? CANTA : t < Q.eccolo ? PRIMA : CODICE; if (t0.ora !== ora) t0.ora = ora;
    const o = coniglio(t, A, B), primario = colore(t0, "primary"), terzo = colore(t0, "tertiary");
    for (const q of [c, d]) { q.setTransform(dpr, 0, 0, dpr, 0, 0); q.clearRect(0, 0, z.W, z.H); }
    const terra = z.cy + suolo, ombra = (x, y, w, h, a) => { d.fillStyle = `rgba(0,0,0,${(a * (chiaro() ? 0.5 : 1)).toFixed(3)})`; for (let i = 0; i < 4; i++) { d.globalAlpha = 0.3; d.beginPath(); d.ellipse(x, y, max(w * (1 - i * 0.17), 0.1), max(h * (1 - i * 0.17), 0.1), 0, 0, TAU); d.fill(); } d.globalAlpha = 1; };
    // Le ombre stanno sotto ai telefoni; quella di chi cade sul primo, invece, ci va sopra.
    if (siA) { const [x] = punto(A, 0, 0), su = parte(t, Q.trovato, Q.seduto); ombra(x, lerp(z.cy + A.y + la * 0.6, terra, su), la * lerp(0.85, 0.42, su) * e, la * lerp(0.24, 0.05, su), 0.6 * e); }
    if (siB && t < Q.giu) ombra(z.cx + B.x, terra + 4, lb * lerp(0.28, 0.6, abs(cos(B.ry * PI / 180))), lb * 0.055, 0.7);
    if (t > Q.schizza + 0.2 && o && !o.buca) ombra(o.x, terra + 3, 150 * o.k * (1 - stretta((terra - o.y) / z.h * 2)), 22 * o.k, 0.7);
    if (t < Q.tonfo && t > Q.cade - 0.3) { const [x, y, f] = punto(A, 0, -la * 0.16), q = tra(t, Q.cade - 0.3, Q.tonfo); c.fillStyle = `rgba(20,8,24,${0.45 * q})`; c.beginPath(); c.ellipse(x, y, la * f * lerp(0.05, 0.27, q), la * f * lerp(0.02, 0.12, q), -0.1, 0, TAU); c.fill(); }
    // La buca da cui torna.
    const seconda = t > Q.buca2, buca = seconda ? via(t, [Q.buca2, 0], [Q.buca2 + 0.22, 1, oltre], [Q.chiude, 1], [Q.chiude + 0.2, 0]) : via(t, [Q.buca, 0], [Q.buca + 0.25, 1, oltre], [Q.esce + 0.4, 1], [Q.esce + 0.6, 0]), bx = z.cx + xc, bw = (seconda ? max(178 * kb, lb * 0.66) : 178 * kb) * buca, bh = bw * 0.225;
    // La seconda volta ci cade anche il telefono: la buca sta sotto di lui, e ciò che passa la terra non si vede più.
    const taglia = seconda && t > Q.giu && t < Q.sparito + 0.05 ? `path("M0 0H${z.W}V${terra.toFixed(1)}H${(bx + bw).toFixed(1)}A${bw.toFixed(1)} ${bh.toFixed(1)} 0 0 1 ${(bx - bw).toFixed(1)} ${terra.toFixed(1)}H0Z")` : "";
    if (palco.taglia !== taglia) { palco.taglia = taglia; palco.style.clipPath = taglia; }
    if (seconda && buca > 0.02) { d.fillStyle = "#0a070c"; d.beginPath(); d.ellipse(bx, terra, bw, bh, 0, 0, TAU); d.fill(); d.strokeStyle = colore(t0, "outline-variant"); d.lineWidth = 6 * kb; d.stroke(); }
    if (!seconda && buca > 0.02) { c.fillStyle = "#0a070c"; c.beginPath(); c.ellipse(bx, terra, bw, bh, 0, 0, TAU); c.fill(); }
    // Quando la buca si richiude: puff.
    const puff = tra(t, Q.chiude + 0.1, Q.fine - 0.05); if (puff > 0 && puff < 1) { for (let i = 0; i < 7; i++) { const a = -PI * (0.08 + i * 0.14), w = lb * 0.75 * frena(puff); c.globalAlpha = 0.5 * (1 - puff); c.fillStyle = colore(t0, "on-surface-variant"); c.beginPath(); c.arc(bx + cos(a) * w, terra + sin(a) * w * 0.5, lb * 0.085 * (1 - puff * 0.4), 0, TAU); c.fill(); } c.globalAlpha = 1; }
    // Il tonfo: onde sullo schermo e stelle.
    const s = t - Q.tonfo, bottone = punto(A, 0, -la * 0.16);
    if (s > 0 && s < 1.1) { for (let i = 0; i < 3; i++) { const q = tra(s, i * 0.13, i * 0.13 + 0.7); if (q > 0 && q < 1) { const [x, y, f] = punto(A, 0, -la * 0.16); c.strokeStyle = primario; c.globalAlpha = 1 - q; c.lineWidth = 5 * (1 - q) + 1; c.beginPath(); c.ellipse(x, y, la * f * (0.2 + 0.42 * frena(q)), la * f * (0.1 + 0.23 * frena(q)), -0.12, 0, TAU); c.stroke(); } } c.globalAlpha = 1; for (let i = 0; i < 9; i++) { const q = frena(min(s / 0.75, 1)), a = -PI * (0.06 + i * 0.11), r = la * (0.3 + 0.62 * q); if (q < 1) stella(c, bottone[0] + cos(a) * r, bottone[1] - la * 0.15 + sin(a) * r * 0.85 + s * s * la * 0.5, la * 0.075 * (1 - q * 0.6), "#ffd54a", s * 6 + i); } }
    // Le note vanno dalla bocca al microfono del telefono, e lì fanno un'onda.
    if (t > Q.canta && t < Q.trovato) {
      const [mx, my, mf] = punto(A, 0, -la * 0.16); for (let i = 0; i < 15; i++) {
        const q = tra(t, Q.canta + 0.1 + i * 0.205, Q.canta + 1.2 + i * 0.205); if (q <= 0) continue;
        if (q >= 1) { const w = tra(t, Q.canta + 1.2 + i * 0.205, Q.canta + 1.65 + i * 0.205); if (w < 1) { c.strokeStyle = i % 2 ? terzo : primario; c.globalAlpha = 0.8 * (1 - w); c.lineWidth = 3; c.beginPath(); c.ellipse(mx, my, la * mf * 0.42 * frena(w), la * mf * 0.16 * frena(w), -0.12, 0, TAU); c.stroke(); c.globalAlpha = 1; } continue; }
        const x0 = o.x + 95 * o.k, y0 = o.y - 340 * o.k, gx = lerp(x0, mx, 0.55), gy = y0 - z.h * (0.1 + 0.09 * (i % 3)), p = q * q * (3 - 2 * q), x = (1 - p) ** 2 * x0 + 2 * p * (1 - p) * gx + p * p * mx, y = (1 - p) ** 2 * y0 + 2 * p * (1 - p) * gy + p * p * my;
        nota(c, x + sin(t * 9 + i) * 5, y, la * 0.036 * min(q * 6, 1) * (1 - 0.35 * p), i % 2 ? terzo : primario, 0.3 * sin(t * 7 + i * 2), i % 3 === 0);
      }
    }
    if (o) {
      const { scuote = 0, curioso = 0, rotola = 0 } = o;
      c.save(); if (o.buca) { c.beginPath(); c.rect(bx - bw * 3, 0, bw * 6, terra); c.ellipse(bx, terra, bw, bh * 0.9, 0, 0, PI); c.clip(); }
      // Scuotendosi si vede doppio, e volano via le stelle che gli giravano in testa.
      if (scuote > 0.1 && !quieta()) for (const [r, v] of [[0.034, 0.16], [0.018, 0.26]]) { const p = coniglio(t - r, A, B); if (p) attore(c, { ...p, vela: v * scuote }); }
      if (rotola) { c.strokeStyle = colore(t0, "on-surface-variant"); c.lineCap = "round"; for (let i = 0; i < 4; i++) { const y = o.y - (90 + i * 140) * o.k, w = (90 + 60 * caso(floor(t * 14) + i)) * o.k; c.globalAlpha = 0.4; c.lineWidth = 9 * o.k; c.beginPath(); c.moveTo(o.x + 330 * o.k, y); c.lineTo(o.x + 330 * o.k + w, y); c.stroke(); } c.globalAlpha = 1; }
      attore(c, o); c.restore();
      if (o.buca === 1) { c.strokeStyle = colore(t0, "outline-variant"); c.lineWidth = 7 * kb; c.lineCap = "round"; c.beginPath(); c.ellipse(bx, terra, bw, bh, 0, 0.05, PI - 0.05); c.stroke(); }
      const cima = o.y - (690 - (o.siede || 0) * 60) * o.k;
      if (t > Q.atterra + 0.15 && t < Q.sveglio) { const via2 = tra(t, Q.scuote + 0.1, Q.sveglio - 0.1), si = parte(t, Q.atterra + 0.15, Q.atterra + 0.4); for (let i = 0; i < 5; i++) { const a = t * 4.4 + i / 5 * TAU, r = o.k * lerp(250, 900, frena(via2)); if (via2 < 1) stella(c, o.x + cos(a) * r, cima + 90 * o.k + sin(a) * r * lerp(0.24, 0.6, via2) - via2 * 60 * o.k, 36 * o.k * si * (1 - via2 * 0.6), i % 2 ? "#ffd54a" : primario, a); } }
      if (scuote > 0.1) { c.strokeStyle = colore(t0, "on-surface-variant"); c.lineWidth = 11 * o.k; c.lineCap = "round"; for (const l of [-1, 1]) for (let i = 0; i < 3; i++) { c.globalAlpha = scuote * (0.85 - i * 0.22); c.beginPath(); c.arc(o.x, o.y - 370 * o.k, (300 + i * 46 + 14 * sin(t * 60)) * o.k, l > 0 ? -0.42 : PI - 0.42, l > 0 ? 0.42 : PI + 0.42); c.stroke(); } c.globalAlpha = 1; }
      if (t > Q.sveglio && t < Q.canta) scritto(c, "!", o.x + 205 * o.k, cima + 60 * o.k, 190 * o.k * oltre(tra(t, Q.sveglio, Q.sveglio + 0.2)), primario, 0.18);
      if (curioso > 0.02) scritto(c, "?", o.x - 170 * o.k, cima + 70 * o.k - 14 * o.k * sin(t * 6), 180 * o.k * curioso, primario, -0.2);
      if (o.sudore > 0.05) for (let i = 0; i < 6; i++) { const q = (t * 2.1 + i / 6) % 1, l = i % 2 ? 1 : -1, x = o.x + l * (150 + 170 * q + 20 * (i % 3)) * o.k, y = cima + (150 - 190 * q + 260 * q * q + 34 * (i % 3)) * o.k; c.globalAlpha = o.sudore * (1 - q); c.fillStyle = "#7cc8ff"; c.strokeStyle = TRATTO; c.lineWidth = 5 * o.k; c.beginPath(); c.moveTo(x, y - 24 * o.k); c.quadraticCurveTo(x + 17 * o.k, y, x, y + 10 * o.k); c.quadraticCurveTo(x - 17 * o.k, y, x, y - 24 * o.k); c.fill(); c.stroke(); } c.globalAlpha = 1;
      if (t > Q.botta && t < Q.botta + 0.6) { const q = tra(t, Q.botta, Q.botta + 0.6); for (let i = 0; i < 6; i++) { const a = -PI * (0.15 + i * 0.14), w = (180 + 330 * frena(q)) * o.k; stella(c, o.x + cos(a) * w, cima + 30 * o.k + sin(a) * w * 0.7, 40 * o.k * (1 - q), "#ffd54a", q * 5 + i); } }
      // Festa, le due volte che trova la canzone.
      for (const [quando, dura] of [[Q.trovato + 0.1, 1.7], [Q.eccolo, 1.6]]) { const q = tra(t, quando, quando + dura); if (q > 0 && q < 1) for (let i = 0; i < 16; i++) { const a = -PI / 2 + (i / 15 - 0.5) * 2.9, v = z.h * (0.42 + 0.2 * caso(i)), x = lerp(o.x, z.cx, 0.35) + cos(a) * v * frena(q) * 1.1, y = z.cy + sin(a) * v * frena(q) * 0.85 + q * q * z.h * 0.42; c.globalAlpha = 1 - parte(q, 0.65, 1); i % 3 ? nota(c, x, y, la * 0.03 * (0.7 + 0.6 * caso(i + 9)), i % 2 ? terzo : primario, sin(t * 5 + i), i % 4 === 0) : stella(c, x, y, la * 0.035, "#ffd54a", t * 4 + i); } c.globalAlpha = 1; }
      if (t >= Q.eccolo + 1.4 && t < Q.paura) for (let i = 0; i < 3; i++) { const q = (t * 0.42 + i / 3) % 1; c.globalAlpha = sin(q * PI) * 0.9; nota(c, o.x - (150 + 60 * i - 200 * (i % 2)) * o.k + sin(t * 2 + i) * 9, cima + 60 * o.k - q * z.h * 0.12, 24 * o.k, i % 2 ? terzo : primario, 0.3 * sin(t * 3 + i)); } c.globalAlpha = 1;
    }
    // La spia che mette a fuoco, e il lampo: uno solo.
    const f = t - Q.scatto;
    if (siB && t > Q.volta + 0.5 && f < 0.5) {
      const [x, y] = punto(B, -lb * 0.095, -lb * 0.92, -lb * 0.04), accesa = f < 0 ? (floor((t - Q.volta) * 6) % 2 ? 0.45 : 0) * (t > Q.posa + 0.4) : 1 - tra(f, 0, 0.45), r = lb * (f < 0 ? 0.13 : 0.2 + 2.2 * frena(tra(f, 0, 0.2)));
      if (accesa > 0) { const g = c.createRadialGradient(x, y, 0, x, y, r); g.addColorStop(0, `rgba(255,255,255,${accesa})`); g.addColorStop(0.25, `rgba(255,250,225,${accesa * 0.7})`); g.addColorStop(1, "rgba(255,250,225,0)"); c.fillStyle = g; c.fillRect(x - r, y - r, r * 2, r * 2); if (f >= 0) { c.strokeStyle = `rgba(255,255,255,${accesa})`; c.lineWidth = 5; for (let i = 0; i < 12; i++) { const a = i / 12 * TAU + 0.2; c.beginPath(); c.moveTo(x + cos(a) * r * 0.2, y + sin(a) * r * 0.2); c.lineTo(x + cos(a) * r * (i % 2 ? 0.5 : 0.8), y + sin(a) * r * (i % 2 ? 0.5 : 0.8)); c.stroke(); } } }
    }
    lampo.style.opacity = f > 0 && f < 0.7 ? (0.62 * (1 - tra(f, 0.04, 0.6)) ** 1.8).toFixed(3) : "0";
    if (f > 0 && f < 0.6) scritto(c, T("g.click"), z.cx + B.x * 0.35, z.cy - z.h * 0.28 + 10 * f, z.h * 0.11 * oltre(min(f * 6, 1)), chiaro() ? colore(t0, "primary") : "#fff", -0.12);
  }
  const caso = (i) => { const v = sin(i * 71.3 + 9.7) * 43758.5453; return v - floor(v); };
  let icona = "";
  function segna() {
    const quale = fermato ? "play" : "pausa"; giro.style.strokeDashoffset = (100 - 100 * stretta(tempo / Q.fine)).toFixed(1);
    if (icona !== quale + radice.lang) { icona = quale + radice.lang; $("use", tasto).setAttribute("href", `#i-${quale}`); tasto.setAttribute("aria-label", T(`g.${quale}`)); tasto.title = T(`g.${quale}`); }
  }
  if (!MOTO) { const rifai = () => { misura(); tempo = Q.ferma; disegna(Q.ferma, 1); }; rifai(); setTimeout(rifai, 1500); addEventListener("resize", rifai); document.addEventListener("lingua", rifai); document.addEventListener("stagione", rifai); new MutationObserver(rifai).observe(radice, { attributes: true, attributeFilter: ["data-tema", "style"] }); return; }
  tasto.onclick = () => { fermato = !fermato; segna(); pagina.rifai(); };
  const FASCE = [[-RIENTRO, -RIENTRO / 2, Q.canta - 0.45, Q.canta - 0.15], [Q.canta - 0.1, Q.canta + 0.25, Q.spinge - 0.45, Q.spinge - 0.05], [Q.secondo + 0.7, Q.secondo + 1.2, Q.scatto - 0.5, Q.scatto - 0.2], [Q.eccolo, Q.eccolo + 0.4, Q.traballa - 0.1, Q.traballa + 0.25]];
  // Per le prove: porta la scena a un secondo preciso e la ferma lì.
  pagina.comica = { durata: Q.fine, a(s) { tempo = s; fermato = true; pagina.rifai(); }, dove: () => tempo };
  pagina.aggiungi({
    el: fermo, misura,
    muovi(u, ms, t) {
      if (!pronto) return false; const dt = min((ms - ultimo) / 1000, 0.05) || 0.016; ultimo = ms;
      if (u > -0.6) { K.figura(CANTA); K.figura(CODICE); }
      if (quieta()) tempo = Q.ferma; else if (!fermato && u > -0.1 && u < 1.7 && !document.hidden) { tempo += dt; if (tempo >= Q.fine) tempo = -RIENTRO; } // Caduto nella buca, ricasca dal cielo.
      const e = tempo > 0 ? 1 : tempo < 0 ? dolce(tra(tempo, -RIENTRO, -0.05)) : dolce(tra(u, -0.8, -0.1)); disegna(tempo, e); segna(); leggi(passi, FASCE, tempo); return true;
    },
  }, atto);
}

/* ---------- L'app minimale ---------- */
// Le misure sono quelle di docs/GRAFICA.md: player aperto, un portatile, percentuale di un core.
function minimale() {
  const el = $("#minimale"), tela = $(".m-scena", el), c = tela.getContext("2d"), leva = $(".m-leva", el), numeri = $$("[data-da]", el), t0 = pagina.tappe.find((x) => x.el === el);
  let w = 1, h = 1, dpr = 1, k = 0, meta = 0, ultimo = 0;
  function misura() { w = tela.clientWidth; h = tela.clientHeight; dpr = min(devicePixelRatio || 1, 1.5); tela.width = round(w * dpr); tela.height = round(h * dpr); }
  function disegna(t) {
    const primo = colore(t0, "primary"), terzo = colore(t0, "tertiary"), vivo = 1 - k, l = min(h * 0.62, w * 0.5) / ALTO, terra = h * 0.86, x = w / 2, balla = sin(t * 7.4), salto = abs(sin(t * 7.4)) * vivo;
    c.setTransform(dpr, 0, 0, dpr, 0, 0); c.clearRect(0, 0, w, h);
    if (vivo > 0.01) {
      c.save(); c.globalAlpha = vivo;
      for (let i = 0; i < 4; i++) { const a = -PI / 2 + (i - 1.5) * 0.42 + 0.28 * sin(t * 1.9 + i * 1.7), g = c.createLinearGradient(w * (0.2 + i * 0.2), h, w / 2 + cos(a) * h, h + sin(a) * h * 1.2); g.addColorStop(0, i % 2 ? terzo : primo); g.addColorStop(1, "transparent"); c.globalAlpha = 0.34 * vivo; c.fillStyle = g; c.beginPath(); c.moveTo(w * (0.2 + i * 0.2), h * 1.02); c.lineTo(w * (0.2 + i * 0.2) + cos(a - 0.12) * h * 1.4, h + sin(a - 0.12) * h * 1.4); c.lineTo(w * (0.2 + i * 0.2) + cos(a + 0.12) * h * 1.4, h + sin(a + 0.12) * h * 1.4); c.fill(); }
      c.globalAlpha = vivo; const n = 25; for (let i = 0; i < n; i++) { const v = (0.25 + 0.75 * abs(sin(t * (3 + i % 5) + i * 1.3))) * h * 0.26 * vivo; c.fillStyle = i % 2 ? primo : terzo; c.globalAlpha = 0.5 * vivo; c.beginPath(); c.roundRect(w * 0.05 + i * w * 0.9 / n, h - v, w * 0.9 / n * 0.62, v + 10, 5); c.fill(); }
      for (let i = 0; i < 7; i++) { const q = (t * 0.45 + i / 7) % 1; c.globalAlpha = sin(q * PI) * vivo; nota(c, x + sin(i * 2.4) * w * 0.38 + sin(t * 2 + i) * 10, terra - q * h * 0.85, 9, i % 2 ? terzo : primo, sin(t * 3 + i) * 0.5, i % 3 === 0); }
      c.restore();
    }
    c.fillStyle = "rgba(0,0,0,.28)"; c.beginPath(); c.ellipse(x, terra + 3, 150 * l * (1 - salto * 0.2), 20 * l, 0, 0, TAU); c.fill();
    const fiato = sin(t * 1.5) * k;
    attore(c, { x, y: terra - salto * h * 0.07, k: l, t, cuffie: primo, siede: k, sx: 1 + 0.06 * (0.5 - salto) * vivo + 0.008 * fiato, sy: 1 - 0.07 * (0.5 - salto) * vivo + 0.014 * fiato, capo: 0.17 * balla * vivo, volto: 0.5 * balla * vivo, occhi: k > 0.5 ? "chiusi" : "felici", bocca: k > 0.5 ? "sorriso" : "canta", apre: 0.5 + 0.4 * balla, orecchie: [0.1 + 0.35 * balla * vivo, 0.1 - 0.35 * balla * vivo], mani: [[lerp(150 + 30 * balla, 250, k), lerp(430 - 90 * balla, 716, k)], [lerp(510 + 30 * balla, 410, k), lerp(430 + 90 * balla, 716, k)]], piedi: [max(0, balla) * 26 * vivo, max(0, -balla) * 26 * vivo] });
    numeri.forEach((e) => { const v = round(lerp(+e.dataset.da, +e.dataset.a, k)); if (e.v !== v) { e.v = v; e.textContent = v; e.closest("li").style.setProperty("--quanto", (v / +e.dataset.su).toFixed(3)); } });
  }
  leva.onclick = () => { meta = 1 - meta; leva.setAttribute("aria-checked", !!meta); el.classList.toggle("calma", !!meta); if (!MOTO || quieta()) { k = meta; disegna(1.2); } else pagina.rifai(); };
  if (!MOTO) { const rifai = () => { misura(); disegna(1.2); }; rifai(); setTimeout(rifai, 1500); addEventListener("resize", rifai); document.addEventListener("stagione", rifai); return; }
  pagina.aggiungi({ el, misura, muovi(u, ms, t) { const dt = min((ms - ultimo) / 1000, 0.05) || 0.016; ultimo = ms; k = lerp(k, meta, 1 - exp(-dt * 6)); if (abs(k - meta) < 0.004) k = meta; disegna(t); return true; } }, el);
}
ricerca(); minimale();
requestAnimationFrame(pagina.misura);
})();
