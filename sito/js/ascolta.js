/* La pagina che si apre dal pulsante di Discord: prova ad aprire il brano nell'app, e intanto lo mostra.
   Dall'indirizzo arriva solo ?v=, il codice del video (crates/kalulu-services/src/discord.rs): titolo, artista e copertina si chiedono a YouTube.
   Quello che arriva da fuori entra nella pagina solo come testo, mai come HTML. */
(() => {
const { KALULU, LINGUE } = window, radice = document.documentElement;
const $ = (s) => document.querySelector(s), $$ = (s) => [...document.querySelectorAll(s)];
const { min, max, abs, hypot, round } = Math;

const chiesto = new URLSearchParams(location.search), v = chiesto.get("v") || "";
const brano = /^[A-Za-z0-9_-]{11}$/.test(v) ? v : "";
let titolo = "", artista = "";

/* ---------- Lingue ---------- */
// Come in pagina.js: l'inglese è scritto nella pagina, l'italiano sta in lingue.js. Qui, senza una scelta fatta, decide il browser.
const EN = {};
$$("[data-t]").forEach((e) => { EN[e.dataset.t] = e.innerHTML; });
$$("[data-ta]").forEach((e) => { const [nome, chiave] = e.dataset.ta.split(":"); EN[chiave] = e.getAttribute(nome); });
Object.assign(EN, LINGUE.en); EN["as.brano"] = $("#titolo").textContent;
let lingua = "en";
const T = (chiave, pezzi = {}) => ((lingua === "it" ? LINGUE.it : EN)[chiave] ?? "").replace(/\{(\w)\}/g, (_, n) => pezzi[n] ?? "");
function parla(nuova) {
  lingua = nuova; radice.lang = nuova;
  $$("[data-t]").forEach((e) => { e.innerHTML = T(e.dataset.t); });
  $$("[data-ta]").forEach((e) => { const [nome, chiave] = e.dataset.ta.split(":"); e.setAttribute(nome, T(chiave)); });
  const b = $(".lingua"); b.textContent = nuova === "it" ? "EN" : "IT"; b.lang = nuova === "it" ? "en" : "it"; b.setAttribute("aria-label", T("j.lingua"));
  segnaTema(); scrivi(); racconta();
  document.dispatchEvent(new Event("lingua"));
}
$(".lingua").onclick = () => { parla(lingua === "it" ? "en" : "it"); try { localStorage.setItem("lingua", lingua); } catch {} };

/* ---------- Tema ---------- */
const SISTEMA = matchMedia("(prefers-color-scheme: light)");
const chiaro = () => (radice.dataset.tema || (SISTEMA.matches ? "chiaro" : "scuro")) === "chiaro";
function segnaTema() { radice.classList.toggle("chiaro", chiaro()); $(".tema").setAttribute("aria-label", T(chiaro() ? "j.scuro" : "j.chiaro")); }
$(".tema").onclick = () => { radice.dataset.tema = chiaro() ? "scuro" : "chiaro"; try { localStorage.setItem("tema", radice.dataset.tema); } catch {} segnaTema(); };
SISTEMA.addEventListener("change", segnaTema);

/* ---------- Titolo e artista ---------- */
function scrivi() {
  const h = $("#titolo"), a = $("#artista"), n = titolo.length;
  h.textContent = titolo || (brano ? T("as.brano") : "Kalulu"); $(".lato").hidden = !brano; h.title = n > 60 ? titolo : ""; h.dataset.lungo = n > 60 ? 2 : n > 26 ? 1 : 0;
  a.textContent = artista; a.hidden = !artista;
  document.title = titolo ? [titolo, artista, "Kalulu"].filter(Boolean).join(" · ") : T("as.titolo");
  const c = $("#cartone"), vera = $("#busta").classList.contains("vera");
  if (vera) { c.setAttribute("role", "img"); c.setAttribute("aria-label", T("as.copertina", { b: titolo || T("as.brano") })); }
}
async function chiedi() {
  try {
    const r = await fetch(`https://www.youtube.com/oembed?format=json&url=${encodeURIComponent(`https://www.youtube.com/watch?v=${brano}`)}`, { signal: AbortSignal.timeout(8000), credentials: "omit", referrerPolicy: "no-referrer" });
    if (!r.ok) return; // Video tolto o privato: restano il titolo generico e gli altri pulsanti.
    const d = await r.json();
    titolo = String(d.title ?? "").trim().slice(0, 300);
    artista = String(d.author_name ?? "").replace(/ - Topic$/, "").trim().slice(0, 120); // I canali automatici di YouTube Music.
    scrivi();
  } catch { /* Senza rete la pagina serve lo stesso. */ }
}

/* ---------- Copertina ---------- */
// Dalla più grande alla più piccola: quelle grandi non ci sono sempre.
const MISURE = ["maxresdefault", "sddefault", "hqdefault", "mqdefault"];
const carica = (nome) => new Promise((bene, male) => {
  const i = new Image(); i.crossOrigin = "anonymous"; i.referrerPolicy = "no-referrer";
  // Quando manca, YouTube manda un'immagine grigia di 120 × 90.
  i.onload = () => (i.naturalWidth > 120 ? bene(i) : male()); i.onerror = male;
  i.src = `https://i.ytimg.com/vi/${brano}/${nome}.jpg`;
});
/** Le miniature sono 16:9, a volte dentro un 4:3 con due bande nere; per i brani di YouTube Music la copertina è il quadrato in mezzo.
    Torna il lato di quel quadrato, più piccolo se anche il video ha le sue bande (il formato cinema). */
function lato(i) {
  const w = i.naturalWidth, h = i.naturalHeight, alto = min(h, w * 9 / 16);
  const c = document.createElement("canvas"); c.width = 32; c.height = 72;
  const p = c.getContext("2d", { willReadFrequently: true }); p.drawImage(i, 0, (h - alto) / 2, w, alto, 0, 0, 32, 72);
  const d = p.getImageData(0, 0, 32, 72).data;
  const nera = (y) => { for (let x = 0; x < 32; x++) { const k = (y * 32 + x) * 4; if (max(d[k], d[k + 1], d[k + 2]) > 22) return false; } return true; };
  let su = 0, giu = 0; while (su < 36 && nera(su)) su++; while (giu < 36 && nera(71 - giu)) giu++;
  // Bande uguali e non troppo alte; altrimenti è una copertina scura, e si lascia intera.
  const banda = abs(su - giu) < 3 && max(su, giu) <= 11 ? max(su, giu) : 0;
  return banda ? alto * (72 - 2 * (banda + 0.5)) / 72 : alto;
}
/** La tinta che conta di più nella copertina, pesata per quanto è viva: angolo e forza, in Oklab. */
function tinta(tela) {
  const c = document.createElement("canvas"); c.width = c.height = 40;
  const p = c.getContext("2d", { willReadFrequently: true }); p.drawImage(tela, 0, 0, 40, 40);
  const d = p.getImageData(0, 0, 40, 40).data, spicchi = Array.from({ length: 24 }, () => [0, 0, 0]), lin = (x) => (x / 255) ** 2.2;
  let viva = 0;
  for (let k = 0; k < d.length; k += 4) {
    const r = lin(d[k]), g = lin(d[k + 1]), b = lin(d[k + 2]);
    const l = Math.cbrt(0.4122 * r + 0.5363 * g + 0.0515 * b), m = Math.cbrt(0.2119 * r + 0.6807 * g + 0.1074 * b), s = Math.cbrt(0.0883 * r + 0.2817 * g + 0.63 * b);
    const A = 1.978 * l - 2.4286 * m + 0.4506 * s, B = 0.0259 * l + 0.7828 * m - 0.8087 * s, forza = hypot(A, B);
    if (forza < 0.02) continue;
    const q = spicchi[round((Math.atan2(B, A) / Math.PI + 1) * 12) % 24]; q[0] += forza; q[1] += A * forza; q[2] += B * forza; viva += forza;
  }
  const [, A, B] = spicchi.reduce((a, b) => (b[0] > a[0] ? b : a));
  radice.style.setProperty("--h", ((Math.atan2(B, A) * 180 / Math.PI + 360) % 360).toFixed(1));
  radice.style.setProperty("--k", min(viva / 1600 / 0.05, 1).toFixed(2)); // Una copertina in bianco e nero lascia la pagina grigia.
  radice.classList.add("tinta");
}
async function copertina() {
  for (const nome of MISURE) {
    let i; try { i = await carica(nome); } catch { continue; }
    const q = lato(i), x = (i.naturalWidth - q) / 2, y = (i.naturalHeight - q) / 2;
    for (const tela of $$("#busta canvas")) { const p = tela.getContext("2d"); p.imageSmoothingQuality = "high"; p.drawImage(i, x, y, q, q, 0, 0, tela.width, tela.height); }
    $("#busta").classList.add("vera"); scrivi(); tinta($("#cartone canvas"));
    return;
  }
}

/* ---------- Aprire l'app ---------- */
// apro, aperto, chiuso, preso (scaricato), manca (qui Kalulu non c'è), nessuno (link senza brano).
let punto = brano ? "apro" : "nessuno", prova = 0, quando = 0;
function racconta() { $("#stato").textContent = T(`as.${punto}`); }
const passa = (nuovo) => { clearTimeout(prova); if (nuovo !== punto) { punto = nuovo; racconta(); } };

// Il browser non dice se Kalulu c'è: se la finestra passa in secondo piano, di solito si è aperto. Può anche essere solo la sua
// domanda, quindi la pagina resta com'è, col disco che gira e tutti i pulsanti.
const via = () => { if (punto === "apro" || (punto === "chiuso" && Date.now() - quando < 20000)) passa("aperto"); }; // Alla domanda si può rispondere con calma.
addEventListener("blur", via);
document.addEventListener("visibilitychange", () => { if (document.hidden) via(); });

/** Se dopo un po' niente si è mosso, lo dice. Non scarica da solo: il browser può aver fermato l'apertura automatica anche a chi Kalulu ce l'ha. */
function aspetta() { quando = Date.now(); passa("apro"); prova = setTimeout(passa, 3000, "chiuso"); }
$("#apri").onclick = aspetta;

/* ---------- Avvio ---------- */
if (radice.classList.contains("natale")) {
  $('link[rel="icon"]').href = "../img/icona-natale.svg";
  for (let i = 0; i < 16; i++) { const f = document.createElement("b"), c = (n) => (i * n) % 1; f.style.cssText = `--x:${(c(0.618) * 100).toFixed(0)}%;--l:${3 + (i % 4) * 1.5}px;--t:${11 + (i % 5) * 2.6}s;--r:-${(c(0.37) * 20).toFixed(1)}s;--v:${(i % 7) * 9 - 27}px`; $(".fiocchi").append(f); }
}
{ let scelta = chiesto.get("lang"); try { scelta ||= localStorage.getItem("lingua"); } catch {} parla((scelta || navigator.language || "").toLowerCase().startsWith("it") ? "it" : "en"); }
if (brano) { $("#youtube").href = `https://music.youtube.com/watch?v=${brano}`; $("#apri").href = `kalulu://watch?v=${brano}`; chiedi(); copertina(); }

let partito = false;
KALULU.scaricamento(T, { subito: true, avvisa({ mio, preso }) {
  if (preso) passa("preso");
  if (!mio) return;
  const c_e = !!mio.file; $("#scegli").hidden = c_e; $("#apri").hidden = !brano || !c_e;
  // In evidenza va quello che lì funziona: l'app, YouTube Music dove Kalulu non c'è, lo scaricamento se il link è senza brano.
  const primo = !brano ? (c_e ? "#prendi" : "#scegli") : c_e ? "#apri" : "#youtube";
  for (const e of $$(".azioni a")) { const si = e.matches(primo); e.classList.toggle("pieno", si); e.classList.toggle("grande", si); e.classList.toggle("tenue", !si); }
  if (partito || !brano) return; partito = true;
  if (!c_e) return passa("manca");
  aspetta(); setTimeout(() => { location.href = $("#apri").href; }, 150);
} });
})();
