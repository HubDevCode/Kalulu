/* L'unico posto da toccare per lo scaricamento.
   La pagina chiede a GitHub l'ultima versione pubblicata e adatta pulsante e testo da sola.
   Se GitHub non risponde, il pulsante porta comunque alla pagina delle versioni. */
window.KALULU = {
  repo: "HubDevCode/Kalulu",
  // Versioni di prima della riscrittura in Rust: la pagina lo dice, non le presenta come nuove.
  precedenti: /^v?[0-2]\./,
  // Quando la versione in Rust è pubblicata con un numero che inizia per 0, 1 o 2, metti qui il suo tag (per esempio "v0.1.0").
  nuova: "",
  // Fine del nome del file da scaricare per ogni sistema.
  file: { linux: ".AppImage", android: ".apk" },
};
