/* Le scene delle funzioni nuove: il testo che sale, la cartolina, il canticchio, l'importazione, i servizi, i dispositivi vicini.
   Il motore, i colori e le misure sono di pagina.js; forme e coniglio di forme.js; i brani sono veri: famosi.js, classifiche.js, e La donna è mobile di dati.js.
   L'etichetta «In arrivo» si spegne da config.js. Senza movimento ogni scena mostra il suo momento finale, ferma. */
(() => {
const { K } = window, { pagina, T } = K, { brani, tavole } = pagina;
const { sin, cos, abs, min, max, round, floor, exp, hypot, PI } = Math, TAU = PI * 2;
const $ = (s, da = document) => da.querySelector(s), $$ = (s, da = document) => [...da.querySelectorAll(s)];
const radice = document.documentElement, MOTO = radice.classList.contains("moto");
const stretta = (x, a = 0, b = 1) => min(max(x, a), b), tra = (x, a, b) => stretta((x - a) / (b - a)), dolce = (t) => t * t * (3 - 2 * t), lerp = (a, b, k) => a + (b - a) * k;
const parte = (x, a, b) => dolce(tra(x, a, b)), pieno = (x, a, b, c, d) => parte(x, a, b) * (1 - parte(x, c, d));
const molla = (t) => 1 + 2.2 * (t - 1) ** 3 + 1.2 * (t - 1) ** 2;
const crea = (tag, classe = "", ...figli) => { const e = document.createElement(tag); if (classe) e.className = classe; if (tag === "button") e.type = "button"; e.append(...figli); return e; };
const icona = (nome) => { const s = document.createElementNS("http://www.w3.org/2000/svg", "svg"), u = document.createElementNS("http://www.w3.org/2000/svg", "use"); u.setAttribute("href", "#i-" + nome); s.append(u); s.setAttribute("aria-hidden", "true"); return s; };
const caso = (i) => { const v = sin(i * 71.3 + 9.7) * 43758.5453; return v - floor(v); };
const nome = (k) => brani[k].titolo;
const quieta = () => radice.classList.contains("quiete");
const chiaro = () => (radice.dataset.tema || (matchMedia("(prefers-color-scheme: light)").matches ? "chiaro" : "scuro")) === "chiaro";
const alCambio = (f) => { f(); document.addEventListener("lingua", f); };

/* ---------- Copertine vere ---------- */
const disegni = {};
/** La copertina di riserva, disegnata coi colori del brano: si vede finché quella vera non arriva. */
function disegno(k) {
  if (disegni[k]) return disegni[k];
  const t = document.createElement("canvas"); t.width = t.height = 256; K.scena(t.getContext("2d"), K.inquadra(0, 0, 256, 256, brani[k], 1)); return (disegni[k] = t);
}
/** Una copertina: il nome di un brano, oppure [indirizzo, colore] per quelle di classifiche.js. */
const dove = (k) => (Array.isArray(k) ? `https://is1-ssl.mzstatic.com/image/thumb/${k[0]}/300x300bb.webp` : K.indirizzo(k, 300));
// Si chiedono solo quando la loro scena sta per vedersi.
const vicine = new WeakSet(), foto = new WeakMap();
function mostra(e) { const z = e.closest("[data-nome]"); if (z && vicine.has(z)) e.style.backgroundImage = `url("${dove(foto.get(e))}")`; }
const occhio = new IntersectionObserver((visti) => { for (const v of visti) if (v.isIntersecting) { occhio.unobserve(v.target); vicine.add(v.target); $$(".con-foto", v.target).forEach(mostra); } }, { rootMargin: "120% 0px" });
$$(".atto-scheda, .cartolina, .atto-canticchia, .atto-importa, .servizi, .passaggio").forEach((e) => occhio.observe(e));
const vesti = (e, k) => { foto.set(e, k); e.classList.add("con-foto"); e.style.backgroundImage = ""; e.style.backgroundColor = Array.isArray(k) ? k[1] : K.BRANI[k].tinta; if (e.isConnected) mostra(e); else requestAnimationFrame(() => mostra(e)); return e; };
$$("[data-copertina]").forEach((e) => vesti(e, e.dataset.copertina));
$$("[data-vero]").forEach((e) => { e.textContent = nome(e.dataset.vero); });

/* ---------- Le scene ferme: dove sta la figura, e quale passo si legge ---------- */
function spazio(atto) {
  const f = $(".fermo", atto), h2 = $("h2", f), passi = $(".passi", f), W = f.clientWidth, H = pagina.altezza(), su = pagina.cima();
  passi.style.height = ""; const alta = max(...[...passi.children].map((e) => e.offsetHeight)); passi.style.height = `${alta}px`;
  if (W >= 900) return { W, H, largo: true, cx: W * 0.7, cy: (su + H - 84) / 2, w: W * 0.54, h: H - su - 84 - 48 };
  const a = h2.offsetTop + h2.offsetHeight + 12, b = H - parseFloat(getComputedStyle(passi).bottom) - alta - 10;
  return { W, H, largo: false, cx: W / 2, cy: (a + b) / 2, w: W, h: max(b - a, 150) };
}
/** Ogni passo entra dal basso ed esce verso l'alto; `fasce` dice quando. */
function leggi(passi, fasce, u) {
  passi.forEach((e, i) => { const [a, b, c, d] = fasce[i], o = pieno(u, a, b, c, d); if (e.stato === o) return; e.stato = o; e.style.opacity = o.toFixed(3); e.style.transform = `translate3d(0,${((1 - o) * (u < b ? 40 : -16)).toFixed(1)}px,0)`; });
}

/* ---------- 1. Il testo che sale, gli artisti, lo schermo quadrato ---------- */
function scheda() {
  const atto = $(".atto-scheda"), palco = $(".palco-tel", atto), giro = $(".giratel", atto), fronte = $(".tel-fronte", atto), foglio = $(".tf-foglio", atto), righe = $(".tf-righe", atto), volo = $(".tf-volo", atto), nomi = $(".tel-fronte .tf-nome span", atto), t0 = pagina.tappe.find((x) => x.el === atto);
  const dischi = $$(".tf-disco i", atto), velo = $("i", foglio), testata = $("b", foglio), ritratti = $(".ritratti", atto), passi = $$(".passi li", atto), cerca = $(".tr-cerca", atto), tasti = $(".tr-tasti", atto);
  // Il testo è di una canzone libera; poi parte un brano con tre artisti veri, ognuno con la copertina di un suo disco.
  const CHI = [["Daft Punk", "lucky", "nove"], ["Pharrell Williams", K.DISCHI.girl, "sole"], ["Nile Rodgers", K.DISCHI.chic, "quattro"]];
  let suona = "";
  function metti(k) { if (k === suona) return; suona = t0.ora = k; dischi.forEach((d) => vesti(d, k)); $$(".tf-nome", atto).forEach((n) => { $("b", n).textContent = nome(k); $("span", n).textContent = k === "lucky" ? CHI.map((c) => c[0]).join(", ") : brani[k].artista; }); }
  ritratti.replaceChildren(...CHI.map(([chi, k, f]) => { const l = crea("li", "", crea("span", "", vesti(crea("i"), k)), crea("b", "", chi)); l.style.setProperty("--f", `var(--f-${f})`); return l; }));
  const figure = [...ritratti.children];
  tasti.replaceChildren(...["qwertyuiop", "asdfghjkl", "zxcvbnm"].map((r) => crea("div", "", ...[...r].map((c) => { const e = crea("span", "", c); e.dataset.c = c; return e; }))));
  let parole = [], altre = [], z = null, L = 300, alto = 660, da = 0, a = 0, posti = [], lato = 100, scritto = "";
  alCambio(() => {
    const versi = K.PAROLE.caruso.slice(0, 7).map((r) => r[1]);
    righe.replaceChildren(...versi.map((v) => crea("p", "", v))); altre = [...righe.children]; if (MOTO) altre[3].style.visibility = "hidden";
    parole = versi[3].split(" ").map((v) => crea("span", "", v)); volo.replaceChildren(...parole.flatMap((e) => [e, " "]));
  });
  const FASCE = [[-0.1, 0.25, 1.85, 2.05], [2.05, 2.3, 3.25, 3.45], [3.5, 3.75, 9, 10]];
  const scrivi = (n) => {
    const tutta = nome("dreams").toLowerCase(), s = tutta.slice(0, n); if (s === scritto) return; scritto = s;
    $("b", cerca).textContent = s; cerca.classList.toggle("aperta", !!s); cerca.classList.toggle("piena", s.length > 2);
    $$(".giu", tasti).forEach((e) => e.classList.remove("giu")); if (n < tutta.length) $(`[data-c="${s.at(-1)}"]`, tasti)?.classList.add("giu");
  };
  metti("caruso"); if (!MOTO) { scrivi(4); return; }
  pagina.aggiungi({
    el: $(".fermo", atto),
    misura() {
      z = spazio(atto); L = round(min(330, z.h / 2.2, z.w * 0.62)); alto = L * 2.2; giro.style.setProperty("--l", `${L}px`); giro.style.left = ritratti.style.left = `${z.cx}px`; giro.style.top = ritratti.style.top = `${z.cy}px`;
      palco.style.perspectiveOrigin = `${z.cx}px ${z.cy}px`;
      da = alto * 0.947; a = foglio.offsetTop + righe.offsetTop + altre[3].offsetTop + altre[3].offsetHeight / 2;
      lato = z.largo ? min(176, z.w * 0.23, z.h * 0.25) : stretta(z.h * 0.23, 66, 100); ritratti.style.setProperty("--r", `${lato}px`);
      const x = (z.largo ? min(z.W - z.cx, z.cx - z.W * 0.38) : z.W / 2) - max(lato * 0.62, z.largo ? 0 : 60), y = z.h / 2 - lato * 0.75;
      posti = [[-1, -0.55, 110, -8], [z.largo ? 0.98 : 0.7, -0.2, 60, 6], [-0.86, 0.6, 170, 5]].map(([px, py, pz, r]) => { const v = pz * (z.largo ? 1 : 0.5), k = 1 - v / 1500; return [px * x * k, py * y * k, v, r]; });
    },
    muovi(u, ms, t) {
      const entra = parte(u, -0.95, 0.2), sale = parte(u, 0.45, 1.3) * (1 - parte(u, 1.95, 2.3)), fuori = tra(u, 2.4, 3) * (1 - parte(u, 3.3, 3.55)), volta = parte(u, 3.45, 4.1), ondeggia = sin(t * 0.7) * 2;
      metti(u < 2.12 ? "caruso" : "lucky"); giro.style.transform = `translate3d(0,${(lerp(z.H * 0.5, 0, entra) + sin(t * 0.9) * 4).toFixed(1)}px,${(-sin(volta * PI) * 260 - fuori * 120).toFixed(1)}px) rotateX(${(lerp(58, 5, entra) - sale * 4).toFixed(2)}deg) rotateY(${(lerp(34, -17, entra) + sale * 13 + volta * 192 + ondeggia).toFixed(2)}deg) rotateZ(${lerp(-16, 0, entra).toFixed(2)}deg)`;
      foglio.style.transform = `translate3d(0,${((1 - sale) * alto * 0.755).toFixed(1)}px,0)`; velo.style.opacity = 1 - parte(sale, 0.15, 0.8); testata.style.opacity = suona === "lucky" ? 1 : parte(sale, 0.4, 0.9); /* Il testo è solo di Caruso: sotto l'altro brano la striscia non canta. */ volo.style.visibility = suona === "lucky" ? "hidden" : "";
      altre.forEach((e, i) => { const d = abs(i - 3), k = parte(sale, 0.3 + d * 0.1, 0.65 + d * 0.1); e.style.opacity = (k * 0.42).toFixed(2); e.style.transform = `translate3d(0,${((1 - k) * (i - 3) * L * 0.09).toFixed(1)}px,0)`; });
      volo.style.transform = `translate3d(0,${lerp(da, a, sale).toFixed(1)}px,0) translateY(-50%) scale(${(lerp(0.9, 1.13, sale) + sin(sale * PI) * 0.1).toFixed(3)})`;
      const accese = (t * 1.5) % (parole.length + 3); parole.forEach((e, i) => { const k = stretta(accese - i), o = (0.4 + 0.6 * k).toFixed(2); if (e.stato !== o) { e.stato = o; e.style.opacity = o; } });
      nomi.style.setProperty("--tocco", pieno(u, 2.28, 2.4, 2.5, 2.7).toFixed(2));
      ritratti.style.visibility = fuori ? "" : "hidden";
      if (fuori) figure.forEach((e, i) => {
        const k = molla(tra(fuori, i * 0.08, 0.68 + i * 0.08)), [x, y, zz, r] = posti[i], onda = sin(t * 0.8 + i * 1.9) * 7;
        e.style.transform = `translate3d(${(x * k).toFixed(1)}px,${(lerp(z.h * 0.18, y, k) + onda).toFixed(1)}px,${(zz * k).toFixed(1)}px) rotate(${(r * k + (1 - k) * 160).toFixed(1)}deg) scale(${max(k, 0.01).toFixed(3)})`; e.style.opacity = stretta(k * 3).toFixed(2);
        e.classList.toggle("fatta", k > 0.6);
      });
      dischi.forEach((d) => { d.style.rotate = `${(t * 38 % 360).toFixed(1)}deg`; });
      scrivi(floor(tra(u, 4.2, 4.75) * 6.99)); leggi(passi, FASCE, u); return true;
    },
  }, atto);
}

/* ---------- 2. La cartolina ---------- */
function cartolina() {
  const zona = $(".cartolina"), palco = $(".cart-palco", zona), carta = $(".carta", zona), ombre = $$(".ombra-carta", zona);
  const pezzo = (n) => { const e = crea("div", "pezzo p-" + n); e.tabIndex = 0; e.setAttribute("role", "img"); e.dataset.pezzo = n; return e; };
  const forma = crea("i", "c-forma"), arte = pezzo("arte"), frase = pezzo("frase"), chi = pezzo("nome"), firma = pezzo("firma"), dentro = crea("div", "carta-dentro", forma, arte, frase, chi, firma);
  arte.append(vesti(crea("i", "c-foto"), "caruso"), crea("i", "c-nastro", crea("i"), crea("i"))); firma.innerHTML = '<svg viewBox="4 -52.5 395 55" aria-hidden="true"><use href="#scritta"/></svg>'; carta.append(dentro);
  let stile = "frase", spinte = {};
  const posa = (e) => { const [x, y] = spinte[e.dataset.pezzo] || [0, 0]; e.style.translate = `${x}px ${y}px`; };
  /** Il pezzo si sposta ma resta dentro alla cartolina. */
  function sposta(e, x, y) { const m = carta.offsetWidth, n = carta.offsetHeight; spinte[e.dataset.pezzo] = [stretta(x, -e.offsetLeft, m - e.offsetLeft - e.offsetWidth), stretta(y, -e.offsetTop, n - e.offsetTop - e.offsetHeight)]; posa(e); }
  alCambio(() => {
    const v = K.PAROLE.caruso.slice(0, 2).map((r) => r[1]).join(" ").replace(/,$/, ""); let i = 0;
    frase.replaceChildren(...v.split(" ").flatMap((w) => [crea("span", "voce", ...[...w].map((c) => { const e = crea("span", "", c); e.style.setProperty("--i", i++); return e; })), " "])); frase.style.setProperty("--n", i);
    chi.replaceChildren(crea("b", "", nome("caruso")), crea("span", "", brani.caruso.artista));
    for (const [e, k] of [[arte, "xc.arte"], [frase, null], [chi, null], [firma, "xc.firma"]]) e.setAttribute("aria-label", k ? T(k) : e.textContent);
  });
  for (const e of [arte, frase, chi, firma]) {
    let presa = null;
    e.addEventListener("pointerdown", (ev) => { if (ev.button) return; presa = [ev.clientX, ev.clientY, ...(spinte[e.dataset.pezzo] || [0, 0])]; e.setPointerCapture(ev.pointerId); carta.classList.add("presa"); e.classList.add("preso"); });
    e.addEventListener("pointermove", (ev) => { if (presa) sposta(e, presa[2] + ev.clientX - presa[0], presa[3] + ev.clientY - presa[1]); });
    for (const f of ["pointerup", "pointercancel"]) e.addEventListener(f, () => { presa = null; carta.classList.remove("presa"); e.classList.remove("preso"); });
    e.addEventListener("keydown", (ev) => { const v = { ArrowLeft: [-8, 0], ArrowRight: [8, 0], ArrowUp: [0, -8], ArrowDown: [0, 8] }[ev.key]; if (!v) return; ev.preventDefault(); const [x, y] = spinte[e.dataset.pezzo] || [0, 0]; sposta(e, x + v[0], y + v[1]); });
  }
  const pulisci = () => { spinte = {}; [arte, frase, chi, firma].forEach(posa); };
  function cambia(nuovo) {
    if (nuovo === stile) return; stile = nuovo; const metti = () => { carta.dataset.stile = stile; pulisci(); };
    if (!MOTO || quieta()) return metti();
    dentro.animate([{ transform: "rotateY(0) scale(1)" }, { transform: "rotateY(90deg) scale(.9)" }], { duration: 190, easing: "ease-in" }).onfinish = () => { metti(); dentro.animate([{ transform: "rotateY(-90deg) scale(.9)" }, { transform: "rotateY(0) scale(1)" }], { duration: 480, easing: "cubic-bezier(.34,1.46,.5,1)" }); };
  }
  carta.dataset.stile = stile; carta.dataset.taglio = palco.dataset.taglio = "storia"; carta.dataset.parole = "sale";
  $$("[name=cartolina]", zona).forEach((n) => n.onchange = () => cambia(n.value));
  $$("[name=taglio]", zona).forEach((n) => n.onchange = () => { carta.dataset.taglio = palco.dataset.taglio = n.value; pulisci(); });
  $$("[name=parole]", zona).forEach((n) => n.onchange = () => { carta.dataset.parole = n.value; });
  // Durante il giro della pagina la cartolina prova da sola i suoi stili.
  const prove = [["cartolina", "vinile"], ["taglio", "verticale"], ["parole", "tred"], ["cartolina", "tred"], ["taglio", "storia"], ["cartolina", "cassetta"]]; let fatta = -1;
  pagina.novita.cartolina = (p) => { const i = stretta(floor(p * prove.length), 0, prove.length - 1); if (i === fatta) return; fatta = i; const n = $(`[name=${prove[i][0]}][value=${prove[i][1]}]`, zona); n.checked = true; n.onchange(); };
  if (!MOTO) return;
  let mx = 0, my = 0, x = 0, y = 0, su = 0;
  palco.addEventListener("pointermove", (e) => { if (e.pointerType !== "mouse") return; const r = palco.getBoundingClientRect(); mx = (e.clientX - r.left) / r.width * 2 - 1; my = (e.clientY - r.top) / r.height * 2 - 1; });
  palco.addEventListener("pointerleave", () => { mx = my = 0; });
  pagina.aggiungi({
    el: palco, misura() { su = palco.getBoundingClientRect().top + scrollY; },
    muovi(u, ms, t) {
      // Prendendo un pezzo la cartolina si raddrizza, così il pezzo resta sotto al dito.
      const ferma = carta.classList.contains("presa") ? 0 : 1, entra = 1 - parte(scrollY + innerHeight, su, su + innerHeight * 0.8);
      x = lerp(x, ferma * (mx * 16 + sin(t * 0.6) * 5), 0.09); y = lerp(y, ferma * (-my * 12 + cos(t * 0.5) * 3), 0.09);
      carta.style.transform = `translate3d(0,${(entra * 90).toFixed(1)}px,0) rotateX(${(y + entra * 34).toFixed(2)}deg) rotateY(${(x - entra * 50).toFixed(2)}deg)`;
      ombre.forEach((o, i) => { const v = i ? 1 : -1; o.style.transform = `translate3d(${(v * (1 - entra) * 26 + x * 1.2).toFixed(1)}%,${(6 + i * 2).toFixed(1)}%,${-130 - i * 40}px) rotateY(${(x * 0.6).toFixed(2)}deg) rotateZ(${(v * (1 - entra) * 9).toFixed(2)}deg)`; });
      return true;
    },
  });
}

/* ---------- 3. Canticchia ---------- */
const legge = (d) => d.split(/\s+/).map((w) => (isNaN(w) ? w : +w));
/** Il coniglio investigatore dell'app (src/sleuth.rs): cappello, lente, e le orecchie giù quando non trova niente. */
const investigatore = (() => {
  const P = Object.fromEntries(Object.entries({
    orecchio: "M 287 275 L 279 200 Q 252 110 208 89 C 186 79 178 92 179 122 C 181 180 206 240 246 300", fascia: "M 287 275 Q 330 260 373 275", arco: "M 190 312 C 205 225 270 203 330 203 C 390 203 455 225 470 312",
    cuffia: "M 206 309 L 192 309 Q 163 311 161 342 L 161 376 Q 163 407 192 410 L 208 410", cuscino: "M 198 320 Q 202 304 216 304 Q 232 306 234 318 Q 217 345 213 385 L 214 412 L 198 412 Z", viso: "M 246 300 Q 212 345 207 405 C 200 452 226 484 262 497",
    spalla: "M 238 492 Q 206 522 195 575", naso: "M 309 407 Q 330 401 351 407 Q 354 414 346 421 L 330 435 L 314 421 Q 306 414 309 407 Z", cupola: "M 226 262 C 226 176 280 134 330 134 C 380 134 434 176 434 262 Q 330 226 226 262 Z",
    falda: "M 206 268 Q 330 206 454 268 Q 462 288 440 290 Q 330 250 220 290 Q 198 288 206 268 Z", lembo: "M 242 216 Q 270 176 316 150", fiocco: "M 330 136 Q 292 96 282 120 Q 280 144 330 136", cucitura: "M 330 160 L 330 222",
    labbro: "M 330 432 L 330 446", sorriso: "M 300 452 Q 330 466 360 454", broncio: "M 292 472 Q 330 436 368 472", domanda: "M -26 -30 C -26 -66 28 -66 28 -30 C 28 -6 0 -8 0 18",
  }).map(([k, d]) => [k, legge(d)]));
  const gobba = (t, a, b) => { const p = tra(t, a, b); return 4 * p * (1 - p); }, gira = (x, y, cx, cy, an, k = 1) => { const s = sin(an), c = cos(an), dx = (x - cx) * k, dy = (y - cy) * k; return [cx + dx * c - dy * s, cy + dx * s + dy * c]; };
  return (c, cx, cy, lato, t, tratto, fondo) => {
    const cercando = parte(t, 0.7, 1.2) - parte(t, 4.6, 5.1), triste = parte(t, 5.1, 5.9), lat = sin(max(t - 1, 0) * TAU / 2.6), guarda = lat * (3 - lat * lat) / 2 * cercando, no = sin(max(t - 5.9, 0) * TAU / 2.5) * triste, sospiro = sin(t * TAU / 5) * triste;
    const verso = guarda + 0.85 * no, giu = 12 * triste + 5 * sospiro - 5 * abs(sin(t * 4.8)) * cercando, storto = 0.05 * guarda + 0.035 * no, orecchie = 0.12 * gobba(t, 0.4, 0.62) - triste * (1.5 + 0.05 * sospiro), cade = 1 - stretta(t / 0.42) ** 2;
    const alza = parte(t, 0.55, 1) * (1 - triste), vetro = parte(t, 0.5, 0.85) * (1 - parte(t, 5, 5.45)), occhi = 1 - 0.9 * gobba(t % 2.6, 0.9, 1.06), lx = lerp(478, 330 + 108 * guarda, alza), ly = lerp(530, 372 + 8 * sin(t * 3.1), alza);
    const corpo = (x, y) => gira(x, y + giu, 330, 575, storto), muso = (x, y) => corpo(x + 27 * verso, y + 6 * triste), nuca = (x, y) => corpo(x - 7 * verso, y), specchio = (f) => (x, y) => f(660 - x, y);
    const orecchio = (x, y) => gira(x, y, 262, 285, orecchie * stretta((290 - y) / 200) ** 0.7), cappello = (x, y) => { const p = gira(x, y, 330, 262, 0.5 * cade), q = nuca(p[0] + 14 * verso, p[1]); return [q[0], q[1] - 330 * cade]; };
    const via = (pezzi, dove) => { const p = new Path2D(); for (const f of pezzi) { const [forma, mossa] = f; let i = 0; while (i < forma.length) { const o = forma[i++], v = []; while (typeof forma[i] === "number") v.push(...mossa(forma[i++], forma[i++])); o === "M" ? p.moveTo(...v) : o === "L" ? p.lineTo(...v) : o === "Q" ? p.quadraticCurveTo(...v) : o === "C" ? p.bezierCurveTo(...v) : p.closePath(); } } c[dove](p); };
    const ovale = (x, y, w, h, dove) => { c.beginPath(); c.ellipse(x, y, max(w, 0.1), max(h, 0.1), 0, 0, TAU); c[dove](); };
    c.save(); c.translate(cx - lato / 2, cy - lato / 2); c.scale(lato / 560, lato / 560); c.translate(-50, -50); c.lineWidth = 17; c.lineCap = c.lineJoin = "round"; c.strokeStyle = c.fillStyle = tratto;
    const O = (x, y) => nuca(...orecchio(x, y)), Od = (x, y) => { const p = orecchio(x, y); return nuca(660 - p[0], p[1]); }, fermo = (x, y) => [x, y];
    via([[P.orecchio, O], [P.orecchio, Od], [P.fascia, nuca], [P.arco, nuca], [P.cuffia, nuca], [P.cuffia, specchio(nuca)], [P.viso, nuca], [P.viso, specchio(nuca)], [P.spalla, fermo], [P.spalla, specchio(fermo)], [P.labbro, muso], [P.sorriso.map((v, i) => (typeof v === "number" ? lerp(v, P.broncio[i], triste) : v)), muso]], "stroke");
    for (const s of [-1, 1]) { const su = 10 * (0.5 + 0.5 * s * verso) * (1 - triste); c.beginPath(); c.moveTo(...muso(330 + s * 74, 342 - su + 14 * triste)); c.lineTo(...muso(330 + s * 34, 338 - su - 8 * triste)); c.stroke(); }
    via([[P.cuscino, nuca], [P.cuscino, specchio(nuca)], [P.naso, muso]], "fill"); for (const x of [279, 381]) ovale(...muso(x + 7 * verso, 382 + 7 * triste), 10, (15 - 4 * triste) * occhi, "fill");
    if (t > 0) { c.fillStyle = fondo; via([[P.cupola, cappello], [P.falda, cappello]], "fill"); via([[P.cupola, cappello], [P.falda, cappello], [P.cucitura, cappello], [P.lembo, cappello], [P.lembo, specchio(cappello)], [P.fiocco, cappello], [P.fiocco, specchio(cappello)]], "stroke"); }
    if (vetro > 0.05) {
      const an = 1 - 0.22 * verso, lungo = (d) => [lx + cos(an) * d * vetro, ly + sin(an) * d * vetro], zampa = lungo(146), gomito = [(440 + zampa[0]) / 2 + 34 * vetro, max(566, zampa[1]) + 26 * vetro];
      // Il braccio: due contorni uno sull'altro, quello largo del tratto e quello stretto del fondo.
      for (const [col, w] of [[tratto, 66 * vetro + 17], [fondo, 66 * vetro - 17]]) { c.strokeStyle = col; c.lineWidth = max(w, 1); c.beginPath(); c.moveTo(440, 566); c.quadraticCurveTo(...gomito, ...zampa); c.stroke(); }
      c.strokeStyle = tratto; c.lineWidth = 17; c.fillStyle = fondo; ovale(lx, ly, 66 * vetro, 66 * vetro, "fill"); ovale(lx, ly, 66 * vetro, 66 * vetro, "stroke"); c.beginPath(); c.moveTo(...lungo(74)); c.lineTo(...lungo(116)); c.stroke();
      c.beginPath(); c.arc(lx, ly, 42 * vetro, PI * 1.08, PI * 1.38); c.stroke(); c.fillStyle = tratto; if (alza > 0.5) ovale(lx + 10 * verso, ly + 6, 19 * vetro, 28 * vetro * occhi, "fill");
    }
    for (const s of [-1, 1]) { const g = parte(verso * s, 0.55, 0.95) * (1 - triste); if (g > 0.05) { c.fillStyle = c.strokeStyle = tratto; via([[P.domanda, (x, y) => [330 + s * 232 + x * g, 168 + y * g]]], "stroke"); ovale(330 + s * 232, 168 + 50 * g, 11 * g, 11 * g, "fill"); } }
    c.restore();
  };
})();
function canticchia() {
  const atto = $(".atto-canticchia"), tela = $(".spartito", atto), c = tela.getContext("2d"), pannello = $(".trovato", atto), passi = $$(".passi li", atto), t0 = pagina.tappe.find((x) => x.el === atto);
  const TROVATI = [["takeonme", 92], ["blinding", 71], ["sweet", 64], ["africa", 58]], N = 180;
  let z = null, dpr = 1, scelto = 0, era = 0, cambio = -9, perso = 0, ripreso = -9, adesso = 0, R = 90, rc = 80, yc = 0, tocco = { x: 0, y: 0, v: 0 }, ultimo = 0, orologio = 0, resa = false;
  const ruolo = (n) => tavole[t0.ora || t0.brano][chiaro() ? 1 : 0][K.RUOLI.indexOf(n)];
  t0.ora = "takeonme";
  function scrivi() {
    const [k, quanto] = TROVATI[scelto], prova = crea("button", "tasto tenue piccolo", icona(resa ? "microfono" : "cerca"), crea("span", "", T(resa ? "t.riprova" : "t.niente")));
    prova.onclick = () => { resa = !resa; if (resa) perso = adesso; else ripreso = adesso; scrivi(); $("button.piccolo", pannello).focus({ preventScroll: true }); pagina.misura(); };
    if (resa) return pannello.replaceChildren(crea("p", "t-quale", crea("b", "", T("t.perso")), crea("span", "", T("t.persop"))), prova);
    const altri = TROVATI.map((x, i) => i).filter((i) => i !== scelto).map((i) => {
      const [a, q] = TROVATI[i], b = crea("button", "t-altro", vesti(crea("i"), a), crea("b", "", nome(a)), crea("small", "", `${q}%`)); b.setAttribute("aria-label", `${nome(a)}, ${brani[a].artista}, ${T("t.simile", { n: q })}`);
      b.onclick = () => { era = scelto; scelto = i; cambio = adesso; t0.ora = a; scrivi(); $(".t-altro", pannello).focus({ preventScroll: true }); pagina.rifai(); }; return b;
    });
    pannello.replaceChildren(crea("p", "t-quale", crea("em", "", T("t.simile", { n: quanto })), crea("b", "", nome(k)), crea("span", "", brani[k].artista)), crea("div", "t-altri", crea("small", "", T("t.altri")), crea("div", "", ...altri)), prova);
  }
  alCambio(scrivi);
  /** Il motivo: sale e scende come una voce che canticchia. `s` da 0 a 1. */
  const NOTE = [0, 0.5, 0.25, 0.9, 0.55, -0.1, 0.35, -0.65, -0.3, 0.15, -0.8, -0.35, 0.2, 0];
  const motivo = (s) => { const q = stretta(s) * (NOTE.length - 1), i = min(floor(q), NOTE.length - 2); return lerp(NOTE[i], NOTE[i + 1], dolce(q - i)); };
  function misura() {
    if (MOTO) z = spazio(atto); else { const w = tela.clientWidth; z = { W: w, H: 330, largo: false, cx: w / 2, cy: 165, w, h: 310 }; }
    dpr = min(devicePixelRatio || 1, pagina.fatica() > 1 ? 1 : 1.5); tela.width = round(z.W * dpr); tela.height = round(z.H * dpr);
    R = min(z.w * 0.2, z.h * 0.27, 170);
    const sotto = MOTO ? pannello.offsetHeight + 18 : 0; rc = min((z.h - sotto) / 2.12, z.largo ? 150 : 110); yc = z.cy - (rc * 2 + sotto) / 2 + rc;
    if (MOTO) { pannello.style.left = `${z.cx}px`; pannello.style.top = `${yc + rc + 18}px`; }
  }
  function disegna(u, t) {
    if (u > 0.2) TROVATI.forEach(([k]) => K.figura(k));
    const forte = 0.5 + 0.35 * sin(t * 5.3) * sin(t * 2.1) + 0.15 * sin(t * 11), sente = pieno(u, 0.45, 0.8, 1.75, 2.1), k = tra(u, 1.8, 2.5), svela = parte(u, 2.4, 2.75), quadra = parte(u, 2.55, 2.95), riga = ruolo("on-surface-variant"), primo = ruolo("primary");
    const passo = z.largo ? 24 : 17, sx = z.largo ? z.W * 0.3 : 0, amp = 9 + (16 + 22 * forte) * sente, volte = z.largo ? 2.1 : 1.3;
    c.setTransform(dpr, 0, 0, dpr, 0, 0); c.clearRect(0, 0, z.W, z.H);
    const quota = (x, i) => {
      const q = (x - sx) / (z.W - sx), base = z.cy + (i - 2) * passo * (1 + 0.3 * sin(q * 5 + t * 1.3) * (0.4 + sente)) + sin(q * TAU * volte - t * (0.7 + 1.1 * sente)) * amp + sin(q * TAU * volte * 2.1 - t * 2.2) * amp * 0.35;
      return base + (tocco.y - base) * 0.62 * tocco.v * exp(-(((x - tocco.x) / 95) ** 2)) * exp(-(((tocco.y - base) / 130) ** 2));
    };
    // Lo spartito: cinque righe che sfumano verso il testo.
    const sfuma = c.createLinearGradient(sx, 0, z.W, 0), vela = 1 - 0.55 * parte(u, 2.4, 2.9); for (const [d, a] of [[0, 0], [z.largo ? 0.28 : 0.1, 0.42], [0.9, 0.42], [1, 0]]) sfuma.addColorStop(d, K.scritta(riga, a * vela));
    c.strokeStyle = sfuma; c.lineWidth = 1.6; c.lineJoin = c.lineCap = "round";
    for (let i = 0; i < 5; i++) { c.beginPath(); for (let x = sx; x <= z.W + 12; x += 12) x === sx ? c.moveTo(x, quota(x, i)) : c.lineTo(x, quota(x, i)); c.stroke(); }
    // Le note viaggiano sulle righe, più in fretta quando qualcuno canticchia.
    for (let i = 0; i < 9; i++) {
      const q = ((i / 9 + orologio * 0.05) % 1 + 1) % 1, x = sx + (z.W - sx) * q, y = quota(x, i * 2 % 5), g = passo * 0.42, a = min(tra(q, 0.12, 0.3), 1 - tra(q, 0.88, 0.99)) * (0.35 + 0.4 * sente) * vela;
      c.fillStyle = c.strokeStyle = K.scritta(riga, a); c.save(); c.translate(x, y - sente * abs(sin(t * 4 + i)) * 9); c.rotate(-0.35); c.beginPath(); c.ellipse(0, 0, g, g * 0.74, 0, 0, TAU); c.fill(); c.rotate(0.35); c.lineWidth = 2.4; c.beginPath(); c.moveTo(g * 0.86, -g * 0.2); c.lineTo(g * 0.86, -g * 3.6); c.quadraticCurveTo(g * 1.1, -g * 2.6, g * 2, -g * 2.3); c.stroke(); c.restore();
    }
    // Il motivo: si scrive da sinistra a destra, poi i due capi si cercano e diventa il contorno della copertina.
    const scritto = parte(u, 0.7, 1.7), dritto = lerp(1, 0, k), scossa = resa ? parte(adesso, perso, perso + 0.35) : 1 - parte(adesso, ripreso, ripreso + 0.4);
    const F = K.FORME.nove, Q = K.riquadro(0.94, 0.94, 0.26), raggio = (a) => rc * lerp(lerp(F(a + t * 0.12 * (1 - quadra)), Q(a), quadra), F(a - t * 0.4), scossa);
    const x0 = z.largo ? z.W * 0.42 : 16, x1 = z.W - (z.largo ? 50 : 16), alta = z.largo ? 74 : 46;
    if (scritto > 0 && svela < 1) {
      c.strokeStyle = K.scritta(primo, 1 - svela * 0.999); c.lineWidth = lerp(z.largo ? 7 : 5, 4, k); c.beginPath();
      for (let i = 0; i <= N; i++) {
        const s = i / N; if (s > scritto) break;
        const q = dolce(stretta(k * 1.3 - abs(s - 0.5) * 0.6)), an = PI + s * TAU + (1 - q) * 0.6, r = raggio(PI + s * TAU), px = lerp(lerp(x0, x1, s), z.cx + cos(an) * r, q), py = lerp(quota(lerp(x0, x1, s), 2) - motivo(s) * alta * dritto, yc + sin(an) * r, q); i ? c.lineTo(px, py) : c.moveTo(px, py);
      }
      c.stroke();
    }
    // Il coniglio nella forma che cambia; quando ha capito salta e lascia il posto al motivo.
    const via = parte(u, 1.85, 2.2), salto = sin(tra(u, 1.7, 2.1) * PI), m = K.carica(t * 1000 * (0.45 + 0.35 * sente)), qui = R * (1 - via) * (1 + 0.05 * sente * forte);
    if (qui > R * 0.06) {
      for (let i = 1; i < 4 && sente; i++) { const g = (t * 0.55 + i / 3) % 1; c.strokeStyle = K.scritta(primo, (1 - g) * 0.4 * sente * (1 - via)); c.lineWidth = 2; c.beginPath(); K.traccia(c, m.raggi.map((v) => v * qui * (1.12 + g * 0.8)), z.cx, z.cy, m.giro); c.stroke(); }
      c.fillStyle = K.scritta(primo); c.beginPath(); K.traccia(c, m.raggi.map((v) => v * qui * 1.12), z.cx, z.cy - salto * R * 0.5, m.giro); c.fill();
      K.disegnaConiglio(c, z.cx, z.cy - salto * R * 0.75, qui * 1.5, K.scritta(ruolo("on-primary")), t, sente * (1 - via) * 0.75, forte * sente, u > 1.72 ? "lingua" : "");
    }
    if (svela > 0) {
      const cresce = 0.86 + 0.14 * molla(tra(u, 2.4, 2.8)), p = new Path2D(), n = 120; for (let i = 0; i < n; i++) { const a = i / n * TAU, r = raggio(a) * cresce, x = z.cx + cos(a) * r, y = yc + sin(a) * r; i ? p.lineTo(x, y) : p.moveTo(x, y); } p.closePath();
      c.save(); c.globalAlpha = svela; c.clip(p);
      const lato = rc * 2.3, copre = (k2) => c.drawImage(K.figura(k2) || disegno(k2), z.cx - lato / 2, yc - lato / 2, lato, lato), q = parte(adesso, cambio, cambio + 0.45);
      if (q < 1) { copre(TROVATI[era][0]); c.beginPath(); c.arc(z.cx, yc + rc * (1 - q), q * rc * 2.8, 0, TAU); c.clip(); } copre(TROVATI[scelto][0]);
      if (scossa > 0) { c.globalAlpha = scossa; c.fillStyle = K.scritta(primo); c.fillRect(z.cx - lato, yc - lato, lato * 2, lato * 2); }
      c.restore();
      if (scossa > 0.5) investigatore(c, z.cx, yc + rc * 0.1, rc * 1.42, MOTO ? adesso - perso : 2.05, K.scritta(ruolo("on-primary")), K.scritta(primo));
      // Trovato: le note schizzano via.
      const f = tra(u, 2.45, 3); if (f > 0 && f < 1) for (let i = 0; i < 7; i++) { const a = -PI / 2 + (i - 3) * 0.52, d = rc * (1.1 + 1.1 * (1 - (1 - f) ** 3)), x = z.cx + cos(a) * d, y = yc + sin(a) * d, g = rc * 0.09 * (1 - f) + 1; c.fillStyle = c.strokeStyle = K.scritta(primo, 1 - f); c.lineWidth = g * 0.45; c.beginPath(); c.ellipse(x, y, g, g * 0.75, -0.3, 0, TAU); c.fill(); c.beginPath(); c.moveTo(x + g * 0.8, y); c.lineTo(x + g * 0.8, y - g * 3.2); c.stroke(); }
    }
  }
  if (!MOTO) { const rifai = () => { misura(); adesso = perso + 1; disegna(3.6, 1.2); }; rifai(); for (const s of [1500, 4000]) setTimeout(rifai, s); addEventListener("resize", rifai); pannello.addEventListener("click", rifai); document.addEventListener("lingua", rifai); new MutationObserver(rifai).observe(radice, { attributes: true, attributeFilter: ["data-tema", "style"] }); return; }
  const fermo = $(".fermo", atto); for (const f of ["pointermove", "pointerdown"]) fermo.addEventListener(f, (e) => { tocco.x = e.clientX; tocco.y = e.clientY; tocco.v = min(tocco.v + 0.2, 1); }, { passive: true });
  const FASCE = [[-0.1, 0.2, 0.75, 0.95], [0.95, 1.15, 2.2, 2.4], [2.4, 2.65, 9, 10]];
  pagina.aggiungi({
    el: fermo, misura,
    muovi(u, ms, t) {
      const dt = min((ms - ultimo) / 1000, 0.05) || 0.016; ultimo = ms; adesso += dt; tocco.v *= exp(-dt * 1.3); if (!quieta()) orologio += dt * (0.5 + 2.2 * pieno(u, 0.45, 0.8, 1.75, 2.1));
      disegna(u, t); const o = parte(u, 2.65, 3); pannello.style.opacity = o.toFixed(2); pannello.style.transform = `translate(-50%,${((1 - o) * 30).toFixed(1)}px)`; if (pannello.inert !== o < 0.6) pannello.inert = o < 0.6;
      leggi(passi, FASCE, u); return true;
    },
  }, atto);
}

/* ---------- 4. L'importazione ---------- */
function importa() {
  const atto = $(".atto-importa"), fonti = $$(".fonti li", atto), prisma = $(".prisma", atto), palco = $(".prisma-palco", atto), aria = $(".volanti", atto), passi = $$(".passi li", atto), LISTE = [["im.l1", 48, "lucky"], ["im.l2", 64, "africa"], ["im.l3", 48, "miles"]], TUTTE = ["rhapsody", "levitating", "dreams", "billie", "despacito", "sun", "apt", "takeonme", "asitwas", "queen", "feelgood", "badguy", "espresso", "sweet", "rolling", "soldi", "vida", "marley", "beggin", "volare", "alors"];
  const facce = [0, 1, 2].map((i) => { const f = crea("div", "faccia-p"); f.style.setProperty("--n", i); return f; }); prisma.append(...facce);
  let righe = [], numero = null, giusto = 1, aggiunti = false, cerchi = [];
  const riga = (k, a, b, ...coda) => crea("div", "im-riga", k ? vesti(crea("i", "im-foto"), k) : crea("i", "im-foto", icona("cerca")), crea("span", "", crea("b", "", a), crea("small", "", b)), ...coda);
  function scrivi() {
    cerchi = LISTE.map(() => { const s = document.createElementNS("http://www.w3.org/2000/svg", "svg"); s.setAttribute("viewBox", "0 0 24 24"); s.setAttribute("class", "im-giro"); s.innerHTML = '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="9" pathLength="1"/><path d="M8 12.300 11 15.200 16.200 9.200"/>'; return s; });
    righe = LISTE.map(([k, n, foto1], i) => riga(foto1, T(k), T("h.nb", { n }), cerchi[i])); facce[0].replaceChildren(crea("h3", "", T("im.f1")), ...righe);
    numero = crea("strong", "", "153");
    const scelte = [["im.v1", "2:27", K.DISCHI.liveaid], ["im.v2", "5:54", K.DISCHI.opera], ["im.v3", "6:01", K.DISCHI.panic]].map(([a, d, k], i) => { const b = crea("button", "im-riga", vesti(crea("i", "im-foto", icona("spunta")), k), crea("span", "", crea("b", "", nome("rhapsody") + T(a)), crea("small", "", `${i === 2 ? "Panic! At The Disco" : "Queen"} · ${d}`))); b.setAttribute("aria-pressed", i === giusto); b.onclick = () => { giusto = i; [...b.parentElement.children].forEach((x, j) => x.setAttribute("aria-pressed", j === i)); }; return b; });
    facce[1].replaceChildren(crea("p", "im-fatto", numero, crea("span", "", T("im.f2", { n: 160 }))), crea("h4", "", T("im.quale")), crea("small", "im-avevi", T("im.avevi")), crea("div", "im-scelte", ...scelte), crea("h4", "", T("im.nontrovato")), /* Registrata nel 1967 e mai pubblicata: non c'è su nessun servizio. */ riga("", "Carnival of Light", "The Beatles"));
    const lista = crea("div", "im-lista", ...["lucky", "dreams", "despacito", "feelgood"].map((k) => riga(k, nome(k), brani[k].artista))), quanti = crea("small", "", ""), tasto = crea("button", "tasto pieno piccolo", icona("aggiorna"), crea("span"));
    const conta = () => { quanti.textContent = T("h.nb", { n: aggiunti ? 51 : 48 }); $("span", tasto).textContent = T(aggiunti ? "im.fatto" : "im.aggiungi"); $("use", tasto).setAttribute("href", aggiunti ? "#i-spunta" : "#i-aggiorna"); };
    const entra = (subito) => ["espresso", "apt", "flowers"].forEach((k, i) => { const r = riga(k, nome(k), brani[k].artista, crea("em", "", T("im.nuovo"))); r.classList.add("nuova"); r.style.setProperty("--i", subito ? 0 : 2 - i); lista.prepend(r); });
    if (aggiunti) entra(true); conta();
    tasto.onclick = () => { aggiunti = !aggiunti; if (aggiunti) entra(); else $$(".nuova", lista).forEach((e) => e.remove()); conta(); };
    facce[2].replaceChildren(crea("div", "im-testa", vesti(crea("i", "im-foto"), "lucky"), crea("span", "", crea("h3", "", T("im.l1")), quanti)), tasto, lista);
    // Il giro della pagina preme il tasto da solo.
    pagina.novita.aggiungi = (p) => { if (p > 0.9 && !aggiunti) tasto.click(); };
  }
  alCambio(scrivi);
  if (!MOTO) return;
  const volanti = Array.from({ length: 21 }, (_, i) => vesti(crea("i"), TUTTE[i % TUTTE.length])); aria.append(...volanti);
  let z = null, w = 300, h = 400, prof = 80, orbita = [], mete = [], detto = -1;
  const FASCE = [[-0.1, 0.2, 1.8, 2], [2, 2.25, 3.05, 3.25], [3.25, 3.5, 9, 10]];
  pagina.aggiungi({
    el: $(".fermo", atto),
    misura() {
      z = spazio(atto); h = min(z.h, 560); w = min(h * 0.74, z.largo ? 410 : z.W * 0.84); h = min(h, w / 0.68); prof = w * 0.2887;
      palco.style.left = `${z.cx}px`; palco.style.top = `${z.cy}px`; palco.style.setProperty("--w", `${w}px`); palco.style.setProperty("--h", `${h}px`); palco.style.setProperty("--e", `${min(w / 19.5, h / 28.6).toFixed(2)}px`);
      mete = righe.map((r) => { const f = $(".im-foto", r); return [f.offsetLeft + f.offsetWidth / 2 - w / 2, f.offsetTop + f.offsetHeight / 2 - h / 2, f.offsetWidth]; });
      orbita = fonti.map((e, i) => { const an = (i + 0.5) / fonti.length * TAU - PI / 2, rx = (z.largo ? min(z.W - z.cx, z.cx - z.W * 0.38) : z.W / 2) - e.offsetWidth / 2 - (z.largo ? 26 : 8), ry = z.h / 2 - 24; return [cos(an) * rx * (!z.largo && abs(cos(an)) < 0.5 ? 1.35 : 1), sin(an) * ry - (z.largo ? 0 : [0, 0, 0, 0, 0, 32, 26][i] || 0)]; });
    },
    muovi(u, ms, t) {
      const nasce = parte(u, 0.35, 1), va = parte(u, 1.4, 1.85), k = parte(u, 1.95, 2.35) + parte(u, 3.15, 3.55), giraP = (k % 1 ? sin((k % 1) * PI) : 0);
      fonti.forEach((e, i) => { const q = molla(tra(u, -0.45 + i * 0.03, 0.05 + i * 0.03)), [x, y] = orbita[i], g = 1 + va * 0.5; e.style.transform = `translate3d(${(z.cx + x * q * g + sin(t * 0.7 + i) * 4).toFixed(1)}px,${(z.cy + y * q * g + cos(t * 0.8 + i * 2) * 5).toFixed(1)}px,0) translate(-50%,-50%) scale(${(max(q, 0.01) * (1 - va * 0.35)).toFixed(3)})`; e.style.opacity = (stretta(q * 2) * (1 - va)).toFixed(2); });
      prisma.style.transform = `translateZ(${(-prof - giraP * 170 - (1 - nasce) * 420).toFixed(1)}px) rotateX(${(giraP * -7 + (1 - nasce) * 24).toFixed(2)}deg) rotateY(${(-120 * k + (z.largo ? -9 : 0) * (1 - giraP) + sin(t * 0.6) * 1.6).toFixed(2)}deg)`; prisma.style.opacity = nasce.toFixed(2);
      const davanti = round(k); if (davanti !== detto) { detto = davanti; facce.forEach((f, i) => { f.inert = i !== davanti; }); }
      const piene = [0, 0, 0];
      volanti.forEach((e, i) => {
        const s = 0.42 + i * 0.035, q = tra(u, s, s + 0.5), r = i % 3, m = mete[r]; if (q >= 1) piene[r]++;
        if (q <= 0 || q >= 1) { if (e.stato !== "via") { e.stato = "via"; e.style.opacity = 0; } return; } e.stato = "";
        // Parte dal suo servizio, passa vicino a chi guarda e atterra nella sua playlist.
        const [x, y] = orbita[i % orbita.length], d = dolce(q), a = 1 - d, lato = lerp(z.largo ? 74 : 50, m[2], d), cx = x * 0.35 + (caso(i) - 0.5) * 160, cy = y * 0.35 - 90;
        e.style.opacity = min(q * 6, 1).toFixed(2); e.style.transform = `translate3d(${(a * a * x + 2 * a * d * cx + d * d * m[0]).toFixed(1)}px,${(a * a * y + 2 * a * d * cy + d * d * m[1]).toFixed(1)}px,${(sin(q * PI) * (z.largo ? 260 : 70)).toFixed(1)}px) rotateY(${(a * 300).toFixed(0)}deg) rotateZ(${(a * (caso(i + 5) - 0.5) * 120).toFixed(0)}deg) scale(${(lato / 60).toFixed(3)})`;
      });
      righe.forEach((e, i) => { const p = stretta(piene[i] / 7 + parte(u, 1.35, 1.7)); if (e.stato === p) return; e.stato = p; cerchi[i].style.setProperty("--p", p); cerchi[i].classList.toggle("finito", p === 1); e.style.setProperty("--salta", piene[i] % 2); });
      const n = String(round(153 * parte(u, 2.05, 2.75))); if (numero.textContent !== n) numero.textContent = n;
      leggi(passi, FASCE, u); return true;
    },
  }, atto);
}

/* ---------- 5. Più servizi ---------- */
function servizi() {
  const zona = $(".servizi"), lista = $(".tessere", zona), chip = $$("[data-solo]", zona), stato = $("[role=status]", zona);
  // A ogni servizio la sua forma: si capisce da dove arriva una tessera prima di leggere.
  const DATI = { yt: ["YouTube Music", "quadro"], sp: ["Spotify", "cerchio"], ne: ["NetEase Cloud Music", "trifoglio"], qq: ["QQ Music", "nove"] };
  const facciaT = () => crea("div", "t-faccia", crea("span", "", crea("i")), crea("b"), crea("small"), crea("em"));
  const tessere = Array.from({ length: 12 }, (_, i) => { const giro = crea("div", "t-giro", facciaT(), facciaT()), e = crea("li", "", giro); return { e, giro, volte: 0, da: "" }; }); lista.append(...tessere.map((x) => x.e));
  let accesi = [];
  /** Una tessera: il brano al posto `n` nella classifica del servizio `da`. */
  const scritta = (f, da, n) => { const [titolo, artista, ...arte] = K.CLASSIFICHE[da][n]; vesti($("i", f), arte); f.style.setProperty("--f", `var(--f-${DATI[da][1]})`); $("b", f).textContent = titolo; $("small", f).textContent = artista; $("em", f).textContent = DATI[da][0]; f.lang = /[\u4e00-\u9fff]/.test(titolo + artista) ? "zh-Hans" : ""; f.dataset.da = da; };
  /** Che cosa va in ogni posto: i servizi si alternano, ognuno coi suoi brani dal primo in giù. */
  function piano() {
    const quali = accesi.length ? accesi : Object.keys(DATI), colonne = getComputedStyle(lista).gridTemplateColumns.split(" ").length, usati = {};
    return { colonne, posti: tessere.map((_, i) => { const da = quali[(i + (quali.length > 1 && colonne % quali.length === 0 ? floor(i / colonne) : 0)) % quali.length]; return [da, (usati[da] = (usati[da] ?? -1) + 1)]; }) };
  }
  function gira(da = 0) {
    const { colonne, posti } = piano();
    tessere.forEach((x, i) => {
      const [s, n] = posti[i], f = x.giro.children[(x.volte + 1) % 2]; if (s + n === x.da) return; x.da = s + n; scritta(f, s, n); x.volte++;
      x.giro.style.transitionDelay = `${hypot(i % colonne - da, floor(i / colonne)) * 65}ms`; x.giro.style.transform = `rotateY(${x.volte * 180}deg)`;
    });
    chip.forEach((b) => b.setAttribute("aria-pressed", accesi.includes(b.dataset.solo)));
  }
  const accendi = (nuovi, da) => { accesi = nuovi; gira(da); };
  chip.forEach((b, n) => b.onclick = () => { const s = b.dataset.solo; accendi(accesi.includes(s) ? accesi.filter((x) => x !== s) : [...accesi, s], n * 2); stato.textContent = T("se.ora", { s: (accesi.length ? accesi : Object.keys(DATI)).map((x) => DATI[x][0]).join(", ") }); });
  piano().posti.forEach(([s, n], i) => { tessere[i].da = s + n; scritta(tessere[i].giro.children[0], s, n); });
  const PROVE = [["ne"], ["ne", "qq"], ["sp"], []]; let fatta = -1; pagina.novita.servizi = (p) => { const i = stretta(floor(p * 4), 0, 3); if (i !== fatta) { fatta = i; accendi(PROVE[i], i * 2); } };
  if (!MOTO) return;
  let mx = 0, my = 0, x = 0, y = 0, su = 0, alta = 1;
  lista.addEventListener("pointermove", (e) => { if (e.pointerType !== "mouse") return; const r = lista.getBoundingClientRect(); mx = (e.clientX - r.left) / r.width * 2 - 1; my = (e.clientY - r.top) / r.height * 2 - 1; }); lista.addEventListener("pointerleave", () => { mx = my = 0; });
  pagina.aggiungi({
    el: lista, misura() { su = lista.getBoundingClientRect().top + scrollY; alta = lista.offsetHeight; },
    muovi(u, ms, t) {
      const p = tra(scrollY + innerHeight, su, su + min(alta, innerHeight * 0.75)); x = lerp(x, mx * 7, 0.08); y = lerp(y, -my * 6, 0.08);
      tessere.forEach((q, i) => { const k = parte(p, i * 0.045, 0.45 + i * 0.045), g = 1 - k; q.e.style.transform = `perspective(1100px) translate3d(0,${(g * 120 + sin(t * 0.8 + i * 1.3) * 3).toFixed(1)}px,${(-g * 380).toFixed(1)}px) rotateX(${(y + g * 60).toFixed(2)}deg) rotateY(${x.toFixed(2)}deg)`; q.e.style.opacity = k.toFixed(2); });
      return true;
    },
  });
}

/* ---------- 6. Dispositivi vicini ---------- */
function dispositivi() {
  const zona = $(".passaggio"), palco = $(".passa-palco", zona), scenaP = $(".passa-scena", zona), pc = $(".p-pc", zona), tel = $(".p-tel", zona), disco = $(".p-disco", zona), dentro = $("i", disco), anelli = $$(".cerchio-suono", zona), tasto = $("#passa"), D = 120;
  let meta = 0, p = 0, punti = [[0, 0, 60], [1, 1, 60]], preso = null, mx = 0, my = 0, x = 0, y = 0, forma = -1, su = 0, w = 1;
  const scrivi = () => { $("span", tasto).textContent = T(meta ? "di.torna" : "di.passa"); $("use", tasto).setAttribute("href", meta ? "#i-telefono" : "#i-computer"); };
  const vai = (v) => { meta = v; scrivi(); if (!MOTO || quieta()) { p = v; posa(0); } pagina.rifai(); };
  alCambio(scrivi); tasto.onclick = () => vai(meta ? 0 : 1);
  let fatta = 0; pagina.novita.passa = (q) => { const v = q > 0.6 ? 0 : q > 0.15 ? 1 : 0; if (v !== fatta) { fatta = v; vai(v); } };
  const centro = (e) => { let a = 0, b = 0; for (let n = e; n && n !== scenaP; n = n.offsetParent) { a += n.offsetLeft; b += n.offsetTop; } return [a + e.offsetWidth / 2, b + e.offsetHeight / 2, e.offsetWidth]; };
  function misura() { punti = [centro($(".p-posto", tel)), centro($(".p-posto", pc))]; w = scenaP.offsetWidth; su = palco.getBoundingClientRect().top + scrollY; forma = -1; if (!MOTO) posa(0); }
  function posa(t) {
    const [a, b] = punti, arco = sin(p * PI), dx = lerp(a[0], b[0], p), dy = lerp(a[1], b[1], p) - arco * w * 0.13, lato = lerp(a[2], b[2], p) * (1 + arco * 0.55);
    disco.style.transform = `translate3d(${dx.toFixed(1)}px,${dy.toFixed(1)}px,${(24 + arco * 190).toFixed(1)}px) translate(-50%,-50%) rotateY(${(arco * 50 - 10).toFixed(1)}deg) scale(${(lato / D).toFixed(3)})`;
    // Quadrata sul telefono, fiore in volo, disco sul computer.
    const f = round(p * 60) / 60; if (f !== forma) { forma = f; const Q = K.riquadro(0.98, 0.98, 0.3), S = K.FORME.sole; dentro.style.clipPath = K.poligono((g) => (f < 0.5 ? lerp(Q(g), S(g), dolce(f * 2)) : lerp(S(g), 1, dolce(f * 2 - 1)))); disco.style.setProperty("--foro", tra(p, 0.8, 1).toFixed(2)); }
    dentro.style.rotate = `${(p > 0.02 ? t * 40 * p % 360 : 0).toFixed(1)}deg`;
    const sul = p > 0.5; pc.classList.toggle("acceso", p > 0.92); tel.classList.toggle("acceso", p < 0.08);
    anelli.forEach((e, i) => { const g = MOTO ? (t * 0.45 + i / 3) % 1 : (i + 1) / 4, c = sul ? b : a, ferma = 1 - tra(arco, 0, 0.2); e.style.transform = `translate3d(${c[0].toFixed(1)}px,${c[1].toFixed(1)}px,10px) translate(-50%,-50%) scale(${(lerp(c[2] * 1.05, c[2] * 2.3, g) / 200).toFixed(3)})`; e.style.opacity = ((1 - g) * 0.55 * ferma).toFixed(2); });
  }
  // Il disco si trascina da uno all'altro: lasciandolo a metà va dal più vicino.
  disco.addEventListener("pointerdown", (e) => { if (e.button) return; preso = [e.clientX, p]; disco.setPointerCapture(e.pointerId); disco.classList.add("preso"); });
  disco.addEventListener("pointermove", (e) => { if (!preso) return; p = stretta(preso[1] + (e.clientX - preso[0]) / max(abs(punti[1][0] - punti[0][0]), 60)); if (!MOTO) posa(0); else pagina.rifai(); });
  for (const f of ["pointerup", "pointercancel"]) disco.addEventListener(f, (e) => { if (!preso) return; const fermo = abs(e.clientX - preso[0]) < 5; preso = null; disco.classList.remove("preso"); vai(f === "pointerup" && fermo ? 1 - meta : +(p > 0.5)); });
  if (!MOTO) { misura(); addEventListener("resize", misura); addEventListener("load", misura); return; }
  palco.addEventListener("pointermove", (e) => { if (e.pointerType !== "mouse") return; const r = palco.getBoundingClientRect(); mx = (e.clientX - r.left) / r.width * 2 - 1; my = (e.clientY - r.top) / r.height * 2 - 1; }); palco.addEventListener("pointerleave", () => { mx = my = 0; });
  let era = 0;
  pagina.aggiungi({
    el: palco, misura,
    muovi(u, ms, t) {
      const dt = min((ms - era) / 1000, 0.05) || 0.016; era = ms; if (!preso) { p = lerp(p, meta, 1 - exp(-dt * 3.4)); if (abs(p - meta) < 0.002) p = meta; }
      const entra = 1 - parte(scrollY + innerHeight, su, su + innerHeight * 0.75); x = lerp(x, preso ? 0 : mx * 9, 0.08); y = lerp(y, preso ? 0 : -my * 6, 0.08);
      scenaP.style.transform = `translate3d(0,${(entra * 70).toFixed(1)}px,0) rotateX(${(8 + y + entra * 30).toFixed(2)}deg) rotateY(${(x - 6 + sin(t * 0.5) * 2).toFixed(2)}deg)`; posa(t); return true;
    },
  });
}

pagina.novita = {};
scheda(); cartolina(); canticchia(); importa(); servizi(); dispositivi();
requestAnimationFrame(pagina.misura); document.fonts?.ready.then(() => requestAnimationFrame(pagina.misura));
})();
