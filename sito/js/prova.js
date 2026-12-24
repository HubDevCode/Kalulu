/* La home da provare. Usa i colori e il motore di pagina.js e la musica di musica.js. */
(() => {
const { K } = window, { Musica, pagina, T } = K, { brani, tavole } = pagina;
const app = document.getElementById("app"), $ = (s, da = app) => da.querySelector(s);
const MOTO = document.documentElement.classList.contains("moto");
const CODA = ["onde", "luci", "neon", "stagione", "caruso", "vetro", "corri", "cobalto", "domenica", "pioggia"];
const RAPIDI = ["luci", "onde", "neon", "stagione", "vetro", "corri", "cobalto", "domenica"];
const ARTISTI = [["Vera Nova", "luci", "sole"], ["Enrico Caruso", "caruso", "nove"], ["Quartiere 9", "neon", "trifoglio"], ["Marea", "pioggia", "quattro"], ["Nadir", "cobalto", "sette"], ["Alba Conti", "stagione", "nuvola"]];
// Quando comincia ogni riga, in secondi; l'originale e che cosa vuol dire.
const PAROLE = [[11.1, "La donna è mobile", "Woman is fickle"], [13.4, "qual piuma al vento,", "like a feather in the wind,"], [15.8, "muta d’accento", "she changes her tone"], [18.9, "e di pensiero.", "and her mind."], [21.7, "Sempre un amabile,", "Always a lovely,"], [24, "leggiadro viso,", "graceful face,"], [26.3, "in pianto o in riso", "in tears or in laughter"], [29.3, "è menzognero.", "it is lying."], [32.1, "La donna è mobil", "Woman is fickle"], [34.6, "qual piuma al vento,", "like a feather in the wind,"], [36.7, "muta d’accento", "she changes her tone"], [43, "e di pensier", "and her mind"], [48.5, "e di pensier", "and her mind"], [52, "e di pensier.", "and her mind."], [60.5, "", ""], [70, "È sempre misero", "Forever wretched"], [72.4, "chi a lei s’affida,", "is he who trusts her,"], [75, "chi le confida", "who hands to her"], [77.9, "mal cauto il cuore!", "an unwary heart!"], [80.9, "Pur mai non sentesi", "Yet no one ever feels"], [83.3, "felice appieno", "fully happy"], [85.7, "chi su quel seno", "who from that breast"], [89.1, "non liba amore!", "does not drink love!"], [92.7, "La donna è mobil", "Woman is fickle"], [94.9, "qual piuma al vento,", "like a feather in the wind,"], [97.2, "muta d’accento", "she changes her tone"], [104.3, "e di pensier", "and her mind"], [109.9, "e di pensier", "and her mind"], [114.6, "e di pensier.", "and her mind."]];
const audio = new Audio(); audio.preload = "none";
let ora = "onde", va = false, foglio = "home", cercato = "", cuori = new Set(), riga = -2, tiene = false, mix = false, indirizzo = "", caruso = "";
const tappa = pagina.tappe.find((t) => t.nome === "prova");
const sintesi = (k) => Musica.brani.includes(k);
const foto = (k) => (k === "caruso" ? "img/foto-caruso.webp" : k === "tua" ? "" : `img/${k}.webp`);
const minuti = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
const durata = () => (sintesi(ora) ? Musica.durata(ora) : isFinite(audio.duration) ? audio.duration : ora === "caruso" ? 129.6 : 0);
const adesso = () => (!va ? fermoA : sintesi(ora) ? Musica.secondi() : audio.currentTime);
let fermoA = 0;

/** Una copertina: l'immagine, oppure un disegno coi colori scelti per il file di chi visita. */
function arte(k, dove) {
  if (k !== "tua") { const i = new Image(256, 256); i.src = foto(k); i.alt = ""; dove.replaceChildren(i); return; }
  const c = document.createElement("canvas"); c.width = c.height = 256; K.scena(c.getContext("2d"), K.inquadra(0, 0, 256, 256, brani.tua, 1)); dove.replaceChildren(c);
}
async function parti(k, da = 0) {
  spegniMix(false);
  ora = k; va = true; fermoA = da; riga = -2; mostraOra();
  try {
    if (sintesi(k)) { audio.pause(); await Musica.parte(k, da); }
    else {
      Musica.ferma();
      // Il file intero in memoria: così ci si sposta nel brano anche se il server non sa mandarne solo un pezzo.
      if (k === "caruso") caruso ||= await fetch("audio/caruso.mp3").then((r) => (r.ok ? r.blob() : Promise.reject(new Error(r.status)))).then((b) => URL.createObjectURL(b)).catch(() => new URL("audio/caruso.mp3", location.href).href);
      if (ora !== k || !va) return;
      const nuovo = k === "tua" ? indirizzo : caruso;
      if (audio.src !== nuovo) audio.src = nuovo;
      await Musica.collega(audio);
      if (da || audio.currentTime) audio.currentTime = da;
      await audio.play();
    }
  } catch (e) { if (e.name !== "AbortError") { va = false; if (k === "tua") $(".app-testo").textContent = T("j.errore"); } }
  mostraOra();
}
function pausa() { fermoA = adesso(); va = false; if (sintesi(ora)) Musica.ferma(); else audio.pause(); mostraOra(); }
const alterna = () => (va ? pausa() : parti(ora, fermoA));
function salta(verso) { const i = CODA.indexOf(ora); parti(CODA[(i + verso + CODA.length) % CODA.length]); }

/* I pezzi della pagina */
const nodo = (tag, classe, testo) => { const e = document.createElement(tag); if (classe) e.className = classe; if (testo) e.textContent = testo; return e; };
function scheda(k, classe) {
  const b = nodo("button", classe), a = nodo("span", "app-foto"), t = nodo("span", "app-nome");
  b.type = "button"; b.dataset.brano = k; arte(k, a); t.append(nodo("b", "", brani[k].titolo), nodo("small", "", brani[k].artista));
  b.setAttribute("aria-label", T("j.suona", { b: brani[k].titolo, a: brani[k].artista }));
  b.append(a, t); b.onclick = () => (ora === k ? alterna() : parti(k)); return b;
}
function disegna() {
  const p = $(".app-pagina"), su = p.scrollTop, fuoco = document.activeElement?.closest?.(".app-pagina") && document.activeElement.dataset.brano;
  p.replaceChildren();
  if (foglio === "home") {
    p.append(nodo("h3", "", T("j.rapido")));
    const g = nodo("div", "app-griglia"); g.append(...RAPIDI.map((k) => scheda(k, "app-tessera")));
    if (brani.tua) g.append(scheda("tua", "app-tessera"));
    p.append(g, nodo("h3", "", T("j.artisti")));
    const f = nodo("div", "app-artisti");
    for (const [nome, k, forma] of ARTISTI) { const b = nodo("button"), a = nodo("span", "app-foto"); b.type = "button"; arte(k, a); a.style.setProperty("--f", `var(--f-${forma})`); b.append(a, nodo("span", "", nome)); b.setAttribute("aria-label", T("j.suona", { b: brani[k].titolo, a: nome })); b.onclick = () => (ora === k ? alterna() : parti(k)); f.append(b); }
    p.append(f, nodo("h3", "", T("j.veri")), scheda("caruso", "app-riga"));
  } else if (foglio === "cerca") {
    const i = nodo("input", "app-cerca"), r = nodo("div", "app-righe");
    i.type = "search"; i.placeholder = T("j.cercaqui"); i.setAttribute("aria-label", T("j.cercaqui")); i.value = cercato;
    const trova = () => { cercato = i.value; const q = cercato.trim().toLowerCase(), chi = CODA.filter((k) => `${brani[k].titolo} ${brani[k].artista}`.toLowerCase().includes(q)); r.replaceChildren(...(chi.length ? chi.map((k) => scheda(k, "app-riga")) : [nodo("p", "app-vuoto", T("j.niente"))])); segna(); };
    i.oninput = trova; p.append(i, r); trova(); return;
  } else {
    p.append(nodo("h3", "", T("ap3")));
    p.append(...(cuori.size ? [...cuori].map((k) => scheda(k, "app-riga")) : [nodo("p", "app-vuoto", T("j.nocuori"))]));
  }
  segna(); p.scrollTop = su;
  if (fuoco) $(`.app-pagina [data-brano="${fuoco}"]`)?.focus({ preventScroll: true });
}
function segna() { for (const b of app.querySelectorAll("[data-brano]")) { b.classList.toggle("suona", b.dataset.brano === ora); b.classList.toggle("va", b.dataset.brano === ora && va); } }
function mostraOra() {
  const b = brani[ora];
  tappa.ora = ora; app.classList.toggle("va", va);
  if (app.dataset.ora !== ora) { app.dataset.ora = ora; arte(ora, $(".app-arte span")); arte(ora, $(".app-mini")); }
  $(".app-lato .titolo").textContent = $(".app-player p b").textContent = b.titolo;
  $(".app-lato .artista").textContent = $(".app-player p span").textContent = b.artista;
  $("[data-fa=play] use").setAttribute("href", va ? "#i-pausa" : "#i-play"); $("[data-fa=play]").setAttribute("aria-label", T(va ? "j.pausa" : "j.play"));
  const c = $(".app-cuore"); c.setAttribute("aria-pressed", cuori.has(ora)); $("use", c).setAttribute("href", cuori.has(ora) ? "#i-cuore" : "#i-cuore-vuoto");
  document.querySelector(".zitto").hidden = !va && !mix;
  const canta = document.getElementById("canta"), suoi = va && ora === "caruso";
  $("use", canta).setAttribute("href", suoi ? "#i-pausa" : "#i-play"); $("span", canta).textContent = T(suoi ? "j.pausa" : "j.ascolta");
  if ("mediaSession" in navigator && va) navigator.mediaSession.metadata = new MediaMetadata({ title: b.titolo, artist: b.artista });
  segna(); riga = -2; aggiorna(); pagina.sveglia(true);
}
const onda = $(".app-onda svg"), cursore = $(".app-onda i"), punto = $(".app-onda input"), [inizio, fine] = app.querySelectorAll(".app-tempo > span"), barre = $(".app-barre"), testo = $(".app-testo"), disco = $(".app-arte");
{ let d = "M0 8"; for (let x = 0; x < 1200; x += 10) d += `q5 ${x / 10 % 2 ? 9 : -9} 10 0`; $("path", onda).setAttribute("d", d); }
for (let i = 0; i < 24; i++) barre.append(nodo("i"));
let largo = 1; const misuraOnda = () => { largo = punto.clientWidth || 1; };
new ResizeObserver(misuraOnda).observe(punto);
function aggiorna(t = 0) {
  const s = adesso(), d = durata(), p = d ? Math.min(s / d, 1) : 0;
  if (!tiene) punto.value = Math.round(p * 1000);
  const q = tiene ? punto.value / 1000 : p;
  onda.style.clipPath = `inset(0 ${(1200 - q * largo).toFixed(1)}px 0 0)`; cursore.style.transform = `translate3d(${(q * largo).toFixed(1)}px,0,0)`;
  const a = minuti(tiene ? q * d : s), b = minuti(d);
  if (inizio.textContent !== a) { inizio.textContent = a; punto.setAttribute("aria-valuetext", T("j.ora", { a, b })); } if (fine.textContent !== b) fine.textContent = b;
  let r = -1; if (ora === "caruso") r = PAROLE.findLastIndex((x) => x[0] <= s);
  const qui = ora === "caruso" ? r : -1;
  if (riga !== qui) {
    riga = qui; testo.replaceChildren();
    if (ora !== "caruso") testo.append(nodo("p", "", ora === "tua" ? "" : T("j.instr")));
    else for (const i of [r - 1, r, r + 1]) { const v = PAROLE[i], e = nodo("p", i === r ? "viva" : "", v ? v[1] || "♪" : i < 0 ? (i === -1 ? "♪" : "") : ""); e.lang = "it"; if (i === r && v?.[2]) { const m = nodo("small", "", v[2]); m.lang = "en"; e.append(m); } testo.append(e); }
  }
  if (MOTO && t) {
    if (va) disco.style.setProperty("--giro", `${(t * 40 % 360).toFixed(1)}deg`);
    const l = va || mix ? Musica.livelli(24) : null;
    [...barre.children].forEach((e, i) => { e.style.transform = `scaleY(${l ? Math.max(l[i], 0.04).toFixed(2) : 0.04})`; });
  }
  if (va && d && s >= d - 0.05 && sintesi(ora)) salta(1);
}
setInterval(() => { if (va) aggiorna(); }, 250);
audio.addEventListener("ended", () => salta(1));
audio.addEventListener("loadedmetadata", () => aggiorna());

app.querySelectorAll("[role=tab]").forEach((b, i, tutti) => {
  b.tabIndex = i ? -1 : 0;
  b.onclick = () => { foglio = b.dataset.pagina; tutti.forEach((x) => { x.setAttribute("aria-selected", x === b); x.tabIndex = x === b ? 0 : -1; }); $(".app-pagina").scrollTop = 0; disegna(); };
  b.onkeydown = (e) => { const v = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key]; if (v) { e.preventDefault(); const n = tutti[(i + v + tutti.length) % tutti.length]; n.click(); n.focus(); } };
});
$("[data-fa=play]").onclick = alterna; $("[data-fa=prima]").onclick = () => salta(-1); $("[data-fa=dopo]").onclick = () => salta(1);
$(".app-cuore").onclick = () => { cuori.has(ora) ? cuori.delete(ora) : cuori.add(ora); if (foglio === "cuori") disegna(); mostraOra(); };
$(".app-arte").onclick = () => app.classList.toggle("quadrata");
$(".app-volume input").oninput = (e) => Musica.volume(e.target.value / 100);
punto.oninput = () => { tiene = true; aggiorna(); };
punto.onchange = () => { tiene = false; const s = punto.value / 1000 * durata(); va ? parti(ora, s) : (fermoA = s, sintesi(ora) || (audio.currentTime = s), aggiorna()); };
$(".app-tuo input").onchange = (e) => {
  const f = e.target.files[0]; if (!f) return;
  if (indirizzo) URL.revokeObjectURL(indirizzo);
  indirizzo = URL.createObjectURL(f);
  const nome = f.name.replace(/\.[^.]+$/, "").replace(/_/g, " ").slice(0, 60), pezzi = nome.split(" - ");
  const seme = [...nome].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 7) % K.SEMI.length, tinta = K.rgb(K.SEMI[seme]);
  brani.tua = { titolo: pezzi.slice(1).join(" - ") || nome, artista: pezzi[1] ? pezzi[0] : T("j.tua"), tinta, ombra: tinta.map((v) => v * 0.22) };
  tavole.tua = tavole["s" + seme]; if (!CODA.includes("tua")) CODA.unshift("tua");
  app.dataset.ora = ""; disegna(); parti("tua"); e.target.value = "";
};
document.getElementById("canta").onclick = () => (va && ora === "caruso" ? pausa() : parti("caruso", ora === "caruso" ? fermoA : 0));

/* Il mix del DJ, guidato da chi scorre */
const tastoMix = document.getElementById("senti-mix");
function spegniMix(mostra = true) {
  if (!mix) return; mix = false; Musica.ferma(); pagina.mix = null;
  tastoMix.setAttribute("aria-pressed", false); $("use", tastoMix).setAttribute("href", "#i-play"); $("span", tastoMix).textContent = T("j.sentimix");
  if (mostra) mostraOra();
}
tastoMix.onclick = async () => {
  if (mix) return spegniMix();
  if (va) pausa();
  await Musica.mix("onde", "neon"); mix = true;
  // Ogni parte passa da un brano all'altro nello stesso punto in cui si vede cambiare l'onda.
  pagina.mix = (volumi, k) => Musica.parti(volumi, 124 + 2 * k); pagina.rifai();
  tastoMix.setAttribute("aria-pressed", true); $("use", tastoMix).setAttribute("href", "#i-pausa"); $("span", tastoMix).textContent = T("j.fermamix"); mostraOra();
};
new IntersectionObserver((v) => { if (!v[0].isIntersecting) spegniMix(); }).observe(document.querySelector(".atto-dj"));
// Mentre la home riempie la finestra il mini player della pagina si fa da parte: due lettori insieme confondono.
new IntersectionObserver((v) => { document.querySelector(".mini").classList.toggle("via", v.at(-1).intersectionRatio > 0.7); }, { threshold: [0.6, 0.7, 0.8] }).observe(app);
document.querySelector(".zitto").onclick = () => { spegniMix(); if (va) pausa(); };

pagina.aggiungi({ el: app, muovi(u, ms, t) { aggiorna(t); return va; } });
document.addEventListener("lingua", () => { disegna(); mostraOra(); if (mix) $("span", tastoMix).textContent = T("j.fermamix"); });
if (matchMedia("(max-width: 899px)").matches) app.classList.add("quadrata");
disegna(); mostraOra();
})();
