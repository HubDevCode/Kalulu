/* La pagina è un disco: la cassa da cui si tira fuori, i Canvas veri, il disco che si gira, lo scaffale, il retro della copertina.
   Quale brano sta dove lo dice famosi.js; il motore e i colori sono di pagina.js, il suono di prova.js. */
(() => {
const { K } = window, { pagina, T } = K, { brani, minuti } = pagina;
const { sin, cos, abs, min, max, round, floor, PI } = Math;
const $ = (s, da = document) => da.querySelector(s), $$ = (s, da = document) => [...da.querySelectorAll(s)];
const MOTO = document.documentElement.classList.contains("moto");
const stretta = (x, a = 0, b = 1) => min(max(x, a), b), tra = (x, a, b) => stretta((x - a) / (b - a)), dolce = (t) => t * t * (3 - 2 * t), lerp = (a, b, k) => a + (b - a) * k;
const crea = (tag, classe = "", ...figli) => { const e = document.createElement(tag); e.className = classe; if (tag === "button") e.type = "button"; e.append(...figli); return e; };
const icona = (nome) => { const s = document.createElementNS("http://www.w3.org/2000/svg", "svg"), u = document.createElementNS("http://www.w3.org/2000/svg", "use"); u.setAttribute("href", "#i-" + nome); s.append(u); s.setAttribute("aria-hidden", "true"); return s; };
const suonaNome = (k) => T("j.suona", { b: brani[k].titolo, a: brani[k].artista });
const caso = (i) => { const v = sin(i * 91.7 + 3.1) * 43758.5453; return v - floor(v); };
/** Un pulsante che fa sentire un brano; ogni pulsante con data-suona si aggiorna da solo in segna(). */
function tasto(k, classe, ...figli) { const b = crea("button", classe, ...figli); b.dataset.suona = k; b.setAttribute("aria-label", suonaNome(k)); return b; }

/** Copia un fotogramma solo quando il filmato ne ha uno nuovo. */
function copia(x, c, v, w, h) { if (x.di === v && x.ora === v.currentTime) return; x.di = v; x.ora = v.currentTime; K.copri(c, v, 0, 0, w, h, 1.004); }

/* ---------- Copertine, titoli e pulsanti sparsi nella pagina ---------- */
function posti() {
  for (const e of $$("[data-posto]")) { const k = K.posto(e.dataset.posto); if (e.dataset.messo !== k) { e.dataset.messo = k; e.replaceChildren(K.arte(k, +e.dataset.lato || 300)); } }
  for (const e of $$("[data-titolo]")) e.textContent = brani[K.posto(e.dataset.titolo)].titolo;
  for (const e of $$("[data-artista]")) e.textContent = brani[K.posto(e.dataset.artista)].artista;
}
document.addEventListener("click", (e) => { const b = e.target.closest("[data-suona]"); if (b && !b.closest(".cassa")) K.ascolto.suona(K.posto(b.dataset.suona)); });
function segna() {
  for (const b of $$("[data-suona]")) {
    const qui = K.ascolto.va && K.ascolto.brano === K.posto(b.dataset.suona); if (b.classList.contains("suona") === qui) continue;
    b.classList.toggle("suona", qui); $("use", b)?.setAttribute("href", qui ? "#i-pausa" : "#i-play");
  }
}
document.addEventListener("ascolto", () => requestAnimationFrame(segna));

/* ---------- Il titolo di ogni sezione: lato, numero e brano, come sull'etichetta ---------- */
const LATI = [["a", "dentro"], ["a", "filmati"], ["a", "testi"], ["a", "scheda"], ["a", "condividi"], ["a", "dj"], ["a", "canticchia"], ["b", "librerie"], ["b", "importa"], ["b", "servizi"], ["b", "dispositivi"], ["b", "minimale"], ["b", "resto"], ["b", "tuo"], ["b", "dati"], ["b", "domande"], ["b", "scarica"]];
const DOVE = { dentro: "#dentro", filmati: "#filmati", testi: "#testi", scheda: "#scheda", condividi: "#condividi", dj: "#dj", canticchia: "#canticchia", librerie: "#librerie", importa: "#importa", servizi: "#servizi", dispositivi: "#dispositivi", minimale: "#minimale", resto: "#resto", tuo: "#tuo", dati: "#dati", domande: "#domande", scarica: "#scarica" };
const branoDi = (nome) => ({ scheda: "lucky", condividi: "caruso", canticchia: "takeonme", importa: "rhapsody", servizi: "vida", dispositivi: "flowers", minimale: "volare", dj: "billie", tuo: "vida", scarica: "luci", filmati: K.posto("filmati")[0] }[nome] || K.posto(nome));
const numero = (nome) => { const [l] = LATI.find((x) => x[1] === nome), n = LATI.filter((x) => x[0] === l).findIndex((x) => x[1] === nome) + 1; return l.toUpperCase() + n; };
/** Sopra al titolo delle sezioni ferme: il brano che le colora, da far partire. */
function solchi() {
  $$(".solco").forEach((e) => e.remove());
  for (const nome of ["librerie", "resto", "dati", "domande"]) {
    const k = branoDi(nome), h = $(`${DOVE[nome]} h2`);
    h.before(tasto(k, "solco solo-js", crea("b", "", numero(nome)), K.arte(k, 120), crea("span", "", `${brani[k].titolo}, ${brani[k].artista}`), icona("play")));
  }
}

/* ---------- La cassa dei dischi ---------- */
function cassa() {
  const el = $(".cassa"), fermo = $(".atto-copertina .fermo"), t0 = pagina.tappe[0];
  let dischi = [], ora = 0, w = 1, h = 1, lato = 200, cx = 0, cy = 0, toccata = false, prossimo = 0, giri = 0, stretto = false;
  const legno = crea("span", "legno"); legno.innerHTML = '<svg viewBox="4 -52.5 395 55" aria-hidden="true"><use href="#scritta"/></svg>';
  const conta = crea("p", "cassa-conta"), indietro = crea("button", "tondo", icona("indietro")), avanti = crea("button", "tondo", icona("avanti")), suona = crea("button", "tasto pieno piccolo", icona("play"), crea("span")), barra = crea("div", "cassa-barra", indietro, conta, avanti, suona);
  function riempi() {
    const nomi = K.posto("cassa"); ora = 0; giri = 0;
    dischi = nomi.map((k, i) => {
      const e = crea("button", "copertina", K.arte(k, 600, i < 4)), film = crea("canvas", "copertina-film"); film.width = film.height = 360; e.append(film);
      e.setAttribute("aria-label", suonaNome(k)); e.dataset.suona = k;
      e.onclick = () => { toccata = true; if (i === ora) K.ascolto.suona(k); else scegli(i); };
      return { k, e, film, foto: e.firstChild, c: film.getContext("2d"), p: i, v: 0 };
    });
    el.replaceChildren(...dischi.map((d) => d.e).reverse(), legno, barra); scegli(0);
  }
  function scegli(i) {
    ora = (i + dischi.length) % dischi.length; const { k } = dischi[ora], b = brani[k];
    t0.disco = k; prossimo = performance.now() + 5200;
    conta.replaceChildren(crea("b", "", b.titolo), crea("span", "", `${b.artista}, ${b.anno}`)); suona.dataset.suona = k; suona.setAttribute("aria-label", suonaNome(k)); $("span", suona).textContent = T("te6");
    dischi.forEach((d, n) => { d.e.tabIndex = n === ora ? 0 : -1; });
    segna(); pagina.rifai();
  }
  indietro.onclick = () => { toccata = true; scegli(ora - 1); }; avanti.onclick = () => { toccata = true; scegli(ora + 1); };
  suona.onclick = () => { toccata = true; K.ascolto.suona(dischi[ora].k); };
  el.addEventListener("keydown", (e) => { const v = { ArrowLeft: -1, ArrowRight: 1 }[e.key]; if (v) { e.preventDefault(); toccata = true; scegli(ora + v); if (document.activeElement.classList.contains("copertina")) dischi[ora].e.focus({ preventScroll: true }); } });
  // Col dito si sfogliano trascinando di lato.
  let presa = null;
  el.addEventListener("pointerdown", (e) => { presa = [e.clientX, ora]; });
  el.addEventListener("pointermove", (e) => { if (!presa || !e.buttons) return; const n = presa[1] - round((e.clientX - presa[0]) / 70); if (n !== ora && abs(e.clientX - presa[0]) > 30) { toccata = true; el.classList.add("sfoglia"); scegli(n); } });
  for (const f of ["pointerup", "pointercancel"]) addEventListener(f, () => { presa = null; setTimeout(() => el.classList.remove("sfoglia"), 0); });
  el.addEventListener("click", (e) => { if (el.classList.contains("sfoglia")) { e.stopPropagation(); e.preventDefault(); } }, true);
  function misura() {
    const r = fermo.getBoundingClientRect(); w = r.width; h = pagina.altezza(); stretto = w < 900;
    const c = pagina.casa?.() || { sx: w * 0.72, sy: h * 0.36, sr: h * 0.27 };
    // Sugli schermi stretti la cassa sta sotto ai pulsanti: i dischi a sinistra, i comandi accanto.
    const testo = $(".apertura"); el.classList.toggle("sotto", stretto);
    lato = stretto ? stretta(h * 0.135, 66, 136) : min(h * 0.335, w * 0.21);
    cx = stretto ? parseFloat(getComputedStyle(fermo).paddingLeft) + lato / 2 : w * 0.822; cy = stretto ? testo.offsetTop + testo.offsetHeight - max(parseFloat(getComputedStyle(testo).paddingBottom) - lato * 1.2 - 40, 0) - 22 - lato / 2 : h * 0.585;
    el.style.setProperty("--disco", `${lato.toFixed(0)}px`); el.style.left = `${cx}px`; el.style.top = `${cy}px`;
    barra.style.left = stretto ? "" : `${min(0, w - 14 - cx - barra.offsetWidth / 2)}px`; barra.style.width = stretto ? `${min(w - cx - lato * 1.44 - 16, 300)}px` : "";
  }
  riempi(); document.addEventListener("stagione", () => { riempi(); misura(); }); document.addEventListener("lingua", () => scegli(ora));
  if (!MOTO) { misura(); addEventListener("resize", misura); }
  function posa(u, t, dt) {
    const via = dolce(tra(u, 0.06, 0.62)), n = dischi.length;
    dischi.forEach((d, i) => {
      const dopo = (i - ora + n) % n, meta = dopo === n - 1 ? -1 : dopo; // L'ultimo sfogliato resta sdraiato davanti.
      if (meta - d.p > n / 2) d.p = meta + 1; d.p = MOTO ? lerp(d.p, meta, 1 - Math.exp(-dt * 7)) : meta;
      const p = d.p, su = max(p, 0), giu = stretta(-p);
      const x = su * lato * (stretto ? 0.115 : 0.075) * (1 + su * 0.02), y = -su * lato * (stretto ? 0.03 : 0.088) + giu * lato * 0.62, z = -su * lato * 0.3 + giu * lato * 0.2;
      const lx = (caso(i) - 0.5) * w * 1.5, ly = (caso(i + 40) - 0.6) * h * 1.2;
      const e = d.e.style, o = (p > 6.4 ? stretta(7.4 - p) : 1) * (1 - giu * 0.999);
      e.transform = `translate3d(${(x + lx * via).toFixed(1)}px,${(y + ly * via + sin(t * 0.9 + i) * 2.4 * (MOTO ? 1 : 0)).toFixed(1)}px,${(z + via * 260 * caso(i + 9)).toFixed(1)}px) rotateX(${(-giu * 82 + via * 70 * (caso(i + 3) - 0.5)).toFixed(1)}deg) rotateY(${(-13 + via * 90 * (caso(i + 5) - 0.5)).toFixed(1)}deg) rotateZ(${((caso(i + 7) - 0.5) * 2.4 * (p > 0.5 ? 1 : 0) + via * 60 * (caso(i) - 0.5)).toFixed(1)}deg)`;
      e.opacity = (o * (1 - dolce(tra(u, 0.38, 0.62)))).toFixed(2); e.zIndex = 40 - round(p * 2); e.visibility = o < 0.02 ? "hidden" : ""; const buio = p > 0.3 ? max(1 - p * 0.075, 0.55).toFixed(2) : "";
      // Sul telefono i dischi dietro si scuriscono con la trasparenza sul loro fondo scuro: un filtro per disco costa troppo.
      if (d.buio !== buio) { d.buio = buio; if (stretto) { e.filter = ""; d.foto.style.opacity = buio; } else { d.foto.style.opacity = ""; e.filter = buio && `brightness(${buio})`; } }
    });
    barra.style.opacity = 1 - dolce(tra(u, 0.02, 0.2)); legno.style.opacity = 1 - dolce(tra(u, 0.1, 0.34)); legno.style.transform = `translateY(${(via * h * 0.5).toFixed(1)}px)`; el.inert = u > 0.35;
    if (MOTO) copre(u < 0.2);
  }
  // Dove i dischi hanno già i loro comandi, il player in fondo aspetta.
  const mini = $(".mini"); function copre(si) { mini.classList.toggle("cede", si && stretto); }
  let prima = 0;
  if (!MOTO) { new IntersectionObserver((v) => copre(v.at(-1).isIntersecting || v.at(-1).boundingClientRect.top > 0)).observe(barra); return posa(0, 0, 1); }
  pagina.aggiungi({
    el, misura,
    muovi(u, ms, t) {
      const dt = min((ms - prima) / 1000, 0.05) || 0.016; prima = ms;
      if (document.documentElement.classList.contains("attesa")) { prossimo = ms + 5200; }
      posa(u, t, dt);
      if (!toccata && ms > prossimo && u < 0.05 && giri < dischi.length && !el.matches(":hover")) { giri++; scegli(ora + 1); }
      // La copertina davanti si anima, se ne esiste una versione che si muove.
      const d = dischi[ora]; d.dal ??= ms;
      for (const x of dischi) if (x !== d && x.dal != null) { x.dal = null; x.film.style.opacity = 0; }
      if (u < 0.4 && (toccata || giri < 2) && ms - d.dal > 900) { const v = K.fotogramma(d.k, "mossa"); if (v) { copia(d, d.c, v, 360, 360); d.film.style.opacity = 1; } }
      return u < 0.7;
    },
  }, pagina.tappe[0].el);
}

/* ---------- I Canvas veri ---------- */
function filmatiVeri() {
  const atto = $(".atto-filmati"), fila = $(".fila-filmati"), tappa = pagina.tappe.find((t) => t.el === atto), testa = $(".filmati-testa");
  let carte = [], passo = 300, largo = 200, W = 1, stretto = false;
  function riempi() {
    carte = K.posto("filmati").map((k) => {
      const tela = crea("canvas"), b = tasto(k, "filmato", K.arte(k, 300), tela, crea("span", "filmato-nome", crea("b", "", brani[k].titolo), crea("small", "", brani[k].artista)), crea("i", "filmato-play", icona("play")));
      tela.width = 324; tela.height = 576; return { k, b, tela, c: tela.getContext("2d") };
    });
    fila.replaceChildren(...carte.map((x) => crea("li", "", x.b))); tappa.brano = carte[0].k;
  }
  riempi(); document.addEventListener("stagione", riempi); document.addEventListener("lingua", () => carte.forEach((x) => x.b.setAttribute("aria-label", suonaNome(x.k))));
  if (!MOTO) return;
  // Con la tastiera la pagina scorre fino al filmato scelto.
  fila.addEventListener("focusin", (e) => { const i = carte.findIndex((x) => x.b === e.target); if (i < 0 || !e.target.matches(":focus-visible")) return; fila.scrollLeft = 0; vai(i); });
  /** Il punto della pagina in cui un filmato sta davanti, e viceversa. */
  const dove = (i) => tappa.su + (tappa.h - pagina.altezza()) * (0.12 + 0.8 * i / (carte.length - 1)), quale = (y) => tra(y, dove(0), dove(carte.length - 1)) * (carte.length - 1);
  const vai = (i, come = "smooth") => scrollTo({ top: dove(stretta(i, 0, carte.length - 1)), behavior: come });
  // Si trascinano anche di lato, col dito o col mouse: la fila segue la mano e la pagina scorre con lei. In verticale si scorre come sempre.
  // Lasciandola, la fila si ferma sul filmato più vicino; con un colpo secco va a quello dopo.
  let da = 0;
  K.trascina(fila, { prendi() { da = quale(scrollY); }, muovi(dx) { vai(da - dx / (passo + largo * 0.12), "instant"); }, lascia(v) { vai(round(quale(scrollY) - stretta(v * 0.9, -1.4, 1.4))); } });
  pagina.aggiungi({
    el: $(".fermo", atto),
    misura() { W = innerWidth; stretto = W < 900; const r = carte[0].b.parentElement; largo = r.offsetWidth; passo = largo + (stretto ? 14 : 26);
      // Sul telefono i filmati stanno a metà tra il testo e il player.
      fila.style.setProperty("--meta", stretto ? `${(testa.offsetTop + testa.offsetHeight + pagina.altezza() - 84) / 2}px` : ""); },
    muovi(u, ms, t, a) {
      const p = tra(u, 0.12 * a.fine, 0.92 * a.fine) * (carte.length - 1), entra = 1 - dolce(tra(u, -0.6, 0.15)), vicino = round(p), scelto = K.ascolto.va ? K.ascolto.brano : "";
      const centro = stretto ? W / 2 : W * 0.56; let vivi = 0;
      carte.forEach((x, i) => {
        const d = i - p, m = dolce(stretta(1 - abs(d))), lontano = abs(d) * passo + entra * W * 0.5;
        const px = centro - largo / 2 + d * passo + Math.sign(d) * dolce(stretta(abs(d))) * largo * 0.12 + entra * W * 0.6 * (0.4 + i * 0.1);
        const visibile = px > -largo * 1.3 && px < W + largo * 0.3;
        x.b.parentElement.style.visibility = visibile ? "" : "hidden"; if (!visibile) return;
        x.b.parentElement.style.transform = `translate3d(${px.toFixed(1)}px,${(sin(i * 1.7) * 14 * (1 - m) + abs(d) * 5).toFixed(1)}px,0) scale(${(0.82 + 0.2 * m).toFixed(3)}) rotate(${(stretta(d, -3, 3) * 1.5).toFixed(2)}deg)`;
        x.b.parentElement.style.zIndex = 10 - round(abs(d)); x.b.classList.toggle("davanti", i === vicino);
        if (lontano < passo * (stretto ? 1.1 : 2.2) && vivi < (stretto ? (pagina.fatica() > 1 ? 1 : 2) : 4)) { vivi++; const v = K.fotogramma(x.k, "canvas"); if (v) { copia(x, x.c, v, 324, 576); x.b.classList.add("vivo"); } }
      });
      testa.style.opacity = stretto ? 1 : 1 - dolce(tra(p, 0.5, 1.4)); testa.style.transform = stretto ? "" : `translate3d(${(-tra(p, 0.2, 1.6) * 90).toFixed(1)}px,0,0)`;
      tappa.ora = scelto && carte.some((x) => x.k === scelto && abs(carte.indexOf(x) - p) < 1.2) ? scelto : carte[vicino].k;
      return true;
    },
  }, atto);
}

/* ---------- Il disco si gira ---------- */
function gira() {
  const atto = $(".atto-gira"), disco = $(".girevole", atto), testo = $(".gira-testo", atto), lista = $(".scaletta-lati", atto), [a, b] = $$(".faccia > i", atto), bollini = $$(".bollino", atto);
  function riempi() {
    lista.replaceChildren(...["a", "b"].map((l) => crea("li", "lato-" + l, crea("b", "", T(l === "a" ? "gi.a" : "gi.b")), crea("ol", "", ...LATI.filter((x) => x[0] === l).map(([, nome]) => {
      const k = branoDi(nome), link = crea("a", "", crea("i", "", numero(nome)), crea("span", "", T("n." + nome)), crea("small", "", brani[k].artista ? `${brani[k].titolo}, ${brani[k].artista}` : "Kalulu"));
      link.href = DOVE[nome]; return crea("li", "", link);
    })))));
  }
  riempi(); for (const e of ["lingua", "stagione"]) document.addEventListener(e, riempi);
  if (!MOTO) return;
  const [uno, due] = lista.children;
  pagina.aggiungi({
    el: $(".fermo", atto),
    // Sul telefono il disco sta a metà tra il testo e la scaletta.
    misura() { disco.style.top = innerWidth < 900 ? `${(testo.offsetTop + testo.offsetHeight + lista.offsetTop) / 2}px` : ""; },
    muovi(u, ms, t, x) {
      const p = tra(u, -0.6, x.fine + 0.1), volta = dolce(tra(u, 0.25, x.fine - 0.3));
      const y = lerp(innerHeight * 0.55, 0, dolce(tra(u, -0.8, 0.1)));
      disco.style.transform = `translate3d(0,${y.toFixed(1)}px,${(-sin(volta * PI) * 240).toFixed(1)}px) rotateX(${(lerp(54, 26, dolce(tra(u, -0.6, 0.2))) - sin(volta * PI) * 22).toFixed(2)}deg) rotateZ(${lerp(-14, 12, p).toFixed(2)}deg) rotateY(${(volta * 180).toFixed(2)}deg)`;
      const g = t * 36 % 360; a.style.transform = `rotate(${g}deg)`; b.style.transform = `rotate(${g}deg)`; bollini.forEach((e) => { e.style.transform = `rotate(${g}deg)`; });
      const o = 1 - dolce(tra(volta, 0.3, 0.48)), v = dolce(tra(volta, 0.52, 0.72));
      uno.style.opacity = o; uno.inert = o < 0.5; due.style.opacity = v; due.inert = v < 0.5;
      uno.style.transform = `translate3d(0,${((o - 1) * 40).toFixed(1)}px,0)`; due.style.transform = `translate3d(0,${((1 - v) * 40).toFixed(1)}px,0)`;
      testo.style.opacity = dolce(tra(u, -0.45, 0)); return true;
    },
  }, atto);
}

/* ---------- Lo scaffale: i dischi arrivano da due parti e finiscono in fila ---------- */
function scaffale() {
  const el = $(".scaffale"), lista = $("ul", el), [sp, yt] = $$(".etichetta-lib", el);
  const NOMI = () => { const base = ["levitating", "volare", "billie", "sun", "asitwas", "albachiara", "rhapsody", "alors", "queen", "marley", "soldi", "dreams", "apt", "battisti", "takeonme", "miles", "despacito", "gaetano", "blinding", "carra", "sweet", "piaf", "beggin", "smile"]; return document.documentElement.classList.contains("natale") ? [...["mariah", "brenda", "feliz", "natking", "wham", "dean", "sia", "kelly"].flatMap((k, i) => [k, base[i * 2], base[i * 2 + 1]])] : base; };
  let pezzi = [], colonne = 8;
  function riempi() {
    pezzi = NOMI().map((k, i) => { const da = caso(i + 11) > 0.5 ? "spotify" : "youtube", e = tasto(k, "disco-scaffale " + da, K.arte(k, 300), crea("span", "", crea("b", "", brani[k].titolo), crea("small", "", brani[k].artista))); return { e, da, i }; });
    lista.replaceChildren(...pezzi.map((p) => crea("li", "", p.e)));
  }
  riempi(); document.addEventListener("stagione", () => { riempi(); pagina.misura(); });
  if (!MOTO) return;
  const t0 = { su: 0, h: 1, w: 1, l: 1 };
  pagina.aggiungi({
    el,
    misura() { const r = el.getBoundingClientRect(); Object.assign(t0, { su: r.top + scrollY, h: r.height, w: r.width }); colonne = getComputedStyle(lista).gridTemplateColumns.split(" ").length; t0.l = r.width / colonne; },
    muovi() {
      const p = tra(scrollY + innerHeight, t0.su + innerHeight * 0.12, t0.su + min(t0.h, innerHeight) * 0.95);
      for (const { e, da, i } of pezzi) {
        const k = 1 - dolce(tra(p, (i % 7) * 0.05, 0.66 + (i % 7) * 0.05)), col = i % colonne, meta = da === "spotify" ? t0.w * 0.2 : t0.w * 0.8;
        // Prima di mettersi in fila stanno in due mucchi, uno per servizio.
        const x = (meta - (col + 0.5) * t0.l) + (caso(i) - 0.5) * t0.w * 0.2, y = (caso(i + 60) - 0.5) * t0.h * 0.22 + 50;
        e.parentElement.style.transform = k > 0.001 ? `translate3d(${(x * k).toFixed(1)}px,${(y * k).toFixed(1)}px,0) rotate(${((caso(i + 20) - 0.5) * 50 * k).toFixed(1)}deg)` : "";
      }
      const o = 1 - dolce(tra(p, 0.5, 0.85)); sp.style.opacity = o; yt.style.opacity = o; el.classList.toggle("in-fila", p > 0.92);
      return false;
    },
  });
}

/* ---------- Corona, il visualizer dell'app, grande quanto la pagina ---------- */
function corona() {
  const tela = $(".corona"), c = tela.getContext("2d"), stelle = Array.from({ length: 90 }, (_, i) => [caso(i), caso(i + 200), 0.5 + caso(i + 400) * 1.6]);
  let w = 1, h = 1, d = 1; const alte = new Float32Array(120);
  function disegna(t) {
    const k = K.ascolto.brano, chi = K.ascolto.va ? k : K.posto("resto"), livelli = K.ascolto.livelli(), R = w > 900 ? min(w * 0.17, h * 0.23) : min(w * 0.195, h * 0.2), x = w > 900 ? w * 0.62 : w / 2, y = h * 0.5;
    c.setTransform(d, 0, 0, d, 0, 0); c.fillStyle = "#04050a"; c.fillRect(0, 0, w, h);
    const tinta = brani[chi]?.tinta || [80, 120, 220], alone = c.createRadialGradient(x, y, R * 0.6, x, y, R * 3.6);
    alone.addColorStop(0, K.scritta(K.mescola(tinta, [40, 90, 255], 0.45), 0.42)); alone.addColorStop(1, "rgba(0,0,0,0)"); c.fillStyle = alone; c.fillRect(0, 0, w, h);
    c.fillStyle = "#fff"; for (const [sx, sy, r] of stelle) { c.globalAlpha = 0.25 + 0.35 * abs(sin(t * 0.8 + sx * 40)); c.beginPath(); c.arc(sx * w, sy * h, r, 0, 7); c.fill(); } c.globalAlpha = 1;
    const n = alte.length, largo = 2 * PI * R / n * 0.62; c.lineCap = "round"; c.lineWidth = largo;
    for (let i = 0; i < n; i++) {
      const q = i / n, m = abs(((q * 2 + 0.25) % 1) * 2 - 1), l = livelli ? livelli[floor(m * 34)] : 0.16 + 0.1 * sin(t * 1.4 + q * 25) * sin(t * 0.7 + q * 9);
      alte[i] = lerp(alte[i], l, l > alte[i] ? 0.5 : 0.12);
      const an = q * 2 * PI - PI / 2, r0 = R * 1.12, r1 = r0 + max(alte[i], 0.02) * R * 1.25, co = cos(an), si = sin(an);
      c.strokeStyle = m < 0.34 ? "#f4f8ff" : m < 0.62 ? "#38e0a4" : "#2f7bff";
      c.beginPath(); c.moveTo(x + co * r0, y + si * r0); c.lineTo(x + co * r1, y + si * r1); c.stroke();
      c.fillStyle = "#ffffffb0"; c.beginPath(); c.arc(x + co * (r1 + R * 0.09), y + si * (r1 + R * 0.09), largo * 0.28, 0, 7); c.fill();
    }
    c.save(); c.beginPath(); c.arc(x, y, R * (1 + (livelli?.[1] || 0) * 0.03), 0, 7); c.clip(); c.fillStyle = "#1b2030"; c.fillRect(x - R * 1.1, y - R * 1.1, R * 2.2, R * 2.2);
    const f = brani[chi]?.suono && chi !== "tua" && K.figura(chi); if (f) K.copri(c, f, x - R * 1.04, y - R * 1.04, R * 2.08, R * 2.08); c.restore();
  }
  const misura = () => { const r = tela.getBoundingClientRect(); w = r.width; h = r.height; d = min(devicePixelRatio || 1, w > 1200 || pagina.fatica() > 1 ? 1 : 1.5); tela.width = round(w * d); tela.height = round(h * d); };
  if (!MOTO) { misura(); disegna(1); setTimeout(() => disegna(1), 2500); return; }
  pagina.aggiungi({ el: tela, misura, muovi(u, ms, t) { disegna(t); return true; } });
}

/* ---------- Il retro della copertina: tutti i brani della pagina ---------- */
function retro() {
  const el = $(".tracce");
  const anno = (a, b) => brani[a].anno - brani[b].anno;
  el.replaceChildren(...Object.keys(K.FAMOSI).sort(anno).map((k) => {
    const b = brani[k], l = crea("a", "", crea("b", "", b.titolo), crea("span", "", b.artista)); l.href = b.pagina; l.target = "_blank"; l.rel = "noreferrer"; l.setAttribute("aria-label", T("j.apple", { b: b.titolo, a: b.artista }));
    return crea("li", "", tasto(k, "traccia-play", K.arte(k, 80), icona("play")), l, crea("time", "", String(b.anno)));
  }));
}

posti(); solchi(); cassa(); filmatiVeri(); gira(); scaffale(); corona(); retro(); segna();
document.addEventListener("stagione", () => { posti(); solchi(); segna(); });
document.addEventListener("lingua", () => { posti(); solchi(); retro(); segna(); });
requestAnimationFrame(pagina.misura);
})();
