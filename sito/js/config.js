/* L'unico posto da toccare per lo scaricamento e per la stagione.
   La pagina chiede a GitHub l'ultima versione pubblicata e adatta pulsante e testo da sola.
   Se GitHub non risponde, il pulsante porta comunque alla pagina delle versioni. */
window.KALULU = {
  // "natale": neve, luci e canzoni di Natale. "": la pagina di tutto l'anno. "auto": Natale dal 1° dicembre al 6 gennaio.
  // Chi guarda può comunque spegnerlo dal fiocco in alto. Tutto il resto sta in js/natale.js e css/natale.css.
  stagione: "natale",
  festa() { const g = new Date(), m = g.getMonth(); return this.stagione === "natale" || (this.stagione === "auto" && (m === 11 || (m === 0 && g.getDate() < 7))); },
  repo: "HubDevCode/Kalulu",
  // Versioni di prima della riscrittura in Rust: la pagina lo dice, non le presenta come nuove.
  precedenti: /^v?[0-2]\./,
  // Quando la versione in Rust è pubblicata con un numero che inizia per 0, 1 o 2, metti qui il suo tag (per esempio "v0.1.0").
  nuova: "",
  // Fine del nome del file da scaricare per ogni sistema.
  file: { linux: ".AppImage", windows: "-windows-x64.exe", android: ".apk" },
};
