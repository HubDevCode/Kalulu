/* Le forme e il coniglio dell'app, portati da src/shapes.rs, src/bunny.rs e src/demo.rs.
   Una forma è un raggio che cambia con l'angolo: per passare dall'una all'altra si mescolano i raggi. */
(() => {
const { PI, sin, cos, abs, hypot, min, max, floor } = Math;
const TAU = PI * 2;
const PUNTI = 180;

const ovale = (a, w, h) => 1 / hypot(cos(a) / w, sin(a) / h);
const biscotto = (lati, fondo) => (a) => 1 - fondo + fondo * cos(lati * a);
const FORME = {
  sole: biscotto(8, 0.085), quattro: biscotto(4, 0.1), sei: biscotto(6, 0.075), sette: biscotto(7, 0.065),
  nove: biscotto(9, 0.05), dodici: biscotto(12, 0.035), dieci: biscotto(10, 0.09),
  trifoglio: (a) => 0.8 + 0.2 * Math.sqrt(abs(cos(4 * a))),
  nuvola: (a) => ovale(a, 1, 0.86) * (0.95 + 0.05 * cos(12 * a)),
  panino: (a) => 0.97 * (abs(cos(a)) ** 5 + abs(sin(a)) ** 5) ** -0.2 * (1 - 0.14 * Math.exp(-((sin(a) / 0.16) ** 2))),
  pentagono: (a) => {
    const p = TAU / 5, m = (((a + PI / 2) % p) + p) % p;
    return 0.35 + 0.65 * cos(p / 2) / cos(m - p / 2);
  },
  pillola: (a) => {
    const t = a - PI / 4, c = abs(cos(t)), s = abs(sin(t)), lato = 0.62 / max(s, 1e-4);
    return lato * c <= 0.38 ? lato : 0.38 * c + Math.sqrt(max(0.62 ** 2 - (0.38 * s) ** 2, 0));
  },
  uovo: (a) => 1 / hypot(cos(a + PI / 4), sin(a + PI / 4) / 0.7),
  cerchio: () => 1,
};
// Le tappe dell'indicatore di caricamento di Material 3.
const CARICA = ["dieci", "nove", "pentagono", "pillola", "sole", "quattro", "uovo"];

/** I raggi di una forma, in pixel se `r` è in pixel. */
const raggi = (f, r = 1, punti = PUNTI) => Float32Array.from({ length: punti }, (_, i) => r * f(i / punti * TAU));

/** I raggi di un rettangolo con gli angoli tondi: `a` e `b` sono le metà dei lati. */
const riquadro = (a, b, tondo) => (t) => {
  const c = max(abs(cos(t)), 1e-6), s = max(abs(sin(t)), 1e-6);
  if (a / c * s <= b - tondo) return a / c;
  if (b / s * c <= a - tondo) return b / s;
  const x = a - tondo, y = b - tondo, d = c * x + s * y;
  return d + Math.sqrt(max(d * d - (x * x + y * y - tondo * tondo), 0));
};

/** Aggiunge al percorso la forma data dai raggi. */
function traccia(p, r, x, y, giro = 0) {
  const n = r.length;
  for (let i = 0; i < n; i++) {
    const a = i / n * TAU + giro, px = x + r[i] * cos(a), py = y + r[i] * sin(a);
    i ? p.lineTo(px, py) : p.moveTo(px, py);
  }
  p.closePath();
}

const poligono = (f, giro = 0, punti = 72) => "polygon(" + Array.from({ length: punti }, (_, i) => {
  const a = i / punti * TAU, r = 50 * f(a);
  return `${(50 + r * cos(a + giro)).toFixed(1)}% ${(50 + r * sin(a + giro)).toFixed(1)}%`;
}).join(",") + ")";

/** L'indicatore di caricamento dopo `ms`: raggi da 0 a 1 e giro. */
function carica(ms) {
  const passo = max(ms / 650, 0), ora = floor(passo), t = min((passo - ora) * 1.35, 1) - 1;
  const m = 1 + 2.2 * t ** 3 + 1.2 * t ** 2;
  const da = FORME[CARICA[ora % 7]], a = FORME[CARICA[(ora + 1) % 7]];
  return { raggi: raggi((x) => da(x) * (1 - m) + a(x) * m), giro: ((ora + m) * PI / 2 + ms / 4666 * TAU) % TAU };
}

/* Il coniglio. */
const ASSE = 330;
const legge = (d) => d.split(/\s+/).map((w) => (isNaN(w) ? w : +w));
const ORECCHIO = legge("M 287 275 L 279 200 Q 252 110 208 89 C 186 79 178 92 179 122 C 181 180 206 240 246 300");
const FASCIA = legge("M 287 275 Q 330 260 373 275");
const ARCO = legge("M 190 312 C 205 225 270 203 330 203 C 390 203 455 225 470 312");
const CUFFIA = legge("M 206 309 L 192 309 Q 163 311 161 342 L 161 376 Q 163 407 192 410 L 208 410");
const CUSCINO = legge("M 198 320 Q 202 304 216 304 Q 232 306 234 318 Q 217 345 213 385 L 214 412 L 198 412 Z");
const VISO = legge("M 246 300 Q 212 345 207 405 C 200 452 226 484 262 497");
const SPALLA = legge("M 238 492 Q 206 522 195 575");
const BOCCA = legge("M 287 442 Q 298 458 313 458 Q 330 456 330 430");
const NASO = legge("M 309 407 Q 330 401 351 407 Q 354 414 346 421 L 330 435 L 314 421 Q 306 414 309 407 Z");
const OCCHIO = legge("M 258 374 Q 279 394 300 374");
const NOTA = legge("M 550 362 L 550 283 Q 556 302 574 309 Q 590 324 573 342");
const PALLINA = legge("M 519 365 C 519 353 531 346 541 349 C 552 352 555 361 551 370 C 547 378 536 382 527 378 C 521 375 519 370 519 365 Z");
// Pezzi solo di questa pagina, per le smorfie.
const LINGUA = legge("M 311 457 L 311 478 Q 312 499 330 499 Q 348 499 349 478 L 349 457");
const RIGA = legge("M 330 462 L 330 480");
const STRIZZA = legge("M 262 360 L 296 376 L 262 392");
const DENTI = legge("M 312 456 L 313 478 L 347 478 L 348 456 M 330 440 L 330 478");

const gira = (x, y, cx, cy, a, k) => {
  const s = sin(a), c = cos(a), dx = (x - cx) * k, dy = (y - cy) * k;
  return [cx + dx * c - dy * s, cy + dx * s + dy * c];
};
function metti(out, forma, dove) {
  for (let i = 0; i < forma.length; i++) {
    if (typeof forma[i] === "string") { out.push(forma[i]); continue; }
    const [x, y] = dove(forma[i], forma[++i]);
    out.push(x.toFixed(1), y.toFixed(1));
  }
}
const palla = (out, x, y, w, h) => out.push(`M ${(x - w).toFixed(1)} ${y.toFixed(1)} A ${w} ${h.toFixed(1)} 0 1 0 ${(x + w).toFixed(1)} ${y.toFixed(1)} A ${w} ${h.toFixed(1)} 0 1 0 ${(x - w).toFixed(1)} ${y.toFixed(1)} Z`);

/** Tratti e parti piene, in un quadrato di 560 unità che parte da 50. `t` in secondi; `cerca` e `forte`
    da 0 a 1; `faccia`: "lingua", "strabico", "stupito", "denti" oppure niente. */
function coniglio(t, cerca = 0, forte = 0, faccia = "") {
  const battito = sin(t * (1.8 + 4.2 * cerca)), q = t % 4.5;
  const scossa = q < 0.5 ? sin(q * 38) * (1 - q * 2) * 0.09 : 0;
  const piega = battito * (0.012 + 0.035 * cerca), su = -abs(battito) * (3 + 8 * cerca) - forte * 10;
  const corpo = (x, y) => gira(x, y + su, ASSE, 560, piega, 1);
  const orecchio = (x, y, lato) => {
    const o = cerca * 0.2 * sin(t * 6 + lato) - forte * 0.08 + (lato > 0 ? scossa : 0) + (faccia === "strabico" ? (lato > 0 ? -0.3 : 0.12) : 0);
    const b = min(max((285 - y) / 200, 0), 1);
    return gira(x, y, 262, 285, o * b, 1 + forte * 0.12 * b);
  };
  const sx = corpo, dx = (x, y) => corpo(2 * ASSE - x, y);
  const linee = [], pieni = [];
  metti(pieni, CUSCINO, sx); metti(pieni, CUSCINO, dx); metti(pieni, NASO, sx);
  metti(linee, ORECCHIO, (x, y) => corpo(...orecchio(x, y, 0)));
  metti(linee, ORECCHIO, (x, y) => { const p = orecchio(x, y, 1.9); return corpo(2 * ASSE - p[0], p[1]); });
  for (const f of [FASCIA, ARCO]) metti(linee, f, sx);
  for (const f of [CUFFIA, VISO]) { metti(linee, f, sx); metti(linee, f, dx); }
  if (faccia === "stupito") { const [x, y] = corpo(330, 462); palla(linee, x, y, 15, 19); }
  else { metti(linee, BOCCA, sx); metti(linee, BOCCA, dx); }
  if (faccia === "lingua") { metti(linee, LINGUA, sx); metti(linee, RIGA, sx); }
  if (faccia === "denti") metti(linee, DENTI, sx);
  if (faccia === "strabico" || faccia === "stupito") {
    for (const c of [276, 384]) {
      const [x, y] = corpo(c, 370), storto = faccia === "strabico" ? (c < 330 ? 11 : -11) : 0;
      palla(linee, x, y, 25, 27);
      palla(pieni, x + storto, y + (storto > 0 ? 6 : storto < 0 ? -6 : 0), 9, 10);
    }
  } else if (faccia === "lingua") {
    metti(linee, STRIZZA, sx);
    const [x, y] = corpo(381, 374); palla(pieni, x, y, 12, 16);
  } else if (faccia === "denti") {
    metti(linee, STRIZZA, sx); metti(linee, STRIZZA, dx);
  } else {
    // Cercando apre gli occhi e si guarda attorno.
    if (cerca > 0.05) for (const c of [279, 381]) { const [x, y] = corpo(c + sin(t * 2.6) * 7 * cerca, 376); palla(pieni, x, y, 9, 13 * cerca); }
    if (cerca < 0.5) { metti(linee, OCCHIO, sx); metti(linee, OCCHIO, dx); }
  }
  metti(linee, SPALLA, (x, y) => [x, y]); metti(linee, SPALLA, (x, y) => [2 * ASSE - x, y]);
  // Una nota da fermo, tre che gli corrono attorno mentre cerca.
  for (let i = 0; i < 3; i++) {
    const g = i ? cerca : 1;
    if (g < 0.05) continue;
    const a = t * 2.4 + i * TAU / 3, casa = 328 - abs(sin(t * 2.2)) * 8 - forte * 46;
    const x0 = 552 + (330 + cos(a) * 292 - 552) * cerca, y0 = casa + (322 + sin(a) * 292 - casa) * cerca;
    const inclina = sin(t * 2.2 + i) * (0.06 + 0.12 * cerca + forte * 0.2);
    const dove = (x, y) => { const p = gira(x, y, 552, 328, inclina, g * (1 - 0.2 * cerca)); return [p[0] + x0 - 552, p[1] + y0 - 328]; };
    metti(linee, NOTA, dove); metti(pieni, PALLINA, dove);
  }
  return [linee.join(" "), pieni.join(" ")];
}

/* La copertina: un sole e delle onde nei colori del brano. */
const rgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
const mescola = (a, b, k) => a.map((v, i) => v + (b[i] - v) * k);
const scritta = (c, a = 1) => `rgba(${c.map(Math.round).join(",")},${a})`;
/** Il colore della copertina a una certa luce, come in demo.rs. */
const luce = (s, l) => s.ombra.map((o, i) => min(max(o + (s.tinta[i] * 1.25 - o) * l, 0), 255));

/** Disegna la scena. `o`: riquadro x y w h; sole sx sy sr; onde a quota `by`, ampie `amp`, lunghe `wl`;
    `s` i colori, `t` i secondi, `soloOnde` lascia stare cielo e sole; `dietro` disegna tra il sole e le onde. */
function scena(c, o, dietro) {
  const { x, y, w, h, sx, sy, sr, by, amp, wl, s, t } = o;
  let g;
  if (!o.soloOnde) {
  g = c.createLinearGradient(0, y, 0, y + h);
  g.addColorStop(0, scritta(luce(s, 0.74))); g.addColorStop(0.62, scritta(luce(s, 0.42))); g.addColorStop(1, scritta(luce(s, 0.3)));
  c.fillStyle = g; c.fillRect(x, y, w, h);
  const alone = sr * 2.3;
  g = c.createRadialGradient(sx, sy, sr * 0.9, sx, sy, alone);
  g.addColorStop(0, scritta(luce(s, 1), 0.38)); g.addColorStop(1, scritta(luce(s, 1), 0));
  c.fillStyle = g; c.fillRect(sx - alone, sy - alone, alone * 2, alone * 2);
  g = c.createRadialGradient(sx, sy, 0, sx, sy, sr);
  const pieno = luce(s, 1);
  g.addColorStop(0, scritta(pieno)); g.addColorStop(0.955, scritta(pieno)); g.addColorStop(1, scritta(pieno, 0));
  c.fillStyle = g; c.beginPath(); c.arc(sx, sy, sr, 0, TAU); c.fill();
  dietro?.();
  }
  const passo = max(w / 72, 4);
  for (let i = 0; i < 4; i++) {
    const base = by + i * amp * 1.5, l = wl * (1 + i * 0.22), va = t * (0.12 + i * 0.09) + i * 1.9;
    g = c.createLinearGradient(0, base - amp, 0, base + (y + h - base) * 0.9);
    g.addColorStop(0, scritta(luce(s, [0.34, 0.22, 0.12, 0.04][i]))); g.addColorStop(1, scritta(luce(s, 0)));
    c.fillStyle = g; c.beginPath(); c.moveTo(x, y + h);
    for (let px = 0; px <= w + passo; px += passo) c.lineTo(x + px, base + amp * (sin(px / l * TAU + va) + 0.35 * sin(px / l * TAU * 2.1 - va * 1.4)));
    c.lineTo(x + w + passo, y + h); c.closePath(); c.fill();
  }
}

/** La scena nelle proporzioni della copertina quadrata, riempiendo un riquadro qualsiasi. */
function inquadra(x, y, w, h, s, t) {
  const l = min(w, h), cx = x + w / 2;
  return { x, y, w, h, s, t, sx: cx + l * 0.12, sy: y + h * 0.36, sr: l * 0.225, by: y + h * 0.6, amp: l * 0.028, wl: l * 0.72 };
}

/** Il coniglio su un canvas: `l` è il lato, `x` `y` il centro. */
function disegnaConiglio(c, x, y, l, colore, ...come) {
  const [linee, pieni] = coniglio(...come);
  c.save();
  c.translate(x - l / 2, y - l / 2); c.scale(l / 560, l / 560); c.translate(-50, -50);
  c.strokeStyle = c.fillStyle = colore; c.lineWidth = 17; c.lineCap = c.lineJoin = "round";
  c.stroke(new Path2D(linee)); c.fill(new Path2D(pieni));
  c.restore();
}

Object.assign(window.K, { PEZZI: { ORECCHIO, ARCO, NASO, OCCHIO, BOCCA, LINGUA, RIGA, STRIZZA }, TAU, FORME, raggi, riquadro, traccia, poligono, carica, coniglio, disegnaConiglio, rgb, mescola, scritta, luce, scena, inquadra });
})();
