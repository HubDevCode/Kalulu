/* La musica della pagina. I brani inventati non sono registrazioni: li suona il browser al momento, nota per nota,
   da poche righe qui sotto. Ogni brano ha quattro parti (batteria, basso, strumenti, voce), come nel DJ Mixer. */
(() => {
const A = window.AudioContext || window.webkitAudioContext;
// tono: nota MIDI della tonica; giro: accordi in semitoni dalla tonica; m: accordo minore; aria: melodia sulla scala.
const SPARTITI = {
  luci:     { bpm: 112, tono: 45, giro: [[0, 1], [8, 0], [3, 0], [10, 0]], aria: "7.9.a..9 7.4.5... 7.9.a..c b.9.7...", passo: 1 },
  onde:     { bpm: 124, tono: 45, giro: [[0, 1], [5, 1], [8, 0], [10, 0]], aria: "4...7... 9..7.... 4...7... b..9....", passo: 4 },
  neon:     { bpm: 126, tono: 40, giro: [[0, 1], [0, 1], [8, 0], [10, 0]], aria: "7.7.a.7. b.a.7.5. 7.7.a.7. c.b.a.b.", passo: 4 },
  stagione: { bpm: 92,  tono: 43, giro: [[0, 0], [9, 1], [5, 0], [7, 0]], aria: "4..5.7.. 9...7... 4..5.7.. 2.......", passo: 2 },
  vetro:    { bpm: 104, tono: 47, giro: [[0, 1], [3, 0], [10, 0], [5, 0]], aria: "b.9.7.4. b.9.7.4. c.b.9.7. 9.7.5.4.", passo: 0 },
  corri:    { bpm: 138, tono: 42, giro: [[0, 1], [8, 0], [10, 0], [0, 1]], aria: "77.977.a 77.9b.a. 77.977.a c.b.9.7.", passo: 4 },
  pioggia:  { bpm: 78,  tono: 45, giro: [[5, 0], [0, 0], [7, 0], [9, 1]], aria: "9...7... 5...4... 7...5... 4.2.....", passo: 3 },
  cobalto:  { bpm: 118, tono: 38, giro: [[0, 1], [7, 1], [8, 0], [3, 0]], aria: "4.7.9... b...9.7. 4.7.9... c...b...", passo: 1 },
  domenica: { bpm: 98,  tono: 48, giro: [[0, 0], [7, 0], [9, 1], [5, 0]], aria: "4.4.5.7. 9.7.5.4. 2.2.4.5. 7.......", passo: 2 },
};
// Cassa, rullante e piatti per sedicesimo: sincopato, veloce, morbido, lento, dritto.
const RITMI = [["x.....x...x.....", "....x.......x...", "..x...x...x...xx"], ["x.......x.x.....", "....x.......x...", "x.x.x.x.x.x.x.x."], ["x......x..x.....", "....x.......x...", "..x...x...x...x."], ["x.........x.....", "........x.......", "x...x...x...x..."], ["x...x...x...x...", "....x.......x...", "..x...x...x...x."]];
const MINORE = [0, 2, 3, 5, 7, 8, 10], MAGGIORE = [0, 2, 4, 5, 7, 9, 11];
const BATTUTE = 48;
const hz = (m) => 440 * 2 ** ((m - 69) / 12);

let c, uscita, analisi, rumore, piatti = [], orologio = 0, volume = 0.8;
function accendi() {
  if (c) return c.resume();
  c = new A({ latencyHint: "playback" });
  uscita = c.createGain(); uscita.gain.value = volume * 0.9;
  const freno = c.createDynamicsCompressor(); freno.threshold.value = -12; freno.ratio.value = 6;
  analisi = c.createAnalyser(); analisi.fftSize = 256; analisi.smoothingTimeConstant = 0.75;
  uscita.connect(freno).connect(analisi).connect(c.destination);
  rumore = c.createBuffer(1, c.sampleRate / 2, c.sampleRate);
  const d = rumore.getChannelData(0); for (let i = 0; i < d.length; i++) d[i] = Math.random() * 2 - 1;
  return c.resume();
}
function piatto(chiave, passo = 0) {
  const parti = [0, 1, 2, 3].map(() => c.createGain()), tutto = c.createGain(), eco = c.createDelay(1), giro = c.createGain(), manda = c.createGain();
  const s = SPARTITI[chiave];
  eco.delayTime.value = 60 / s.bpm * 0.75; giro.gain.value = 0.34; manda.gain.value = 0.3;
  parti.forEach((p) => p.connect(tutto)); parti[2].connect(manda); parti[3].connect(manda); manda.connect(eco).connect(giro).connect(eco); eco.connect(tutto);
  tutto.connect(uscita);
  return { chiave, s, parti, tutto, passo, ora: c.currentTime + 0.06, bpm: s.bpm };
}
function nota(p, dove, tipo, m, t, lunga, forza, taglio, attacco = 0.005) {
  const o = c.createOscillator(), g = c.createGain(), f = c.createBiquadFilter();
  o.type = tipo; o.frequency.value = hz(m); f.type = "lowpass"; f.frequency.setValueAtTime(taglio, t); f.frequency.exponentialRampToValueAtTime(Math.max(taglio * 0.35, 120), t + lunga);
  g.gain.setValueAtTime(0.0001, t); g.gain.linearRampToValueAtTime(forza, t + attacco); g.gain.setTargetAtTime(0.0001, t + lunga * 0.6, lunga * 0.18);
  o.connect(f).connect(g).connect(p.parti[dove]); o.start(t); o.stop(t + lunga * 1.6 + 0.05); return o;
}
function colpo(p, t, forza, freq, lungo) {
  const s = c.createBufferSource(), f = c.createBiquadFilter(), g = c.createGain();
  s.buffer = rumore; f.type = freq > 5000 ? "highpass" : "bandpass"; f.frequency.value = freq; f.Q.value = 0.7;
  g.gain.setValueAtTime(forza, t); g.gain.exponentialRampToValueAtTime(0.0001, t + lungo); s.connect(f).connect(g).connect(p.parti[0]); s.start(t); s.stop(t + lungo + 0.02);
}
function cassa(p, t) {
  const o = c.createOscillator(), g = c.createGain();
  o.frequency.setValueAtTime(150, t); o.frequency.exponentialRampToValueAtTime(44, t + 0.11);
  g.gain.setValueAtTime(0.85, t); g.gain.exponentialRampToValueAtTime(0.0001, t + 0.34); o.connect(g).connect(p.parti[0]); o.start(t); o.stop(t + 0.36);
}
/** Un sedicesimo di brano. */
function suona(p, i, t) {
  const { s } = p, battuta = Math.floor(i / 16) % BATTUTE, q = i % 16, sed = 60 / p.bpm / 4, tutto = p.tuttoPieno;
  // Come cresce: introduzione, strofa, ritornello, pausa, ritornello, coda.
  const fase = tutto ? 2 : battuta < 4 ? 0 : battuta < 12 ? 1 : battuta < 24 ? 2 : battuta < 28 ? 0 : battuta < 44 ? 2 : 0;
  const [radice, minore] = s.giro[battuta % 4], base = s.tono + radice, r = RITMI[s.passo];
  if (fase) {
    if (r[0][q] === "x") cassa(p, t);
    if (r[1][q] === "x") colpo(p, t, 0.32, 1900, 0.16);
    if (r[2][q] === "x") colpo(p, t, fase === 2 ? 0.13 : 0.07, 8200, 0.045);
    const basso = s.passo === 4 ? q % 4 === 2 : r[0][q] === "x" || q === 12;
    if (basso) nota(p, 1, "sawtooth", base - 12 + (q === 12 && fase === 2 ? 7 : 0), t, sed * (s.passo === 4 ? 1.7 : 3), 0.34, 520);
  }
  if (q === 0) for (const n of [0, minore ? 3 : 4, 7, 12]) for (const scorda of [-5, 5]) { const o = nota(p, 2, "sawtooth", base + 12 + n, t, sed * 15, 0.035, fase === 2 ? 1500 : 750, 0.25); o.detune.value = scorda; }
  if (fase === 2 && q % 2 === 0) nota(p, 2, "triangle", base + 24 + [0, minore ? 3 : 4, 7, 12][(q / 2 * 3) % 4], t, sed * 1.6, 0.06, 2600);
  const aria = s.aria.replaceAll(" ", ""), segno = aria[(battuta % 2 * 16 + q) % aria.length];
  if ((fase === 2 || (fase === 1 && battuta % 4 > 1)) && segno !== ".") {
    const g = parseInt(segno, 16) - 1, scala = s.giro[0][1] ? MINORE : MAGGIORE, m = s.tono + 24 + scala[g % 7] + 12 * Math.floor(g / 7) - 12;
    nota(p, 3, "square", m, t, sed * 2.4, 0.075, 2200, 0.012); nota(p, 3, "sine", m, t, sed * 2.6, 0.11, 4000, 0.02);
  }
}
function batti() {
  const fino = c.currentTime + (document.hidden ? 1.2 : 0.18);
  for (const p of piatti) while (p.ora < fino) {
    if (p.ora > c.currentTime - 0.05) suona(p, p.passo, p.ora);
    p.passo++; p.ora += 60 / p.bpm / 4;
  }
}
function via() { clearInterval(orologio); orologio = setInterval(batti, 40); batti(); }
function ferma() {
  clearInterval(orologio); orologio = 0;
  for (const p of piatti) { p.tutto.gain.setTargetAtTime(0, c.currentTime, 0.03); const x = p; setTimeout(() => x.tutto.disconnect(), 400); }
  piatti = [];
}

const Musica = {
  c: () => c, brani: Object.keys(SPARTITI),
  durata: (chiave) => BATTUTE * 4 * 60 / SPARTITI[chiave].bpm,
  async parte(chiave, secondi = 0) { await accendi(); ferma(); const p = piatto(chiave, Math.round(secondi * SPARTITI[chiave].bpm / 15)); piatti = [p]; via(); },
  secondi() { const p = piatti[0]; return p ? Math.max(0, p.passo * 15 / p.bpm - (p.ora - c.currentTime)) : 0; },
  /** Due brani insieme, sullo stesso battito: il volume di ogni parte lo decide chi scorre. */
  async mix(a, b) { await accendi(); ferma(); const uno = piatto(a), due = piatto(b); due.ora = uno.ora; uno.tuttoPieno = due.tuttoPieno = true; piatti = [uno, due]; via(); },
  parti(volumi, bpm) { if (piatti.length < 2) return; piatti.forEach((p, i) => { p.bpm = bpm; p.parti.forEach((g, n) => g.gain.setTargetAtTime(volumi[i][n], c.currentTime, 0.06)); }); },
  ferma() { if (c) ferma(); },
  volume(v) { volume = v; if (Musica.diretto) Musica.diretto.volume = v; if (uscita) uscita.gain.setTargetAtTime(v * 0.9, c.currentTime, 0.02); },
  /** Collega un elemento audio, così anche i suoi suoni muovono le barre. */
  async collega(el) {
    // Aperta come file, senza server, la pagina non può leggere i brani: passando dalle barre uscirebbe silenzio.
    if (location.protocol === "file:") { Musica.diretto = el; el.volume = volume; return; }
    await accendi(); if (!el.nodo) { el.nodo = c.createMediaElementSource(el); el.nodo.connect(uscita); }
  },
  livelli(quanti) {
    if (!analisi || (Musica.diretto && !piatti.length)) return null;
    const d = Musica.d ||= new Uint8Array(128); analisi.getByteFrequencyData(d);
    return Array.from({ length: quanti }, (_, i) => d[Math.floor(1 + (i / quanti) ** 1.6 * 80)] / 255);
  },
};
window.K.Musica = Musica;
})();
