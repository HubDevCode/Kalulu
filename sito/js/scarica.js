/* Che dispositivo è, e quali file ci sono da scaricare. Lo usano la pagina principale e quella di ascolto. */
(() => {
const K = window.KALULU;

/** `file` è la voce di config.js adatta, se c'è; `caso` dice che cosa spiegare a chi guarda.
    Il processore conta solo se il browser lo dice davvero: nel dubbio resta il file che va bene per tutti. */
K.sistema = async () => {
  const chi = navigator.userAgent, dati = navigator.userAgentData;
  let cpu = "", bit = "";
  try { ({ architecture: cpu = "", bitness: bit = "" } = await dati.getHighEntropyValues(["architecture", "bitness"])); } catch { /* Non lo dice. */ }
  if (/iPhone|iPad|iPod/.test(chi)) return { caso: "iphone" };
  // Gli iPad si presentano come Mac, ma i Mac non hanno lo schermo che si tocca.
  if (/Macintosh/.test(chi)) return { caso: navigator.maxTouchPoints > 1 ? "iphone" : "mac" };
  if (/CrOS/.test(chi)) return { caso: "chromebook" };
  if (/Tizen|Web0S|SMART-TV|SmartTV|OculusBrowser|Windows Phone/i.test(chi)) return { caso: "altro" };
  if (/Android/.test(chi)) return { file: bit !== "64" ? "android" : cpu === "arm" ? "android-arm" : cpu === "x86" ? "android-x86" : "android", caso: "" };
  if (/Windows NT/.test(chi)) return bit === "32" ? { caso: "bit" } : { file: "windows", caso: "" };
  if (!/Linux/.test(chi)) return { caso: "altro" };
  // I tablet Android in modalità computer dicono «Linux»: li tradisce il dito, senza un mouse accanto.
  if (navigator.maxTouchPoints > 0 && matchMedia("(pointer: coarse)").matches && !matchMedia("(any-pointer: fine)").matches) return { file: "android", caso: "tablet" };
  if (cpu === "arm" || bit === "32" || /aarch64|arm|i[3-6]86/i.test(chi + navigator.platform)) return { caso: "bit" };
  return { file: "linux", caso: "" };
};

/** L'ultima versione pubblicata: numero, file che ci sono davvero, e se è ancora il Kalulu di prima. Senza rete va in errore. */
K.ultima = async () => {
  const r = await fetch(K.versioni, { signal: AbortSignal.timeout(8000), referrerPolicy: "no-referrer" });
  if (r.status === 404) return { numero: "", prima: true, file: {} };
  if (!r.ok) throw new Error(r.status);
  const { tag_name: tag, assets = [] } = await r.json(), numero = String(tag).replace(/^v/, ""), file = {};
  if (tag !== K.nuova && K.precedenti.test(tag)) return { numero, prima: true, file };
  for (const [voce, nome] of Object.entries(K.file)) {
    const a = assets.find((x) => x.name === nome.replace("{v}", numero) && x.browser_download_url.startsWith(K.magazzino));
    if (a) file[voce] = { indirizzo: a.browser_download_url, mega: Math.max(Math.round(a.size / 1e6), 1) };
  }
  return { numero, prima: false, file };
};
})();
