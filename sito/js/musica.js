/* Il suono della pagina: le barre che si muovono con la musica e il mix vero di due brani.
   Il mix usa le anteprime ufficiali di Billie Jean e Get Lucky: tempo e tonalità li ha misurati l'app, qui si allineano
   i battiti e si scambiano tre bande, una alla volta. */
(() => {
const A = window.AudioContext || window.webkitAudioContext, { K } = window;
const BATTUTE = 12;
let c, uscita, analisi, volume = 0.8, piatti = [], scaricati = {};
function accendi() {
  if (c) return c.state === "running" ? null : c.resume();
  c = new A({ latencyHint: "playback" });
  uscita = c.createGain(); uscita.gain.value = volume;
  const freno = c.createDynamicsCompressor(); freno.threshold.value = -8; freno.ratio.value = 5;
  analisi = c.createAnalyser(); analisi.fftSize = 1024; analisi.smoothingTimeConstant = 0.78;
  uscita.connect(freno).connect(analisi).connect(c.destination);
  return c.resume();
}
/** L'anteprima di un brano, pronta da suonare in giro senza stacchi. */
const prendi = (k) => (scaricati[k] ||= fetch(K.FAMOSI[k].suono, { referrerPolicy: "no-referrer" })
  .then((r) => { if (!r.ok) throw new Error(r.status); return r.arrayBuffer(); }).then((b) => c.decodeAudioData(b))
  .catch((e) => { delete scaricati[k]; throw e; }));
/** Un piatto: il brano gira su dodici battute e passa da tre filtri (alti, bassi, medi), ognuno col suo volume. */
function piatto(k, suono, quando) {
  const b = K.FAMOSI[k], s = c.createBufferSource(), tutto = c.createGain(), giro = BATTUTE * 240 / b.bpm;
  s.buffer = suono; s.loop = true; s.loopStart = b.uno; s.loopEnd = Math.min(b.uno + giro, suono.duration);
  const taglia = (type, frequency) => new BiquadFilterNode(c, { type, frequency, Q: 0.707 });
  const bande = [[taglia("highpass", 2500)], [taglia("lowpass", 200)], [taglia("highpass", 200), taglia("lowpass", 2500)]].map((fila) => {
    const g = c.createGain(); g.gain.value = 0; let ultimo = s; for (const f of fila) { ultimo.connect(f); ultimo = f; } ultimo.connect(g).connect(tutto); return g;
  });
  tutto.connect(uscita); s.start(quando, b.uno);
  return { b, s, tutto, bande };
}
function ferma() {
  for (const p of piatti) { p.tutto.gain.setTargetAtTime(0, c.currentTime, 0.04); p.s.stop(c.currentTime + 0.4); }
  piatti = [];
}
K.Musica = {
  /** Due brani insieme, dallo stesso «uno»: il volume di ogni banda lo decide chi scorre. */
  async mix(a, b) {
    await accendi(); ferma();
    const [uno, due] = await Promise.all([prendi(a), prendi(b)]), quando = c.currentTime + 0.08;
    piatti = [piatto(a, uno, quando), piatto(b, due, quando)];
  },
  /** `volumi`: per ogni brano alti, bassi e medi da 0 a 1. `k`: da 0 (velocità del primo) a 1 (velocità del secondo). */
  parti(volumi, k) {
    if (piatti.length < 2) return;
    const bpm = piatti[0].b.bpm + (piatti[1].b.bpm - piatti[0].b.bpm) * k;
    piatti.forEach((p, i) => { p.s.playbackRate.setTargetAtTime(bpm / p.b.bpm, c.currentTime, 0.05); p.bande.forEach((g, n) => g.gain.setTargetAtTime(volumi[i][n], c.currentTime, 0.06)); });
  },
  ferma() { if (c) ferma(); },
  volume(v) { volume = v; if (uscita) uscita.gain.setTargetAtTime(v, c.currentTime, 0.02); },
  /** Collega un lettore, così anche il suo suono muove le barre. */
  async collega(el) {
    await accendi(); if (!el.nodo) { el.nodo = c.createMediaElementSource(el); el.nodo.connect(uscita); }
  },
  /** L'altezza delle barre, da 0 a 1, o niente se tutto tace. */
  livelli(quanti) {
    if (!analisi) return null;
    const d = (K.Musica.d ||= new Uint8Array(512)); analisi.getByteFrequencyData(d);
    return Array.from({ length: quanti }, (_, i) => { const da = 1 + (i / quanti) ** 2 * 300; return d[Math.floor(da)] / 255 * (0.8 + 0.35 * i / quanti); });
  },
};
})();
