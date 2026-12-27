/* Il giro: la pagina scorre da sola, come un video, e il mini player ne è il lettore.
   Dopo un po' che si guarda l'apertura il coniglio salta fuori e preme play.
   Tempi: "scaletta" qui sotto. Qualunque gesto di chi guarda ferma il giro. */
(() => {
const { K } = window;
const $ = (s, da = document) => da.querySelector(s), $$ = (s, da = document) => [...da.querySelectorAll(s)];
const { min, max, abs, sin, floor, round, PI } = Math;
const stretta = (v, a = 0, b = 1) => min(max(v, a), b), lerp = (a, b, t) => a + (b - a) * t, tra = (v, a, b) => stretta((v - a) / (b - a));
const dolce = (t) => t * t * (3 - 2 * t), pieno = (v, a, b, c, d) => dolce(tra(v, a, b)) * (1 - dolce(tra(v, c, d)));
const radice = document.documentElement;

K.Giro = function (pagina, tappe) {
  const T = K.T, tasto = $(".mini .play"), ora = $(".mini .ora");
  let alto = 1, H = innerHeight, attesa = 0, detto = "", eraY = -1, eraT = 0, finito = false, pezzo = null, parte = 0;
  const dal = (sel, sopra = 0) => $(sel).getBoundingClientRect().top + scrollY - sopra, fine = (sel) => dal(sel) + $(sel).offsetHeight - H;
  const almeno = (sel, sopra) => max(dal(sel, sopra), fine(sel));
  /** Una partenza e un arrivo morbidi, e in mezzo velocità costante. */
  const curva = (x, dritto) => { const a = dritto ? 0.05 : 0.45, k = 1 / (2 * a * (1 - a)); return x < a ? x * x * k : x > 1 - a ? 1 - (1 - x) * (1 - x) * k : (x - a / 2) / (1 - a); };
  const minuti = (n) => `${floor(n / 60)}:${String(n % 60).padStart(2, "0")}`;
  /** Durante la sosta sui colori, il giro ne prova quattro. */
  function tinte(p) { const n = $$("[name=seme]")[[0, 8, 4, 10][stretta(floor(p * 4), 0, 3)]]; if (!n.checked) { n.checked = true; n.onchange(); } }

  /** E apre uno dopo l'altro i pannelli di «tutto il resto». */
  function ventaglio(p) { const n = $$(".ventaglio button"), b = n[stretta(floor(p * n.length), 0, n.length - 1)]; if (b.getAttribute("aria-expanded") !== "true") b.click(); }

  const giro = {
    va: false, visto: false, t: 0, durata: 1, pezzi: [], capitoli: [],
    misura() {
      H = pagina.altezza(); alto = max(radice.scrollHeight - H, 1);
      const stretto = innerWidth < 900;
      // Dove, secondi per arrivarci, secondi di sosta, che cosa succede durante la sosta, a velocità costante o no.
      const scaletta = [
        [0, 0, 1.2],
        [fine(".atto-copertina"), 17, 0, null, true],
        [fine(".atto-player"), 26, 0.6, null, true],
        [dal(".atto-filmati"), 2.2, 0], [fine(".atto-filmati"), 16, 0.6, null, true],
        [dal("#app", 84), 2.4, 10, (p) => pagina.sfoglia?.(p)],
        [dal(".atto-testi"), 2.2, 0], [fine(".atto-testi"), 17, 0.4, null, true],
        [dal(".atto-scheda"), 1.8, 0], [fine(".atto-scheda"), 15, 0.8, null, true],
        [dal("#condividi", 60), 2, 7, (p) => pagina.novita?.cartolina(p)],
        [dal(".atto-dj"), 1.8, 0], [fine(".atto-dj"), 18, 0.8, null, true],
        [dal(".mixer", 96), 2, 5],
        [dal(".atto-canticchia"), 2, 24.7], [fine(".atto-canticchia"), 2, 0.5, null, true],
        [dal(".atto-gira"), 2, 0], [fine(".atto-gira"), 9, 0.8, null, true],
        [dal(".librerie", 40), 2, 2.5], [almeno(".librerie", 40), 2.5, 2.5],
        [dal(".sagome", 130), 2, 4],
        [dal(".atto-importa"), 2, 0], [fine(".atto-importa"), 13, 2, (p) => pagina.novita?.aggiungi(p), true],
        [dal("#servizi", 90), 2, 6, (p) => pagina.novita?.servizi(p)],
        [dal("#dispositivi", 60), 2, 5.5, (p) => pagina.novita?.passa(p)],
        [dal("#minimale", 60), 2, 6, (p) => { if ((p > 0.45) !== ($("#minimale .m-leva").getAttribute("aria-checked") === "true")) $("#minimale .m-leva").click(); }],
        [dal("#resto", 70), 2, 10, ventaglio], [almeno("#resto", 40), stretto ? 14 : 9, 1],
        [dal("#tuo", 20), 2, 6.5, tinte],
        [dal("#dati", 40), 2, 5.5],
        [dal(".domande", 40), 2, 4],
        [dal(".scarica", 90), 2.4, 4],
      ];
      const pezzi = []; let t = 0, da = 0;
      for (const [dove, viaggio, sosta, fai, dritto] of scaletta) {
        const a = stretta(round(dove), 0, alto); if (a < da) continue;
        if (viaggio && a > da) { pezzi.push({ t, d: viaggio, da, a, dritto }); t += viaggio; }
        if (sosta) { pezzi.push({ t, d: sosta, da: a, a, fai }); t += sosta; }
        da = a;
      }
      giro.pezzi = pezzi; giro.durata = t;
      giro.capitoli = tappe.filter((x, i) => !i || x.nome !== tappe[i - 1].nome).map((x) => giro.quando(x.su));
      eraY = -1; if (giro.va) attesa = scrollY;
    },
    dove(t) { pezzo = giro.pezzi.findLast((p) => p.t <= t) || giro.pezzi[0]; parte = stretta((t - pezzo.t) / pezzo.d); return lerp(pezzo.da, pezzo.a, curva(parte, pezzo.dritto)); },
    /** A che secondo del giro si passa da questo punto della pagina. */
    quando(y) {
      const p = giro.pezzi.find((q) => q.a > q.da && y < q.a - 1);
      if (!p) return giro.pezzi.at(-1)?.t || 0;
      if (y <= p.da) return p.t;
      let a = 0, b = 1;
      for (let i = 0; i < 18; i++) { const m = (a + b) / 2; if (lerp(p.da, p.a, curva(m, p.dritto)) < y) a = m; else b = m; }
      return p.t + a * p.d;
    },
    /** Quanto ne è passato, da 0 a 1. Serve alla barra, anche quando si scorre a mano. */
    quanto(y) {
      if (!giro.va && eraY !== y) { eraY = y; eraT = giro.quando(y); }
      const t = giro.va ? giro.t : eraT, scritta = `${minuti(floor(t))} / ${minuti(floor(giro.durata))}`;
      if (detto !== scritta) { detto = scritta; ora.textContent = scritta; }
      return stretta(t / giro.durata);
    },
    passo(dt) {
      if (abs(scrollY - attesa) > 6) { giro.ferma(); return scrollY; } // Chi guarda ha preso in mano la pagina.
      giro.t += dt;
      const y = giro.dove(giro.t); pezzo.fai?.(parte);
      scrollTo({ top: y, behavior: "instant" }); attesa = scrollY;
      if (giro.t >= giro.durata) { giro.ferma(); finito = true; }
      return attesa;
    },
    segna() {
      const chiave = giro.va ? "j.fermagiro" : "j.giro";
      tasto.setAttribute("aria-pressed", giro.va); tasto.dataset.ta = "aria-label:" + chiave; tasto.setAttribute("aria-label", T(chiave));
      $("use", tasto).setAttribute("href", giro.va ? "#i-pausa" : "#i-play");
    },
    parti() {
      if (giro.va) return;
      giro.misura(); giro.visto = true;
      if (finito || scrollY > alto - 30) { finito = false; scrollTo({ top: 0, behavior: "instant" }); }
      giro.t = scrollY < 5 ? 0 : giro.quando(scrollY); attesa = scrollY; giro.va = true;
      giro.segna(); pagina.sveglia(true);
    },
    ferma() { if (!giro.va) return; giro.va = false; eraY = -1; giro.segna(); pagina.sveglia(true); },
    salta(verso) {
      const c = giro.capitoli, i = c.findLastIndex((t) => t <= giro.t + 0.3);
      giro.t = c[stretta(i + verso, 0, c.length - 1)] + 0.01;
      scrollTo({ top: giro.dove(giro.t), behavior: "instant" }); attesa = scrollY;
    },
  };

  const basta = (e) => { if (giro.va && !e.target.closest?.(".mini")) giro.ferma(); };
  for (const e of ["wheel", "touchstart", "pointerdown"]) addEventListener(e, basta, { passive: true });
  addEventListener("keydown", (e) => {
    if (!giro.va || ["Shift", "Control", "Alt", "Meta"].includes(e.key)) return;
    if (!(e.target.closest?.(".mini") && [" ", "Enter", "Tab"].includes(e.key))) giro.ferma();
  });
  // Chi si muove da solo prima che esca il coniglio non viene disturbato.
  for (const e of ["wheel", "touchstart", "keydown"]) addEventListener(e, () => { giro.visto = true; }, { once: true, passive: true });
  aiuto();
  return giro;

  function aiuto() {
    const el = $(".aiuto"), c = el.getContext("2d"), sagoma = K.raggi(K.FORME.sole, 118);
    let guardato = 0;
    const orologio = setInterval(() => {
      if (giro.visto || scrollY > 40 || $(".mini").matches(".cede")) return clearInterval(orologio); // Sul telefono in alto il suo tasto non c'è.
      if (document.hidden || radice.classList.contains("attesa")) return;
      guardato += 0.25;
      if (guardato >= 5) { clearInterval(orologio); entra(); }
    }, 250);
    function entra() {
      const b = tasto.getBoundingClientRect(), m = $(".mini").getBoundingClientRect(), x0 = b.left - 118, x1 = b.left + b.width / 2 - 70, sotto = m.top + 6, sopra = m.top - 108, sulTasto = b.top - 112;
      const stile = getComputedStyle(radice), fondo = stile.getPropertyValue("--primary"), tratto = stile.getPropertyValue("--on-primary");
      let premuto = false, da = 0;
      el.style.display = "block";
      requestAnimationFrame(function salta(ms) {
        da ||= ms; const t = (ms - da) / 1000;
        if (!premuto && (scrollY > 40 || giro.visto)) { el.style.display = "none"; tasto.classList.remove("premuto"); return; }
        // Sbuca, si guarda attorno, si carica, salta sul tasto e torna giù.
        const esce = dolce(tra(t, 0, 0.45)), volo = tra(t, 1.75, 2.2), giu = dolce(tra(t, 3, 3.4)), carica = pieno(t, 1.45, 1.65, 1.7, 1.8), schiaccia = pieno(t, 2.18, 2.24, 2.32, 2.5);
        const festa = t > 2.5 && t < 3 ? abs(sin((t - 2.5) * PI * 4)) * 16 : 0;
        const x = lerp(x0, x1, volo), y = lerp(lerp(sotto, sopra, esce), sulTasto, volo) - sin(volo * PI) * 90 + schiaccia * 12 + carica * 10 + giu * 96 - festa;
        el.style.zIndex = volo > 0 && giu < 0.15 ? 21 : 19;
        el.style.transform = `translate3d(${x.toFixed(1)}px,${y.toFixed(1)}px,0) rotate(${(sin(volo * PI) * 14).toFixed(1)}deg) scale(${((1 + schiaccia * 0.12 + carica * 0.08) * (1 - giu * 0.6)).toFixed(3)},${((1 - schiaccia * 0.16 - carica * 0.14) * (1 - giu * 0.6)).toFixed(3)})`;
        c.clearRect(0, 0, 280, 280); c.fillStyle = fondo; c.beginPath(); K.traccia(c, sagoma, 140, 140, t * 0.6); c.fill();
        K.disegnaConiglio(c, 140, 152, 172, tratto, t, 0, 0.5, t > 0.6 && t < 1.4 ? "strabico" : t > 2.24 && t < 3 ? "lingua" : volo > 0 && volo < 1 ? "stupito" : "");
        tasto.classList.toggle("premuto", schiaccia > 0.3);
        if (!premuto && t > 2.26) { premuto = true; giro.parti(); }
        if (t < 3.45) requestAnimationFrame(salta); else el.style.display = "none";
      });
    }
  }
};
})();
