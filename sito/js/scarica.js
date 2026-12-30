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

/** Accende il pulsante #prendi, la nota .versione, #riprova e l'elenco .file. `T` traduce; con `subito` non aspetta che #scarica sia vicino.
    `avvisa` è chiamata a ogni cambiamento, con la voce adatta a chi guarda, il suo file se c'è, e quella presa. */
K.scaricamento = (T, { subito = false, avvisa } = {}) => {
  const $ = (s, da = document) => da.querySelector(s);
  const tasto = $("#prendi"), scritta = $("span", tasto), detto = $(".versione"), riprova = $("#riprova"), elenco = $(".file");
  let mio = null, uscita = null, stato = "cerca", preso = "";
  const peso = (voce) => T("f.peso", { t: T(`f.${voce}.t`), m: uscita.file[voce].mega });
  /** Collega un pulsante al suo file, o lo spegne: senza indirizzo non si può premere. */
  const collega = (a, voce) => {
    const file = uscita?.file[voce];
    if (file) { a.href = file.indirizzo; a.removeAttribute("aria-disabled"); a.removeAttribute("role"); } else { a.removeAttribute("href"); a.setAttribute("aria-disabled", "true"); a.setAttribute("role", "link"); }
    a.onclick = file ? () => { preso = voce; dire(); } : null;
  };
  const righe = Object.keys(K.file).map((voce) => {
    const riga = document.createElement("li"), a = document.createElement("a"), icona = $("svg", tasto).cloneNode(true);
    a.rel = "noreferrer"; a.append(...["b", "span", "small"].map((t) => document.createElement(t)), icona); riga.append(a); elenco.append(riga);
    return { voce, a };
  });
  function dire() {
    for (const { voce, a } of righe) {
      const [nome, per, quanto] = a.children;
      collega(a, voce); a.setAttribute("aria-current", mio?.file === voce);
      nome.textContent = T(`f.${voce}`); per.textContent = T(`f.${voce}.p`);
      quanto.textContent = uscita?.file[voce] ? peso(voce) : stato === "pronta" ? T("j.manca") : "";
    }
    const voce = mio?.file, c_e = voce && uscita?.file[voce], sistema = voce && T(`f.${voce.split("-")[0]}`);
    riprova.hidden = stato !== "rete"; tasto.hidden = stato === "rete" || (mio && !voce);
    collega(tasto, voce);
    scritta.textContent = voce ? T(c_e || stato === "cerca" ? "j.prendi" : "j.presto", { s: sistema }) : T("scarica");
    const frasi = [];
    if (preso) frasi.push(T("j.partito"), T(`j.dopo.${preso.split("-")[0]}`));
    else {
      if (mio?.caso) frasi.push(T(`j.${mio.caso}`));
      if (stato === "cerca") frasi.push(T("j.cerca"));
      else if (stato === "rete") frasi.push(T("j.rete"));
      else if (uscita.prima) frasi.push(T("j.vecchia"), uscita.numero && T("j.prima", { n: uscita.numero }));
      else frasi.push(c_e ? T("j.versione", { n: uscita.numero, f: peso(voce) }) : voce ? T("j.senza", { n: uscita.numero, s: sistema }) : T("j.scegli", { n: uscita.numero }));
    }
    detto.textContent = frasi.filter(Boolean).join(" ");
    avvisa?.({ mio, stato, preso, file: c_e || null });
  }
  async function cerca() {
    stato = "cerca"; dire();
    mio ??= await K.sistema();
    try { uscita = await K.ultima(); stato = "pronta"; if (K.inArrivo && uscita.numero.localeCompare(K.inArrivo, "en", { numeric: true }) >= 0) document.documentElement.classList.remove("in-arrivo"); } catch { stato = "rete"; }
    dire();
  }
  riprova.onclick = async () => { await cerca(); (riprova.hidden && !tasto.hidden ? tasto : riprova).focus(); };
  document.addEventListener("lingua", dire); dire();
  if (subito) return void cerca();
  const una = new IntersectionObserver((v) => { if (v.some((x) => x.isIntersecting)) { una.disconnect(); cerca(); } }, { rootMargin: "600px" });
  una.observe($("#scarica"));
};
})();
