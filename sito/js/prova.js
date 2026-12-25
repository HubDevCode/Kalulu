/* La home da provare: la stessa disposizione dell'app, coi brani di famosi.js.
   Dei brani famosi suona l'anteprima ufficiale di 30 secondi, dall'indirizzo di Apple; Caruso e Stille Nacht sono interi.
   Usa i colori e il motore di pagina.js e l'analisi del suono di musica.js. */
(() => {
const { K } = window, { Musica, pagina, T, PAROLE } = K, { brani, tavole } = pagina;
const app = document.getElementById("app"), $ = (s, da = app) => da.querySelector(s), $$ = (s, da = app) => [...da.querySelectorAll(s)];
const MOTO = document.documentElement.classList.contains("moto"), STRETTO = matchMedia("(max-width: 899px)");
const festa = () => document.documentElement.classList.contains("natale");
K.festa = festa();
let CODA = [...K.posto("casa")];
const DISCHI = ["mariah", "wham", "brenda", "buble", "natking", "ariana", "helms", "dean", "feliz", "sia", "kelly"];
const UMORI = {
  energia: ["levitating", "takeonme", "beggin", "apt", "carra", "queen"], relax: ["sun", "marley", "miles", "dreams", "piaf"], allena: ["lucky", "billie", "alors", "feelgood", "blinding"], concentra: ["miles", "rhapsody", "vida", "mina"], natale: DISCHI,
  pop: ["levitating", "espresso", "flowers", "asitwas", "apt", "smile"], rock: ["rhapsody", "dreams", "vida", "africa", "beggin", "albachiara"], jazz: ["miles", "natking", "dean"], italiani: ["volare", "mina", "battisti", "carra", "gaetano", "albachiara", "dalla", "soldi", "beggin"], ballare: ["billie", "lucky", "queen", "alors", "despacito", "levitating"], ottanta: ["billie", "takeonme", "africa", "sweet", "wham"],
};
const GENERI = [["Pop", "pop", "#3a62b8", "espresso"], ["Rock", "rock", "#7a4a2a", "dreams"], ["Jazz", "jazz", "#2a4a66", "miles"], [["Dance", "Dance"], "ballare", "#7d3b8f", "lucky"], [["Italian", "Italiana"], "italiani", "#2f7a55", "mina"], [["The Eighties", "Anni Ottanta"], "ottanta", "#a83a3f", "takeonme"]];
// Foto e forma degli artisti: la copertina di un loro disco dentro alla forma, come nell'app.
const ARTISTI = { "Dua Lipa": ["levitating", "quattro"], "Mariah Carey": ["mariah", "sole"], "Mina": ["mina", "dodici"], "Daft Punk": ["lucky", "nove"], "Domenico Modugno": ["volare", "sei"], "Enrico Caruso": ["caruso", "trifoglio"] };
const ALTRI = { "Dua Lipa": ["levitating"], "Daft Punk": ["lucky"] };
// Un lettore per gli indirizzi di Apple e uno per i due file del sito: aprendo la pagina da disco servono permessi diversi.
const audio = new Audio(), vicino = new Audio(); audio.preload = vicino.preload = "none"; audio.crossOrigin = "anonymous";
const qui = (k) => (brani[k].suono || "").startsWith("audio/");
let ora = CODA[0], va = false, foglio = "home", prima = [], cercato = "", umore = "", ultima = 0, riga = -2, tiene = false, mix = false, mescola = false, ripeti = false, regalo = true, indirizzo = "", guasto = false, aspetto = "vinile", foglioAperto = false;
const cuori = new Set(["levitating", "queen", "volare", "mariah"]), storia = [];
const tappa = pagina.tappe.find((t) => t.nome === "prova");
const { minuti } = pagina, inglese = () => document.documentElement.lang !== "it";
/** Il lettore che sta suonando: nell'aspetto Video è il videoclip, col suo audio. */
const lettore = () => (aspetto === "video" && sorgente.dataset.tipo === "video" ? sorgente : qui(ora) ? vicino : audio);
const durata = () => { const d = lettore().duration; return isFinite(d) && d ? d : brani[ora].famoso ? 30 : brani[ora].durata || 90; };
const conta = (n) => T(n === 1 ? "h.nb1" : "h.nb", { n });

/* ---------- Pezzi ---------- */
/** h("button.classe", { attributi }, figli…) */
function h(che, dati = {}, ...figli) {
  const [tag, ...classi] = che.split("."), e = document.createElement(tag || "div"); e.className = classi.join(" ");
  if (tag === "button") e.type = "button";
  for (const [k, v] of Object.entries(dati)) k.startsWith("on") ? (e[k] = v) : k.startsWith("--") ? e.style.setProperty(k, v) : v != null && e.setAttribute(k, v);
  e.append(...figli.filter((f) => f != null)); return e;
}
function icona(nome) { const s = document.createElementNS("http://www.w3.org/2000/svg", "svg"), u = document.createElementNS("http://www.w3.org/2000/svg", "use"); u.setAttribute("href", "#i-" + nome); s.append(u); s.setAttribute("aria-hidden", "true"); return s; }
/** La copertina vera del disco; per il file di chi visita, i colori del nome disegnati al momento. */
function arte(k) {
  if (k === "tua") { const c = document.createElement("canvas"); c.width = c.height = 256; K.scena(c.getContext("2d"), K.inquadra(0, 0, 256, 256, brani.tua, 1)); return c; }
  return K.arte(k, 300);
}
const suonaNome = (k) => T("j.suona", { b: brani[k].titolo, a: brani[k].artista }), tocca = (k) => () => (ora === k ? alterna() : parti(k));
const tessera = (k) => h("button.k-tessera", { "data-brano": k, "aria-label": suonaNome(k), onclick: tocca(k) }, h("span.k-foto", {}, arte(k)), h("b", {}, brani[k].titolo));
const speciale = (tipo, nome, ic, fai) => h("button.k-tessera.k-" + tipo, { onclick: fai, "aria-label": nome }, icona(ic), tipo === "caso" ? null : h("b", {}, nome));
const forma = (nome) => { const [k, f] = ARTISTI[nome]; return h("button.k-tessera.k-artista-t", { onclick: () => apri("artista:" + nome), "--f": `var(--f-${f})` }, h("span.k-foto", {}, arte(k)), h("b", {}, nome)); };
const scheda = (k) => h("button.k-scheda", { "data-brano": k, "aria-label": suonaNome(k), onclick: tocca(k) }, h("span.k-foto", {}, arte(k)), h("b", {}, brani[k].titolo), h("small", {}, brani[k].artista));
const rigaBrano = (k, sotto) => h("button.k-riga", { "data-brano": k, "aria-label": suonaNome(k), onclick: tocca(k) }, h("span.k-foto", {}, arte(k)), h("span.k-scritte", {}, h("b", {}, brani[k].titolo), h("small", {}, sotto || brani[k].artista)), h("time", {}, brani[k].durata ? minuti(brani[k].durata) : ""), h("i.k-livelli", {}, h("i"), h("i"), h("i")));
const rigaLista = (tipo, ic, nome, sotto, dove) => h("button.k-riga", { onclick: () => apri(dove) }, h("span.k-foto.k-" + tipo, {}, icona(ic)), h("span.k-scritte", {}, h("b", {}, nome), h("small", {}, sotto)));
const titolone = (t) => h("h3.k-titolone", {}, t), testata = (t) => h(".k-intesta", {}, h("button.k-tondo", { "aria-label": T("h.indietro"), onclick: indietro }, icona("indietro")), h("h3", {}, t));
const lista = (chi) => h(".k-righe", {}, ...chi.map((k) => rigaBrano(k)));

/* ---------- Pagine ---------- */
const PAGINE = {
  home() {
    const tutti = umore ? UMORI[umore] : CODA, due = STRETTO.matches;
    const dono = regalo && h(".k-dono", {}, h("p", {}, "Kalulu Wrapped"), h("h3", {}, T("h.wrapped")), h("p.k-largo", {}, T("h.wrapped2")), h("button.k-guarda", { onclick: () => apri("ascolti") }, icona("play"), T("h.guarda")),
      ...[[festa() ? "brenda" : "flowers", "panino"], [festa() ? "natking" : "queen", "trifoglio"], [festa() ? "mariah" : "levitating", "sole"]].map(([k, f]) => { const i = K.arte(k, 300); i.style.setProperty("--f", `var(--f-${f})`); return i; }),
      h("button.k-tondo.k-via", { "aria-label": T("h.chiudi"), onclick: () => { regalo = false; disegna(); } }, icona("chiudi")));
    const S = [speciale("cuori", T("h.piaciuti"), "cuore", () => apri("piaciuti")), speciale("giu", T("k.scaricati"), "scarica2", () => apri("scaricati")), speciale("top", T("h.top"), "sale", () => apri("top")), speciale("cache", T("h.cache"), "giro", () => apri("storia")), speciale("su", T("h.caricati"), "nuvola", () => apri("computer"))];
    const caso = speciale("caso", T("h.caso"), "caso", () => { const n = CODA.filter((k) => k !== ora); parti(n[Math.floor(Math.random() * n.length)]); });
    caso.replaceChildren(h("span.k-dado", {}, ...Array.from({ length: 5 }, () => h("i"))));
    const [c, g, t, ca, su] = S, tua = brani.tua && !umore ? [tessera("tua")] : [];
    // Sul computer si riempie per colonne di tre, sul telefono per righe di tre, come nell'app.
    const artisti = Object.keys(ARTISTI).filter((n) => tutti.includes(ARTISTI[n][0])), griglia = [...tutti.slice(0, due ? 3 : 99).map(tessera)];
    if (!due && !umore) artisti.forEach((n, i) => griglia.splice(3 + i * 3, 0, forma(n)));
    const dentro = due ? [c, g, t, ca, su, ...tua, ...griglia.slice(0, tua.length ? 2 : 3), caso] : umore ? griglia : [c, g, caso, t, ca, su, ...tua, ...griglia];
    return [dono, h(".k-umori", {}, ...[...(K.festa ? ["natale"] : []), "energia", "relax", "allena", "concentra"].map((u) => h("button", { "aria-pressed": umore === u, "data-umore": u, onclick: () => { umore = umore === u ? "" : u; disegna(); } }, T("h." + u)))),
      titolone(T(umore === "natale" ? "h.natale2" : "h.rapido")), h(".k-griglia", {}, ...dentro),
      titolone(T("h.italiane")), h(".k-fila", {}, ...UMORI.italiani.map(scheda)),
      titolone(T("h.scelte")), lista(festa() ? ["feliz", "queen", "volare", "sia", "billie", "caruso"] : ["africa", "volare", "sweet", "albachiara", "marley", "caruso"]),
      titolone(T("h.ottanta")), h(".k-fila", {}, ...UMORI.ottanta.concat("queen", "marley").map(scheda))];
  },
  cerca() {
    const i = h("input", { type: "search", placeholder: T("h.cercaqui"), "aria-label": T("h.cercaqui") }), sotto = h("div"); i.value = cercato;
    const trova = () => {
      cercato = i.value; const q = cercato.trim().toLowerCase();
      if (q) { const chi = Object.keys(brani).filter((k) => (brani[k].suono || k === "tua") && `${brani[k].titolo} ${brani[k].artista} ${brani[k].album || ""}`.toLowerCase().includes(q)); sotto.replaceChildren(chi.length ? lista(chi) : h("p.k-vuoto", {}, T("j.niente"))); return segna(); }
      const detto = h("p.k-detto", { "aria-live": "polite" }, T("h.tocca")), tela = h("canvas", { width: 480, height: 480 }), tondo = h("button.k-coniglio", { "aria-label": T("h.tocca") }, tela);
      const c = tela.getContext("2d"), colore = () => getComputedStyle(app).getPropertyValue("--on-primary").trim();
      const muso = (t, forte, faccia, salto) => { c.clearRect(0, 0, 480, 480); K.disegnaConiglio(c, 240, 262 - salto, 330, colore(), t, faccia === undefined ? 1 : 0, forte, faccia || ""); };
      muso(0.8, 0, "", 0);
      tondo.onclick = () => {
        if (tondo.dataset.va) return; tondo.dataset.va = 1; tondo.classList.add("ascolta"); detto.textContent = T("h.sento"); const da = performance.now(), FACCE = ["lingua", "strabico", "stupito", "denti"];
        (function giro(ms) {
          const s = (ms - da) / 1000, fine = s > 2.4; if (!tondo.isConnected) return;
          if (fine && tondo.dataset.va === "1") { tondo.dataset.va = 2; tondo.classList.remove("ascolta"); detto.textContent = va ? T("h.trovato", { b: brani[ora].titolo, a: brani[ora].artista }) : T("h.zitto"); }
          if (MOTO) muso(s, 0.6, fine ? FACCE[Math.floor((s - 2.4) / 0.5) % 4] : undefined, fine ? Math.abs(Math.sin((s - 2.4) * Math.PI * 2)) * 34 : 0);
          if (s < 4.4) requestAnimationFrame(giro); else { delete tondo.dataset.va; muso(0.8, 0, "", 0); }
        })(da);
      };
      sotto.replaceChildren(h(".k-riconosci", {}, detto, tondo), h(".k-generi", {}, h("h4", {}, T("h.generi")), h("div", {}, ...GENERI.map(([n, u, c, k]) => [Array.isArray(n) ? n[inglese() ? 0 : 1] : n, u, c, k]).map(([n, u, c, k]) => h("button", { "--c": c, onclick: () => apri("umore:" + u + ":" + n) }, h("b", {}, n), arte(k))))));
    };
    i.oninput = trova; trova();
    return [h(".k-intesta", {}, h("button.k-tondo", { "aria-label": T("h.indietro"), onclick: indietro }, icona("indietro")), h("label.k-cerca", {}, icona("cerca"), i)), sotto];
  },
  radio: () => [testata(T("k.radio")), h(".k-righe", {}, ...CODA.map((k) => { const r = rigaBrano(k, brani[k].artista); $("b", r).textContent = T("h.radiodi", { b: brani[k].titolo }); r.onclick = () => { imposta("mescola", true); parti(k); }; return r; }))],
  coda() { const i = fila().indexOf(ora), dopo = [...fila().slice(i), ...fila().slice(0, i)]; return [testata(T("k.coda")), h("p.k-sotto-t", {}, T("h.codagiu")), lista(dopo)]; },
  storia: () => [testata(T("k.storia")), lista(storia.length ? [...new Set([...storia].reverse())] : ["queen", "volare", "billie"])],
  scaricati: () => [testata(T("k.scaricati")), lista(CODA.filter((k) => k !== "tua").slice(0, 6))],
  top: () => [testata(T("h.top")), lista(CODA)],
  piaciuti: () => [testata(T("h.piaciuti")), cuori.size ? lista([...cuori]) : h("p.k-vuoto", {}, T("j.nocuori"))],
  libreria: () => [testata(T("k.libreria")), h(".k-righe", {}, rigaLista("cuori", "cuore", T("h.piaciuti"), conta(cuori.size), "piaciuti"), rigaLista("giu", "scarica2", T("k.scaricati"), conta(6), "scaricati"), rigaLista("top", "sale", T("h.top"), conta(CODA.length), "top"), rigaLista("cache", "giro", T("h.cache"), conta(new Set(storia).size || 3), "storia"), rigaLista("su", "nuvola", T("h.caricati"), T("h.metti"), "computer"),
    ...Object.keys(ARTISTI).map((n) => { const r = rigaLista("ar", "cuore", n, T("h.artista"), "artista:" + n), f = $(".k-foto", r); f.replaceChildren(arte(ARTISTI[n][0])); f.style.setProperty("--f", `var(--f-${ARTISTI[n][1]})`); return r; }))],
  cast: () => [testata(T("e6")), h("p.k-vuoto", {}, T("e6p"))],
  computer() {
    const i = h("input", { type: "file", accept: "audio/*" }); i.onchange = () => mia(i.files[0]);
    return [testata(T("k.computer")), h("label.k-carica", {}, i, icona("nuvola"), h("b", {}, T("h.metti")), h("span", {}, T("h.resta")), h("span.k-guarda", {}, icona("piu"), T("h.scegli"))), brani.tua ? lista(["tua"]) : null];
  },
};
for (const f of ["dj", "equalizzatore", "insieme", "podcast", "ascolti"]) PAGINE[f] = () => { const i = new Image(824, f === "dj" ? 1000 : 800); i.className = "k-schermata"; i.src = `img/${document.documentElement.lang === "it" ? "" : "en/"}app-${f}.webp`; i.alt = T(f === "ascolti" ? "x8" : { dj: "x5", equalizzatore: "x6", insieme: "x7", podcast: "x9" }[f]); return [i, h("p.k-vuoto", {}, T("h.pieno"))]; };
function apri(dove) { if (dove !== foglio) prima.push([foglio, $(".k-pagina").scrollTop]); foglio = dove; $(".k-pagina").scrollTop = 0; disegna(); $(".k-pagina").scrollTop = 0; }
function indietro() { const [f, su] = prima.pop() || ["home", 0]; foglio = f; disegna(); $(".k-pagina").scrollTop = su; $(".k-pagina").focus({ preventScroll: true }); }
function disegna() {
  const p = $(".k-pagina"), su = p.scrollTop, a = document.activeElement, fuoco = p.contains(a) && (a.dataset.brano ? `[data-brano="${a.dataset.brano}"]` : a.dataset.umore ? `[data-umore="${a.dataset.umore}"]` : "");
  const [tipo, arg, nome] = foglio.split(":");
  p.replaceChildren(...(tipo === "artista" ? [testata(arg), lista(ALTRI[arg] || Object.keys(brani).filter((k) => brani[k].suono && brani[k].artista === arg))] : tipo === "umore" ? [testata(nome), lista(UMORI[arg])] : PAGINE[tipo]()).filter(Boolean));
  p.scrollTop = su; if (fuoco) $(fuoco, p)?.focus({ preventScroll: true });
  $$("[data-pagina]").forEach((b) => { const qui = b.dataset.pagina === tipo || (b.closest(".k-sotto") && b.dataset.pagina === "libreria" && ["piaciuti", "top", "scaricati", "computer", "artista"].includes(tipo)); qui ? b.setAttribute("aria-current", "page") : b.removeAttribute("aria-current"); });
  segna();
}
app.addEventListener("click", (e) => { const b = e.target.closest("[data-pagina]"); if (b) apri(b.dataset.pagina); });
function segna() { for (const b of $$("[data-brano]")) { b.classList.toggle("suona", b.dataset.brano === ora); b.classList.toggle("va", b.dataset.brano === ora && va); } }

/* ---------- Musica ---------- */
const mescolati = () => [...CODA].sort((a, b) => ((a.charCodeAt(1) * 7 + a.length) % 11) - ((b.charCodeAt(1) * 7 + b.length) % 11));
const fila = () => (mescola ? mescolati() : CODA);
async function parti(k, da = 0) {
  spegniMix(false);
  const cambia = ora !== k || !lettore().src; if (cambia && k !== storia.at(-1)) storia.push(k);
  if (!CODA.includes(k)) CODA.splice(CODA.indexOf(ora) + 1, 0, k);
  ora = k; va = true; guasto = false; riga = -2;
  if (cambia) { audio.pause(); vicino.pause(); (qui(k) ? vicino : audio).src = k === "tua" ? indirizzo : brani[k].suono; }
  mostraOra();
  try {
    const el = lettore(); if (el !== vicino || location.protocol !== "file:") await Musica.collega(el);
    if (el === sorgente) audio.pause(); sorgente.muted = el !== sorgente;
    if (da) await sposta(da);
    await el.play();
  } catch (e) { if (e.name !== "AbortError" && ora === k) { va = false; guasto = true; mostraOra(); } }
}
async function sposta(s) {
  const el = lettore(); if (el.readyState < 1) await new Promise((f) => { el.addEventListener("loadedmetadata", f, { once: true }); el.addEventListener("error", f, { once: true }); el.load(); });
  el.currentTime = s;
}
function pausa() { va = false; audio.pause(); vicino.pause(); if (lettore() === sorgente) sorgente.pause(); mostraOra(); }
const alterna = () => (va ? pausa() : parti(ora));
function salta(verso) { const f = fila(), i = f.indexOf(ora); parti(f[(i + verso + f.length) % f.length]); }
function mia(f) {
  if (!f) return; if (indirizzo) URL.revokeObjectURL(indirizzo);
  indirizzo = URL.createObjectURL(f);
  const nome = f.name.replace(/\.[^.]+$/, "").replace(/_/g, " ").slice(0, 60), pezzi = nome.split(" - ");
  const seme = [...nome].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 7) % K.SEMI.length, tinta = K.rgb(K.SEMI[seme]);
  brani.tua = { titolo: pezzi.slice(1).join(" - ") || nome, artista: pezzi[1] ? pezzi[0] : T("j.tua"), tinta, ombra: tinta.map((v) => v * 0.22) };
  tavole.tua = tavole["s" + seme]; if (!CODA.includes("tua")) CODA.unshift("tua");
  if (ora === "tua") ora = ""; app.dataset.ora = ""; parti("tua"); disegna();
}

/* ---------- Il brano in ascolto ---------- */
const etichetta = (b, k) => { b.dataset.ta = "aria-label:" + k; b.setAttribute("aria-label", T(k)); };
/** La riga cantata, e la traduzione da mettere sotto. */
const testoRiga = (x) => x[1], traduzione = (x) => (inglese() ? x[2] : x[3]);
const paroleOra = () => PAROLE[ora] || [];
const indiceParole = (s) => paroleOra().findLastIndex((x) => x[0] <= s);
function mostraOra() {
  const b = brani[ora]; tappa.ora = ora; document.dispatchEvent(new Event("ascolto")); app.classList.toggle("va", va); testo.classList.toggle("corto", !paroleOra().length);
  if (app.dataset.ora !== ora) {
    app.dataset.ora = ora; $(".k-disco span").replaceChildren(arte(ora)); $(".k-mini").replaceChildren(arte(ora)); disegno = ora === "tua" ? arte("tua") : K.arte(ora, 300, true); disegno.onload = () => { disegnaFilm(performance.now(), true); if (!MOTO) corona(1, null); };
    caricaFilm(); mostraParole();
  }
  const f = fila(), i = f.indexOf(ora), dopo = [...f.slice(i + 1), ...f.slice(0, i)].slice(0, 5);
  if ($(".k-coda").dataset.chi !== dopo.join() + document.documentElement.lang) { $(".k-coda").dataset.chi = dopo.join() + document.documentElement.lang; $(".k-coda").replaceChildren(...dopo.map((k) => rigaBrano(k))); }
  $(".k-titolo").textContent = $(".k-nome b").textContent = b.titolo; $(".k-artista").textContent = $(".k-nome span").textContent = b.artista;
  const p = $("[data-fa=play]"); $("use", p).setAttribute("href", va ? "#i-pausa" : "#i-play"); etichetta(p, va ? "j.pausa" : "j.play");
  const c = $(".k-cuore"); c.setAttribute("aria-pressed", cuori.has(ora)); $("use", c).setAttribute("href", cuori.has(ora) ? "#i-cuore" : "#i-cuore-vuoto");
  document.querySelector(".zitto").hidden = !va && !mix;
  const canta = document.getElementById("canta"), suoi = va && ora === K.posto("testi"), detto = $("span", canta);
  $("use", canta).setAttribute("href", suoi ? "#i-pausa" : "#i-play"); detto.dataset.t = suoi ? "j.pausa" : "te6"; detto.textContent = T(detto.dataset.t);
  if ("mediaSession" in navigator && va) navigator.mediaSession.metadata = new MediaMetadata({ title: b.titolo, artist: b.artista, album: b.album || "" });
  sincronizzaFilm(); segna(); riga = -2; aggiorna(); pagina.sveglia(true);
}
const onda = $(".k-onda svg"), cursore = $(".k-onda i"), punto = $(".k-onda input"), [inizio, fine] = $$(".k-tempo > span"), testo = $(".k-testo"), disco = $(".k-disco"), vis = $(".k-visual"), vc = vis.getContext("2d");
const pellicola = $(".k-film"), pc = pellicola.getContext("2d"), sorgente = $(".k-sorgente"), notaFilm = $(".k-film-nota");
const testiera = $(".k-sheet"), tendina = $(".k-foglio"), corpo = $(".k-sheet-corpo");
{ let d = "M0 8"; for (let x = 0; x < 2400; x += 14) d += `q7 ${x / 14 % 2 ? 6 : -6} 14 0`; $("path", onda).setAttribute("d", d); }
let largo = 1, disegno = arte(ora);
const pronto = () => disegno.tagName === "CANVAS" || (disegno.complete && disegno.naturalWidth); new ResizeObserver(() => { largo = punto.clientWidth || 1; aggiorna(); }).observe(punto);
const STELLE = Array.from({ length: 46 }, (_, i) => [(i * 137.5) % 592, (i * 83.1) % 380, 0.6 + (i % 4) * 0.5]);
/** Corona, il visualizer dell'app: un anello bianco che respira con la musica attorno alla copertina. */
function corona(t, l) {
  vc.globalCompositeOperation = "source-over"; vc.fillStyle = "#07060c"; vc.fillRect(0, 0, 592, 380);
  vc.fillStyle = "#fff"; for (const [x, y, r] of STELLE) { vc.globalAlpha = 0.3 + 0.3 * Math.sin(t * 1.3 + x); vc.beginPath(); vc.arc(x, y, r, 0, 7); vc.fill(); } vc.globalAlpha = 1;
  const colore = getComputedStyle(app).getPropertyValue("--primary").trim();
  for (const [base, forza, c, a] of [[124, 60, colore, 0.35], [118, 42, "#e9a6ff", 0.9], [112, 30, "#fff", 1]]) {
    vc.beginPath(); for (let i = 0; i <= 96; i++) { const q = i / 96, g = Math.abs(((q * 3) % 1) * 2 - 1) * 14, g0 = Math.floor(g), v = l ? l[g0] + (l[g0 + 1] - l[g0]) * (g - g0) : 0.08, r = base + v * forza * (0.85 + 0.15 * Math.sin(q * 44 + t * 3)), an = q * Math.PI * 2 - Math.PI / 2; vc[i ? "lineTo" : "moveTo"](296 + Math.cos(an) * r, 190 + Math.sin(an) * r); }
    vc.fillStyle = c; vc.globalAlpha = a; vc.fill();
  }
  vc.globalAlpha = 1; vc.save(); vc.beginPath(); vc.arc(296, 190, 84, 0, 7); vc.clip(); if (pronto()) vc.drawImage(disegno, 212, 106, 168, 168); vc.restore();
}

/* ---------- Aspetti del player: copertina, vinile, Canvas e video veri ---------- */
const ASPETTI = ["copertina", "vinile", "canvas", "video"];
let filmUltimo = 0;
/** Per l'aspetto scelto prende il filmato vero del brano: Canvas o copertina animata, oppure il videoclip. */
function caricaFilm() {
  const b = brani[ora], tipo = aspetto === "video" ? "video" : aspetto === "canvas" ? (b.canvas ? "canvas" : "mossa") : "", dove = (tipo && b[tipo]) || "";
  if (sorgente.dataset.src !== dove) {
    sorgente.dataset.src = dove; sorgente.dataset.tipo = dove ? tipo : ""; sorgente.muted = tipo !== "video"; sorgente.loop = tipo !== "video";
    if (dove) { sorgente.src = dove; sorgente.load(); } else { sorgente.pause(); sorgente.removeAttribute("src"); sorgente.load(); }
  }
  const nota = !tipo ? "" : dove ? T({ canvas: "f.canvas", mossa: "f.mossa", video: "f.video" }[tipo]) : T(tipo === "video" ? "f.novideo" : "f.nocanvas");
  notaFilm.textContent = nota;
}
function sincronizzaFilm() { if (sorgente.dataset.src && sorgente.dataset.tipo !== "video") { va && MOTO ? sorgente.play().catch(() => {}) : sorgente.pause(); } }
async function impostaAspetto(a) {
  if (!ASPETTI.includes(a)) a = "vinile";
  const prima = lettore(), punto = prima.currentTime || 0;
  aspetto = a; app.dataset.aspect = a; app.classList.toggle("quadrata", a === "copertina");
  $$(".k-aspetti button").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.aspect === a)));
  $(".k-aspetti").style.setProperty("--n", ASPETTI.indexOf(a));
  caricaFilm(); sincronizzaFilm(); disegnaFilm(performance.now(), true);
  // Tra brano e videoclip la musica passa da un lettore all'altro, allo stesso secondo.
  if (va && lettore() !== prima) { prima.pause(); await parti(ora, Math.min(punto, 28)); }
}
/** Il filmato riempie il riquadro: in Canvas respira con la musica, in Video resta pulito. */
function disegnaFilm(t, forza = false) {
  if (aspetto !== "canvas" && aspetto !== "video") return;
  if (t - filmUltimo < 33 && !forza) return;
  filmUltimo = t;
  const w = pellicola.width, h = pellicola.height, filmato = sorgente.dataset.src && sorgente.readyState >= 2 && sorgente.videoWidth, che = filmato ? sorgente : disegno;
  pc.clearRect(0, 0, w, h);
  if (!filmato && !pronto()) return;
  const battito = va && MOTO ? Musica.livelli(24)?.[2] || 0 : 0;
  pc.fillStyle = "#0a090b"; pc.fillRect(0, 0, w, h);
  if (aspetto === "video" && filmato) { const r = Math.min(w / che.videoWidth, h / che.videoHeight); pc.globalAlpha = 0.45; K.copri(pc, che, 0, 0, w, h, 1.2); pc.globalAlpha = 1; pc.drawImage(che, (w - che.videoWidth * r) / 2, (h - che.videoHeight * r) / 2, che.videoWidth * r, che.videoHeight * r); }
  else K.copri(pc, che, 0, 0, w, h, (filmato ? 1 : 1.04) + battito * 0.03);
}
(function giroFilm(ms) {
  if ((aspetto === "canvas" || aspetto === "video") && !document.hidden) {
    if (va || filmUltimo === 0) disegnaFilm(ms);
  }
  requestAnimationFrame(giroFilm);
})(0);

/* ---------- Testi sincronizzati, riga viva e foglio che sale dal basso ---------- */
function mostraParole() {
  const righe = paroleOra();
  corpo.replaceChildren(...(righe.length ? righe.map((x, i) => h("button.k-verso", { "data-i": i, onclick: () => parti(ora, x[0]) },
    h("span.k-verso-tempo", {}, minuti(x[0])), h("span", { lang: ora === "stille" ? "de" : "it" }, testoRiga(x) || "♪", traduzione(x) ? h("small", { lang: document.documentElement.lang }, traduzione(x)) : null)))
    : ora === "tua" ? [h("p.k-vuoto", {}, T("x32"))] : [h("p.k-vuoto", {}, T("x35")), h("button.k-guarda.k-libero", { onclick: () => parti(K.posto("testi")) }, icona("play"), T("x36", { b: brani[K.posto("testi")].titolo }))]));
  riga = -2;
}
function evidenziaParole(r, scorri = false) {
  const figli = corpo.children;
  if (r !== riga) for (let i = 0; i < figli.length; i++) {
    figli[i].classList.toggle("viva", i === r);
    if (i === r && scorri) corpo.scrollTop = Math.max(0, figli[r].offsetTop - corpo.clientHeight / 2 + figli[r].offsetHeight / 2);
  }
  riga = r;
}
function apriParole() {
  foglioAperto = true; tendina.hidden = false; testiera.hidden = false; app.classList.add("con-foglio");
  riga = -2; evidenziaParole(indiceParole(lettore().currentTime || 0), true);
  $(".k-sheet .k-tondo").focus({ preventScroll: true });
}
function chiudiParole() {
  foglioAperto = false; tendina.hidden = true; testiera.hidden = true; app.classList.remove("con-foglio");
  $$(".k-parole").find((b) => b.offsetParent)?.focus({ preventScroll: true });
}
$$(".k-aspetti button").forEach((b) => b.onclick = () => impostaAspetto(b.dataset.aspect));
$$(".k-parole").forEach((b) => b.onclick = apriParole);
$(".k-sheet .k-tondo").onclick = chiudiParole;
tendina.onclick = chiudiParole;
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && foglioAperto) chiudiParole(); });

function aggiorna(t = 0) {
  const s = tiene ? punto.value / 1000 * durata() : lettore().currentTime || 0, d = durata(), p = Math.min(s / d, 1);
  if (!tiene) punto.value = Math.round(p * 1000);
  onda.style.clipPath = `inset(0 calc(100% - ${(p * largo).toFixed(1)}px) 0 0)`; cursore.style.transform = `translate3d(${(p * largo).toFixed(1)}px,0,0)`; punto.parentNode.style.setProperty("--p", `${(p * largo).toFixed(1)}px`);
  $(".k-braccio").style.rotate = `${va || s ? (2 + p * 17).toFixed(2) : -14}deg`;
  const a = minuti(s), b = minuti(d); if (inizio.textContent !== a) { inizio.textContent = a; punto.setAttribute("aria-valuetext", T("j.ora", { a, b })); } if (fine.textContent !== b) fine.textContent = b;
  const r = indiceParole(s), righe = paroleOra();
  if (r !== riga) {
    testo.replaceChildren(...(righe.length ? [r - 1, r, r + 1].map((i) => (righe[i] ? testoRiga(righe[i]) || "♪" : "♪")) : ["", guasto ? T("j.errore") : ora === "tua" ? "♪" : T("j.anteprima"), ""])
      .map((v, i) => h(i === 1 ? "p.viva" : "p", {}, v)));
    evidenziaParole(r, foglioAperto);
  }
  if (t && MOTO) {
    if (va) disco.style.setProperty("--giro", `${(t * 40 % 360).toFixed(1)}deg`);
    if (t - ultima > 0.03 || t < ultima) { ultima = t; if (vis.clientWidth) corona(t, va || mix ? Musica.livelli(24) : null); }
  } else if (!MOTO) corona(1, null);
}
setInterval(() => { if (va) aggiorna(); }, 250);
for (const el of [audio, vicino, sorgente]) el.addEventListener("ended", () => { if (el === lettore()) ripeti ? parti(ora) : salta(1); });
// Se lo ferma il sistema (tasti multimediali, cuffie staccate) la home se ne accorge.
for (const el of [audio, vicino]) el.addEventListener("pause", () => setTimeout(() => { if (va && el === lettore() && el.paused && !el.ended && el.readyState > 2) { va = false; mostraOra(); } }, 400));

function imposta(che, v) { if (che === "mescola") mescola = v; else ripeti = v; $(`[data-fa=${che}]`).setAttribute("aria-pressed", v); mostraOra(); }
$("[data-fa=play]").onclick = alterna; $("[data-fa=prima]").onclick = () => (lettore().currentTime > 4 ? parti(ora, 0.01) : salta(-1)); $("[data-fa=dopo]").onclick = () => salta(1);
$("[data-fa=mescola]").onclick = () => imposta("mescola", !mescola); $("[data-fa=ripeti]").onclick = () => imposta("ripeti", !ripeti);
let sonno = 0; $("[data-fa=timer]").onclick = (e) => { const b = e.currentTarget; clearTimeout(sonno); sonno = sonno ? 0 : setTimeout(() => { sonno = 0; b.setAttribute("aria-pressed", false); if (va) pausa(); }, 900000); b.setAttribute("aria-pressed", !!sonno); };
$("[data-fa=lato]").onclick = (e) => e.currentTarget.setAttribute("aria-pressed", !app.classList.toggle("senza-lato"));
$("[data-fa=intero]").onclick = () => (document.fullscreenElement ? document.exitFullscreen() : app.parentNode.requestFullscreen?.());
$(".k-cuore").onclick = () => { cuori.has(ora) ? cuori.delete(ora) : cuori.add(ora); if (["piaciuti", "libreria"].includes(foglio)) disegna(); mostraOra(); };
disco.onclick = () => impostaAspetto((aspetto === "canvas" || aspetto === "video" || aspetto === "copertina") ? (aspetto === "copertina" ? "vinile" : "copertina") : "copertina");
$(".k-volume input").oninput = (e) => { Musica.volume(e.target.value / 100); e.target.style.setProperty("--v", e.target.value + "%"); };
punto.oninput = () => { tiene = true; aggiorna(); };
punto.onchange = async () => { const s = punto.value / 1000 * durata(); if (!lettore().src) lettore().src = brani[ora].suono; await sposta(s); tiene = false; if (va && lettore().paused) lettore().play(); aggiorna(); };
document.getElementById("canta").onclick = () => { const k = K.posto("testi"); va && ora === k ? pausa() : parti(k); };
// Il resto della pagina suona da qui: un lettore solo, e un solo brano per volta.
K.ascolto = { get brano() { return ora; }, get va() { return va; }, secondi: () => lettore().currentTime || 0, durata, suona: (k) => (va && ora === k ? pausa() : parti(k)), livelli: () => (va || mix ? Musica.livelli(48) : null), get mix() { return mix; } };

/* ---------- Il mix del DJ, guidato da chi scorre ---------- */
const tastoMix = document.getElementById("senti-mix"), dettoMix = $("span", tastoMix);
function tastoDelMix(acceso) { tastoMix.setAttribute("aria-pressed", acceso); $("use", tastoMix).setAttribute("href", acceso ? "#i-pausa" : "#i-play"); dettoMix.dataset.t = acceso ? "j.fermamix" : "djs"; dettoMix.textContent = T(dettoMix.dataset.t); }
function spegniMix(mostra = true) { if (!mix) return; mix = false; Musica.ferma(); pagina.mix = null; tastoDelMix(false); if (mostra) mostraOra(); }
tastoMix.onclick = async () => {
  if (mix) return spegniMix();
  if (va) pausa();
  dettoMix.textContent = T("j.carico"); tastoMix.disabled = true;
  try { await Musica.mix("billie", "lucky"); } catch { dettoMix.textContent = T("j.errore"); return; } finally { tastoMix.disabled = false; }
  mix = true;
  // Ogni parte passa da un brano all'altro nello stesso punto in cui si vede cambiare l'onda.
  pagina.mix = (volumi, k) => Musica.parti(volumi, k); pagina.rifai(); tastoDelMix(true); mostraOra();
};
new IntersectionObserver((v) => { if (!v[0].isIntersecting) spegniMix(); }).observe(document.querySelector(".atto-dj"));
// Mentre la home riempie la finestra il mini player della pagina si fa da parte: due lettori insieme confondono.
new IntersectionObserver((v) => { document.querySelector(".mini").classList.toggle("via", v.at(-1).intersectionRatio > 0.7); }, { threshold: [0.6, 0.7, 0.8] }).observe(app);
document.querySelector(".zitto").onclick = () => { spegniMix(); if (va) pausa(); };

pagina.aggiungi({ el: app, muovi(u, ms, t) { aggiorna(t); return va; } });
/** Durante il giro automatico la home scorre da sola, e poi torna su. */
pagina.sfoglia = (p) => { if (foglio === "home") $(".k-pagina").scrollTop = Math.sin(Math.min(p * 1.15, 1) * Math.PI) ** 2 * 560; };
document.addEventListener("stagione", () => { K.festa = document.documentElement.classList.contains("natale"); CODA = [...K.posto("casa")]; if (brani.tua) CODA.unshift("tua"); umore = ""; if (!va) { ora = CODA[0]; audio.removeAttribute("src"); vicino.removeAttribute("src"); } disegna(); mostraOra(); });
document.addEventListener("lingua", () => { disegna(); caricaFilm(); mostraParole(); mostraOra(); });
STRETTO.addEventListener("change", disegna);
disegna(); caricaFilm(); mostraParole(); impostaAspetto("vinile"); mostraOra(); corona(1, null);
})();
