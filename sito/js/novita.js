/* Le scene delle funzioni nuove: il testo che sale, la cartolina, l'importazione, i servizi, i dispositivi vicini.
   Il motore, i colori e le misure sono di pagina.js; forme e coniglio di forme.js; i brani sono veri: famosi.js, classifiche.js, e La donna è mobile di dati.js.
   La ricerca e l'app minimale stanno in comica.js. L'etichetta «In arrivo» si spegne da config.js. Senza movimento ogni scena mostra il suo momento finale, ferma. */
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

pagina.novita = { spazio, leggi, vesti };
scheda(); cartolina(); importa(); servizi(); dispositivi();
requestAnimationFrame(pagina.misura); document.fonts?.ready.then(() => requestAnimationFrame(pagina.misura));
})();
