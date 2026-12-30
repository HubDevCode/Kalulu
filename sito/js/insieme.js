/* L'invito a una stanza di Ascolta insieme. Sul telefono con Kalulu questa pagina non si vede: il link apre l'app
   (.well-known/assetlinks.json). Altrove prova ad aprirla e mostra il codice. Dall'indirizzo arriva solo ?code=, e si controlla. */
(() => {
const radice = document.documentElement, $ = (s) => document.querySelector(s), $$ = (s) => [...document.querySelectorAll(s)];
const chiesto = new URLSearchParams(location.search).get("code") || "";
const codice = /^[A-Za-z0-9]{8}$/.test(chiesto) ? chiesto.toUpperCase() : "";

const EN = { apro: "Opening Kalulu… If nothing happens, press the button.", copiato: "Code copied", tema: ["Switch to the light theme", "Switch to the dark theme"], pagina: "Listen together with Kalulu" };
$$("[data-t]").forEach((e) => { EN[e.dataset.t] = e.textContent; });
const IT = {
  salta: "Vai al contenuto", lato: "Ascolta insieme", titolo: "Ti hanno invitato in una stanza", nessuno: "In questo link manca il codice della stanza. Chiedine uno nuovo a chi ti ha invitato.",
  apri: "Apri in Kalulu", prendi: "Scarica Kalulu", copia: "Copia il codice", meld: "Usa Meld o Metrolist", apro: "Apro Kalulu… Se non succede niente, premi il pulsante.", copiato: "Codice copiato",
  tema: ["Passa al tema chiaro", "Passa al tema scuro"], pagina: "Ascolta insieme con Kalulu",
};
const ricorda = (nome, valore) => { try { localStorage.setItem(nome, valore); } catch {} };
let lingua = "en";
const T = (chiave) => (lingua === "it" ? IT : EN)[chiave];

const SISTEMA = matchMedia("(prefers-color-scheme: light)");
const chiaro = () => (radice.dataset.tema || (SISTEMA.matches ? "chiaro" : "scuro")) === "chiaro";
function segnaTema() { radice.classList.toggle("chiaro", chiaro()); $(".tema").setAttribute("aria-label", T("tema")[chiaro() ? 1 : 0]); }
$(".tema").onclick = () => { radice.dataset.tema = chiaro() ? "scuro" : "chiaro"; ricorda("tema", radice.dataset.tema); segnaTema(); };
SISTEMA.addEventListener("change", segnaTema);

function parla(nuova) {
  lingua = nuova; radice.lang = nuova; document.title = T("pagina");
  $$("[data-t]").forEach((e) => { e.textContent = T(e.dataset.t); });
  if (codice) $("#stato").textContent = T("apro");
  const b = $(".lingua"), altra = nuova === "it" ? "en" : "it";
  b.textContent = altra.toUpperCase(); b.lang = altra; b.setAttribute("aria-label", altra === "it" ? "Passa all’italiano" : "Switch to English");
  segnaTema();
}
$(".lingua").onclick = () => { parla(lingua === "it" ? "en" : "it"); ricorda("lingua", lingua); };
let scelta = null; try { scelta = localStorage.getItem("lingua"); } catch {}
parla((scelta || navigator.language || "").toLowerCase().startsWith("it") ? "it" : "en");

if (!codice) return;
$("#codice").textContent = `${codice.slice(0, 4)} ${codice.slice(4)}`;
$("#apri").href = `kalulu://listen?code=${codice}`;
$("#meld").href = `https://metrolist.cc/listen?code=${codice}`;
for (const e of ["#codice", "#apri", "#meld", "#copia"]) $(e).hidden = false;
$("#copia").onclick = async () => { try { await navigator.clipboard.writeText(codice); $("#stato").textContent = T("copiato"); } catch {} };
setTimeout(() => { location.href = $("#apri").href; }, 150);
})();
