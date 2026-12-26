/* L'unico posto da toccare per lo scaricamento e per la stagione.
   La pagina chiede qual è l'ultima versione pubblicata e adatta pulsanti e testi da sola (js/scarica.js). */
window.KALULU = {
  // "natale": neve, luci e canzoni di Natale. "": la pagina di tutto l'anno. "auto": Natale dal 1° dicembre al 6 gennaio.
  // Chi guarda può comunque spegnerlo dal fiocco in alto. Tutto il resto sta in js/natale.js e css/natale.css.
  stagione: "natale",
  festa() { const g = new Date(), m = g.getMonth(); return this.stagione === "natale" || (this.stagione === "auto" && (m === 11 || (m === 0 && g.getDate() < 7))); },
  // La versione che porta le funzioni con l'etichetta «In arrivo»: l'etichetta sparisce da sola quando quella versione è pubblicata. "": mai.
  inArrivo: "3.1.0",
  repo: "HubDevCode/Kalulu",
  // Chi dice qual è l'ultima versione, e da dove si accettano i suoi file: sono quelli allegati alla versione su GitHub.
  versioni: "https://api.github.com/repos/HubDevCode/Kalulu/releases/latest",
  magazzino: "https://github.com/HubDevCode/Kalulu/releases/download/",
  // Versioni di prima della riscrittura in Rust: la pagina lo dice, non le presenta come nuove.
  precedenti: /^v?[0-2]\./,
  // Quando la versione in Rust è pubblicata con un numero che inizia per 0, 1 o 2, metti qui il suo tag (per esempio "v0.1.0").
  nuova: "",
  // Il nome di ogni file, con {v} al posto della versione: gli stessi che escono da linux/, windows/ e android/.
  // Un file che nella versione non c'è resta spento, e si accende da solo quando lo si aggiunge.
  file: {
    linux: "Kalulu-{v}-linux-x86_64.AppImage",
    windows: "Kalulu-{v}-windows-x64-setup.exe",
    android: "Kalulu-{v}-android-universal.apk",
    "android-arm": "Kalulu-{v}-android-arm64-v8a.apk",
    "android-x86": "Kalulu-{v}-android-x86_64.apk",
  },
};
