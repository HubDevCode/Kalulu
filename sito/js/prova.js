/* La home da provare: la stessa disposizione dell'app, con brani veri a licenza libera.
   Usa i colori e il motore di pagina.js e l'analisi del suono di musica.js. */
(() => {
const { K } = window, { Musica, pagina, T } = K, { brani, tavole } = pagina;
const app = document.getElementById("app"), $ = (s, da = app) => da.querySelector(s), $$ = (s, da = app) => [...da.querySelectorAll(s)];
const MOTO = document.documentElement.classList.contains("moto"), STRETTO = matchMedia("(max-width: 899px)");
const CODA = ["gufo", "scimmie", "ascensore", "zitto", "leggero", "cifra", "papera", "indagini", "carta", "caruso"];
const UMORI = { energia: ["scimmie", "papera", "carta", "leggero"], relax: ["gufo", "ascensore", "leggero", "caruso"], allena: ["scimmie", "cifra", "carta"], concentra: ["cifra", "indagini", "gufo", "zitto"] };
const GENERI = [["Chill", "relax", "#5b3fa8", "gufo"], ["Funk", "energia", "#8f8430", "carta"], ["Comedy", "energia", "#a8462a", "scimmie"], ["Jazz", "relax", "#2b7a5b", "ascensore"], ["Electronic", "concentra", "#2a46a0", "cifra"], ["Opera", "opera", "#99325a", "caruso"]];
UMORI.opera = ["caruso"];
const ARTISTI = { "Kevin MacLeod": ["scimmie", "quattro"], "Broke For Free": ["gufo", "dodici"], "Enrico Caruso": ["caruso", "nove"] };
// Quando comincia ogni riga, in secondi; l'originale e che cosa vuol dire.
const PAROLE = [[11.1, "La donna è mobile", "Woman is fickle"], [13.4, "qual piuma al vento,", "like a feather in the wind,"], [15.8, "muta d’accento", "she changes her tone"], [18.9, "e di pensiero.", "and her mind."], [21.7, "Sempre un amabile,", "Always a lovely,"], [24, "leggiadro viso,", "graceful face,"], [26.3, "in pianto o in riso", "in tears or in laughter"], [29.3, "è menzognero.", "it is lying."], [32.1, "La donna è mobil", "Woman is fickle"], [34.6, "qual piuma al vento,", "like a feather in the wind,"], [36.7, "muta d’accento", "she changes her tone"], [43, "e di pensier", "and her mind"], [48.5, "e di pensier", "and her mind"], [52, "e di pensier.", "and her mind."], [60.5, "", ""], [70, "È sempre misero", "Forever wretched"], [72.4, "chi a lei s’affida,", "is he who trusts her,"], [75, "chi le confida", "who hands to her"], [77.9, "mal cauto il cuore!", "an unwary heart!"], [80.9, "Pur mai non sentesi", "Yet no one ever feels"], [83.3, "felice appieno", "fully happy"], [85.7, "chi su quel seno", "who from that breast"], [89.1, "non liba amore!", "does not drink love!"], [92.7, "La donna è mobil", "Woman is fickle"], [94.9, "qual piuma al vento,", "like a feather in the wind,"], [97.2, "muta d’accento", "she changes her tone"], [104.3, "e di pensier", "and her mind"], [109.9, "e di pensier", "and her mind"], [114.6, "e di pensier.", "and her mind."]];
const audio = new Audio(); audio.preload = "none";
let ora = "gufo", va = false, foglio = "home", prima = [], cercato = "", umore = "", ultima = 0, riga = -2, tiene = false, mix = false, mescola = false, ripeti = false, regalo = true, indirizzo = "";
const cuori = new Set(["scimmie", "ascensore", "caruso"]), storia = [], interi = {};
const tappa = pagina.tappe.find((t) => t.nome === "prova");
const minuti = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
const durata = () => (isFinite(audio.duration) ? audio.duration : ora === "caruso" ? 129.6 : 90);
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
/** La copertina: un disegno per ogni brano, la foto per Caruso, i colori del nome per il file di chi visita. */
function arte(k) {
  if (k === "tua") { const c = document.createElement("canvas"); c.width = c.height = 256; K.scena(c.getContext("2d"), K.inquadra(0, 0, 256, 256, brani.tua, 1)); return c; }
  const i = new Image(256, 256); i.src = k === "caruso" ? "img/foto-caruso.webp" : `img/${k}.svg`; i.alt = ""; i.draggable = false; return i;
}
const suonaNome = (k) => T("j.suona", { b: brani[k].titolo, a: brani[k].artista }), tocca = (k) => () => (ora === k ? alterna() : parti(k));
const tessera = (k) => h("button.k-tessera", { "data-brano": k, "aria-label": suonaNome(k), onclick: tocca(k) }, h("span.k-foto", {}, arte(k)), h("b", {}, brani[k].titolo));
const speciale = (tipo, nome, ic, fai) => h("button.k-tessera.k-" + tipo, { onclick: fai, "aria-label": nome }, icona(ic), tipo === "caso" ? null : h("b", {}, nome));
const forma = (nome) => { const [k, f] = ARTISTI[nome]; return h("button.k-tessera.k-artista-t", { onclick: () => apri("artista:" + nome), "--f": `var(--f-${f})` }, h("span.k-foto", {}, arte(k)), h("b", {}, nome)); };
const rigaBrano = (k, sotto) => h("button.k-riga", { "data-brano": k, "aria-label": suonaNome(k), onclick: tocca(k) }, h("span.k-foto", {}, arte(k)), h("span.k-scritte", {}, h("b", {}, brani[k].titolo), h("small", {}, sotto || brani[k].artista)), h("i.k-livelli", {}, h("i"), h("i"), h("i")));
const rigaLista = (tipo, ic, nome, sotto, dove) => h("button.k-riga", { onclick: () => apri(dove) }, h("span.k-foto.k-" + tipo, {}, icona(ic)), h("span.k-scritte", {}, h("b", {}, nome), h("small", {}, sotto)));
const titolone = (t) => h("h3.k-titolone", {}, t), testata = (t) => h(".k-intesta", {}, h("button.k-tondo", { "aria-label": T("h.indietro"), onclick: indietro }, icona("indietro")), h("h3", {}, t));
const lista = (chi) => h(".k-righe", {}, ...chi.map((k) => rigaBrano(k)));

/* ---------- Pagine ---------- */
const PAGINE = {
  home() {
    const tutti = umore ? UMORI[umore] : CODA, due = STRETTO.matches;
    const dono = regalo && h(".k-dono", {}, h("p", {}, "Kalulu Wrapped"), h("h3", {}, T("h.wrapped")), h("p.k-largo", {}, T("h.wrapped2")), h("button.k-guarda", { onclick: () => apri("ascolti") }, icona("play"), T("h.guarda")),
      ...[["cobalto", "panino"], ["neon", "trifoglio"], ["luci", "sole"]].map(([k, f]) => { const i = new Image(256, 256); i.src = `img/${k}.webp`; i.alt = ""; i.style.setProperty("--f", `var(--f-${f})`); return i; }),
      h("button.k-tondo.k-via", { "aria-label": T("h.chiudi"), onclick: () => { regalo = false; disegna(); } }, icona("chiudi")));
    const S = [speciale("cuori", T("h.piaciuti"), "cuore", () => apri("piaciuti")), speciale("giu", T("k.scaricati"), "scarica2", () => apri("scaricati")), speciale("top", T("h.top"), "sale", () => apri("top")), speciale("cache", T("h.cache"), "giro", () => apri("storia")), speciale("su", T("h.caricati"), "nuvola", () => apri("computer"))];
    const caso = speciale("caso", T("h.caso"), "caso", () => { const n = CODA.filter((k) => k !== ora); parti(n[Math.floor(Math.random() * n.length)]); });
    caso.replaceChildren(h("span.k-dado", {}, ...Array.from({ length: 5 }, () => h("i"))));
    const [c, g, t, ca, su] = S, tua = brani.tua && !umore ? [tessera("tua")] : [];
    // Sul computer si riempie per colonne di tre, sul telefono per righe di tre, come nell'app.
    const griglia = due ? [c, g, t, ca, su, ...tua, ...tutti.slice(0, tua.length ? 2 : 3).map(tessera), caso]
      : umore ? tutti.map(tessera) : [c, g, caso, t, ca, su, ...tua, ...["scimmie", "ascensore", "zitto"].map(tessera), forma("Kevin MacLeod"), ...["leggero", "cifra"].map(tessera), forma("Broke For Free"), ...["gufo", "papera"].map(tessera), forma("Enrico Caruso"), ...["indagini", "carta"].map(tessera)];
    return [dono, h(".k-umori", {}, ...["energia", "relax", "allena", "concentra"].map((u) => h("button", { "aria-pressed": umore === u, "data-umore": u, onclick: () => { umore = umore === u ? "" : u; disegna(); } }, T("h." + u)))),
      titolone(T("h.rapido")), h(".k-griglia", {}, ...griglia),
      titolone(T("h.continua")), h(".k-fila", {}, ...["caruso", "ascensore", "gufo", "papera", "cifra", "leggero"].map((k) => h("button.k-scheda", { "data-brano": k, "aria-label": suonaNome(k), onclick: tocca(k) }, h("span.k-foto", {}, arte(k)), h("b", {}, brani[k].titolo), h("small", {}, brani[k].artista)))),
      titolone(T("h.scelte")), lista(["carta", "indagini", "zitto", "scimmie"])];
  },
  cerca() {
    const i = h("input", { type: "search", placeholder: T("h.cercaqui"), "aria-label": T("h.cercaqui") }), sotto = h("div"); i.value = cercato;
    const trova = () => {
      cercato = i.value; const q = cercato.trim().toLowerCase();
      if (q) { const chi = CODA.filter((k) => `${brani[k].titolo} ${brani[k].artista}`.toLowerCase().includes(q)); sotto.replaceChildren(chi.length ? lista(chi) : h("p.k-vuoto", {}, T("j.niente"))); return segna(); }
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
      sotto.replaceChildren(h(".k-riconosci", {}, detto, tondo), h(".k-generi", {}, h("h4", {}, T("h.generi")), h("div", {}, ...GENERI.map(([n, u, c, k]) => h("button", { "--c": c, onclick: () => apri("umore:" + u + ":" + n) }, h("b", {}, n), arte(k))))));
    };
    i.oninput = trova; trova();
    return [h(".k-intesta", {}, h("button.k-tondo", { "aria-label": T("h.indietro"), onclick: indietro }, icona("indietro")), h("label.k-cerca", {}, icona("cerca"), i)), sotto];
  },
  radio: () => [testata(T("k.radio")), h(".k-righe", {}, ...CODA.map((k) => { const r = rigaBrano(k, brani[k].artista); $("b", r).textContent = T("h.radiodi", { b: brani[k].titolo }); r.onclick = () => { imposta("mescola", true); parti(k); }; return r; }))],
  coda() { const i = fila().indexOf(ora), dopo = [...fila().slice(i), ...fila().slice(0, i)]; return [testata(T("k.coda")), h("p.k-sotto-t", {}, T("h.codagiu")), lista(dopo)]; },
  storia: () => [testata(T("k.storia")), lista(storia.length ? [...new Set([...storia].reverse())] : ["gufo", "caruso", "scimmie"])],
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
  p.replaceChildren(...(tipo === "artista" ? [testata(arg), lista(CODA.filter((k) => brani[k].artista === arg))] : tipo === "umore" ? [testata(nome), lista(UMORI[arg])] : PAGINE[tipo]()).filter(Boolean));
  p.scrollTop = su; if (fuoco) $(fuoco, p)?.focus({ preventScroll: true });
  $$("[data-pagina]").forEach((b) => { const qui = b.dataset.pagina === tipo || (b.closest(".k-sotto") && b.dataset.pagina === "libreria" && ["piaciuti", "top", "scaricati", "computer", "artista"].includes(tipo)); qui ? b.setAttribute("aria-current", "page") : b.removeAttribute("aria-current"); });
  segna();
}
app.addEventListener("click", (e) => { const b = e.target.closest("[data-pagina]"); if (b) apri(b.dataset.pagina); });
function segna() { for (const b of $$("[data-brano]")) { b.classList.toggle("suona", b.dataset.brano === ora); b.classList.toggle("va", b.dataset.brano === ora && va); } }

/* ---------- Musica ---------- */
const mescolati = [...CODA].sort((a, b) => ((a.charCodeAt(1) * 7) % 11) - ((b.charCodeAt(1) * 7) % 11));
const fila = () => (mescola ? [...mescolati, ...CODA.filter((k) => !mescolati.includes(k))].filter((k) => CODA.includes(k)) : CODA);
async function parti(k, da = 0) {
  spegniMix(false);
  const cambia = ora !== k || !audio.src; if (cambia && k !== storia.at(-1)) storia.push(k);
  ora = k; va = true; riga = -2; mostraOra();
  try {
    if (cambia) { audio.pause(); audio.src = k === "tua" ? indirizzo : interi[k] || `audio/${k}.mp3`; }
    await Musica.collega(audio);
    if (da) await sposta(da);
    await audio.play();
  } catch (e) { if (e.name !== "AbortError") { va = false; mostraOra(); $(".k-testo").replaceChildren(h("p", {}, T("j.errore"))); } }
}
/** Se il server non sa mandare un pezzo solo del file, per spostarsi lo si prende intero. */
async function sposta(s) {
  const k = ora; if (audio.readyState < 1) await new Promise((f) => { audio.addEventListener("loadedmetadata", f, { once: true }); audio.addEventListener("error", f, { once: true }); audio.load(); });
  const s1 = audio.seekable; if (k !== "tua" && !interi[k] && !(s1.length && s1.end(s1.length - 1) >= s)) {
    try { interi[k] = URL.createObjectURL(await (await fetch(`audio/${k}.mp3`)).blob()); if (ora !== k) return; audio.src = interi[k]; await new Promise((f) => audio.addEventListener("loadedmetadata", f, { once: true })); } catch { return; }
  }
  audio.currentTime = s;
}
function pausa() { va = false; audio.pause(); mostraOra(); }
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
function mostraOra() {
  const b = brani[ora]; tappa.ora = ora; app.classList.toggle("va", va);
  if (app.dataset.ora !== ora) {
    app.dataset.ora = ora; $(".k-disco span").replaceChildren(arte(ora)); $(".k-mini").replaceChildren(arte(ora)); disegno = arte(ora);
  }
  const f = fila(), i = f.indexOf(ora), dopo = [...f.slice(i + 1), ...f.slice(0, i)].slice(0, 5);
  if ($(".k-coda").dataset.chi !== dopo.join() + document.documentElement.lang) { $(".k-coda").dataset.chi = dopo.join() + document.documentElement.lang; $(".k-coda").replaceChildren(...dopo.map((k) => rigaBrano(k))); }
  $(".k-titolo").textContent = $(".k-nome b").textContent = b.titolo; $(".k-artista").textContent = $(".k-nome span").textContent = b.artista;
  const p = $("[data-fa=play]"); $("use", p).setAttribute("href", va ? "#i-pausa" : "#i-play"); etichetta(p, va ? "j.pausa" : "j.play");
  const c = $(".k-cuore"); c.setAttribute("aria-pressed", cuori.has(ora)); $("use", c).setAttribute("href", cuori.has(ora) ? "#i-cuore" : "#i-cuore-vuoto");
  document.querySelector(".zitto").hidden = !va && !mix;
  const canta = document.getElementById("canta"), suoi = va && ora === "caruso", detto = $("span", canta);
  $("use", canta).setAttribute("href", suoi ? "#i-pausa" : "#i-play"); detto.dataset.t = suoi ? "j.pausa" : "te6"; detto.textContent = T(detto.dataset.t);
  if ("mediaSession" in navigator && va) navigator.mediaSession.metadata = new MediaMetadata({ title: b.titolo, artist: b.artista });
  segna(); riga = -2; aggiorna(); pagina.sveglia(true);
}
const onda = $(".k-onda svg"), cursore = $(".k-onda i"), punto = $(".k-onda input"), [inizio, fine] = $$(".k-tempo > span"), testo = $(".k-testo"), disco = $(".k-disco"), vis = $(".k-visual"), vc = vis.getContext("2d");
{ let d = "M0 8"; for (let x = 0; x < 2400; x += 14) d += `q7 ${x / 14 % 2 ? 6 : -6} 14 0`; $("path", onda).setAttribute("d", d); }
let largo = 1, disegno = arte(ora); new ResizeObserver(() => { largo = punto.clientWidth || 1; aggiorna(); }).observe(punto);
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
  vc.globalAlpha = 1; vc.save(); vc.beginPath(); vc.arc(296, 190, 84, 0, 7); vc.clip(); if (disegno.tagName === "CANVAS" || (disegno.complete && disegno.naturalWidth)) vc.drawImage(disegno, 212, 106, 168, 168); vc.restore();
}
function aggiorna(t = 0) {
  const s = tiene ? punto.value / 1000 * durata() : audio.src ? audio.currentTime : 0, d = durata(), p = Math.min(s / d, 1);
  if (!tiene) punto.value = Math.round(p * 1000);
  onda.style.clipPath = `inset(0 calc(100% - ${(p * largo).toFixed(1)}px) 0 0)`; cursore.style.transform = `translate3d(${(p * largo).toFixed(1)}px,0,0)`; punto.parentNode.style.setProperty("--p", `${(p * largo).toFixed(1)}px`);
  $(".k-braccio").style.rotate = `${va || s ? (2 + p * 17).toFixed(2) : -14}deg`;
  const a = minuti(s), b = minuti(d); if (inizio.textContent !== a) { inizio.textContent = a; punto.setAttribute("aria-valuetext", T("j.ora", { a, b })); } if (fine.textContent !== b) fine.textContent = b;
  const r = ora === "caruso" ? PAROLE.findLastIndex((x) => x[0] <= s) : -1;
  if (riga !== r) {
    riga = r;
    testo.replaceChildren(...(ora !== "caruso" ? ["", ora === "tua" ? "♪" : `♪ ${T("j.instr")} ♪`, ""] : [r - 1, r, r + 1].map((i) => (PAROLE[i] ? PAROLE[i][document.documentElement.lang === "it" ? 1 : 2] || "♪" : "♪"))).map((v, i) => h(i === 1 ? "p.viva" : "p", {}, v)));
  }
  if (t && MOTO) {
    if (va) disco.style.setProperty("--giro", `${(t * 40 % 360).toFixed(1)}deg`);
    if (t - ultima > 0.03 || t < ultima) { ultima = t; if (vis.clientWidth) corona(t, va || mix ? Musica.livelli(24) : null); }
  } else if (!MOTO) corona(1, null);
}
setInterval(() => { if (va) aggiorna(); }, 250);
audio.addEventListener("ended", () => (ripeti ? parti(ora) : salta(1)));
audio.addEventListener("pause", () => { if (va && !audio.ended && audio.readyState > 2 && !audio.seeking) setTimeout(() => { if (va && audio.paused && !audio.ended) { va = false; mostraOra(); } }, 400); });

function imposta(che, v) { if (che === "mescola") mescola = v; else ripeti = v; $(`[data-fa=${che}]`).setAttribute("aria-pressed", v); mostraOra(); }
$("[data-fa=play]").onclick = alterna; $("[data-fa=prima]").onclick = () => (audio.currentTime > 4 ? parti(ora, 0.01) : salta(-1)); $("[data-fa=dopo]").onclick = () => salta(1);
$("[data-fa=mescola]").onclick = () => imposta("mescola", !mescola); $("[data-fa=ripeti]").onclick = () => imposta("ripeti", !ripeti);
let sonno = 0; $("[data-fa=timer]").onclick = (e) => { const b = e.currentTarget; clearTimeout(sonno); sonno = sonno ? 0 : setTimeout(() => { sonno = 0; b.setAttribute("aria-pressed", false); if (va) pausa(); }, 900000); b.setAttribute("aria-pressed", !!sonno); };
$("[data-fa=lato]").onclick = (e) => e.currentTarget.setAttribute("aria-pressed", !app.classList.toggle("senza-lato"));
$("[data-fa=intero]").onclick = () => (document.fullscreenElement ? document.exitFullscreen() : app.parentNode.requestFullscreen?.());
$(".k-cuore").onclick = () => { cuori.has(ora) ? cuori.delete(ora) : cuori.add(ora); if (["piaciuti", "libreria"].includes(foglio)) disegna(); mostraOra(); };
disco.onclick = () => app.classList.toggle("quadrata");
$(".k-volume input").oninput = (e) => { Musica.volume(e.target.value / 100); e.target.style.setProperty("--v", e.target.value + "%"); };
punto.oninput = () => { tiene = true; aggiorna(); };
punto.onchange = async () => { const s = punto.value / 1000 * durata(); if (!audio.src) audio.src = `audio/${ora}.mp3`; await sposta(s); tiene = false; if (va && audio.paused) audio.play(); aggiorna(); };
document.getElementById("canta").onclick = () => (va && ora === "caruso" ? pausa() : parti("caruso"));

/* ---------- Il mix del DJ, guidato da chi scorre ---------- */
const tastoMix = document.getElementById("senti-mix"), dettoMix = $("span", tastoMix);
function tastoDelMix(acceso) { tastoMix.setAttribute("aria-pressed", acceso); $("use", tastoMix).setAttribute("href", acceso ? "#i-pausa" : "#i-play"); dettoMix.dataset.t = acceso ? "j.fermamix" : "djs"; dettoMix.textContent = T(dettoMix.dataset.t); }
function spegniMix(mostra = true) { if (!mix) return; mix = false; Musica.ferma(); pagina.mix = null; tastoDelMix(false); if (mostra) mostraOra(); }
tastoMix.onclick = async () => {
  if (mix) return spegniMix();
  if (va) pausa();
  await Musica.mix("onde", "neon"); mix = true;
  // Ogni parte passa da un brano all'altro nello stesso punto in cui si vede cambiare l'onda.
  pagina.mix = (volumi, k) => Musica.parti(volumi, 124 + 2 * k); pagina.rifai(); tastoDelMix(true); mostraOra();
};
new IntersectionObserver((v) => { if (!v[0].isIntersecting) spegniMix(); }).observe(document.querySelector(".atto-dj"));
// Mentre la home riempie la finestra il mini player della pagina si fa da parte: due lettori insieme confondono.
new IntersectionObserver((v) => { document.querySelector(".mini").classList.toggle("via", v.at(-1).intersectionRatio > 0.7); }, { threshold: [0.6, 0.7, 0.8] }).observe(app);
document.querySelector(".zitto").onclick = () => { spegniMix(); if (va) pausa(); };

pagina.aggiungi({ el: app, muovi(u, ms, t) { aggiorna(t); return va; } });
/** Durante il giro automatico la home scorre da sola, e poi torna su. */
pagina.sfoglia = (p) => { if (foglio === "home") $(".k-pagina").scrollTop = Math.sin(Math.min(p * 1.15, 1) * Math.PI) ** 2 * 560; };
document.addEventListener("lingua", () => { disegna(); mostraOra(); });
STRETTO.addEventListener("change", disegna);
disegna(); mostraOra(); corona(1, null);
disegno.addEventListener?.("load", () => corona(1, null));
})();
