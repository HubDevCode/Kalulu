// Riprende dal sito la scena dell'importazione, immagine per immagine: `node giro_sito.mjs INDIRIZZO CARTELLA LARGA ALTA SCALA LINGUA [DA A SECONDI]`.
// Serve playwright (PLAYWRIGHT = cartella del pacchetto) e un browser (NAVIGATORE, di suo Brave).
import { createRequire } from "node:module";
import fs from "node:fs";
const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT || "playwright");
const [indirizzo, cartella, w, h, scala, lingua, da = "-0.2", a = "3.05", secondi = "6"] = process.argv.slice(2);
const b = await chromium.launch({ executablePath: process.env.NAVIGATORE || "/usr/bin/brave", args: ["--force-color-profile=srgb"] });
const p = await b.newPage({ viewport: { width: +w, height: +h }, deviceScaleFactor: +scala, colorScheme: "dark" });
// Il tempo della pagina lo decide chi riprende: ogni immagine è un trentesimo di secondo.
await p.addInitScript(() => {
  let ora = 5000; const vero = window.requestAnimationFrame.bind(window);
  performance.now = () => ora; window.avanza = (ms) => { ora += ms; };
  window.requestAnimationFrame = (f) => vero(() => f(ora));
});
// Nel giro volano solo brani in inglese.
const INGLESI = { soldi: "flowers", volare: "africa", alors: "lucky", despacito: "asitwas" };
await p.route("**/novita.js*", async (r) => {
  const risposta = await r.fetch(), testo = await risposta.text();
  await r.fulfill({ response: risposta, body: testo.replace(/TUTTE = \[[^\]]*\]/, (t) => t.replace(/"(\w+)"/g, (x, k) => `"${INGLESI[k] || k}"`)) });
});
await p.goto(`${indirizzo}/?lang=${lingua}`, { waitUntil: "load" });
await p.addStyleTag({ content: `body > *:not(main), .novita-testo, .natale, .neve, .lettore, canvas { visibility: hidden !important; } html { scroll-behavior: auto !important; scrollbar-width: none; }
  .atto-importa, .atto-importa * { visibility: visible; } .atto-importa .novita-testo, .atto-importa .novita-testo * { visibility: hidden !important; } ${process.env.STILE || ""}` });
const cima = await p.evaluate(() => { const e = document.querySelector(".atto-importa"); e.scrollIntoView(); return e.getBoundingClientRect().top + scrollY; });
await p.waitForTimeout(2500);
const cdp = await p.context().newCDPSession(p); await cdp.send("Animation.enable"); await cdp.send("Animation.setPlaybackRate", { playbackRate: 0.3 });
fs.mkdirSync(cartella, { recursive: true });
const n = Math.round(+secondi * 30), solo = process.env.SOLO?.split(",").map(Number);
for (let i = 0; i < n; i++) {
  if (solo && !solo.includes(i)) continue;
  const k = i / (n - 1), u = +da + (+a - +da) * k;
  await p.evaluate(async ([y]) => { avanza(33.4); scrollTo(0, y); for (let j = 0; j < (window.solo ? 60 : 2); j++) await new Promise((f) => requestAnimationFrame(f)); }, [cima + u * +h]);
  await p.screenshot({ path: `${cartella}/${String(i).padStart(4, "0")}.jpg`, type: "jpeg", quality: 96 });
}
await b.close();
