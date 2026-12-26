/* Ruoli dei colori, brani che stanno nel sito e colori tra cui scegliere. I brani famosi sono in famosi.js.
   Le tavolozze sono quelle di Material 3 (specifica 2025) con le regole di src/theme.rs: prima quella scura, poi quella chiara. */
(() => {
const RUOLI = "primary on-primary primary-container on-primary-container secondary-container on-secondary-container tertiary tertiary-container on-tertiary-container on-surface on-surface-variant outline-variant surface low container high highest".split(" ");
const SCHEMI = {
  "caruso": ["e9c088 563b0f 6a4d20 ffdeb4 4a3820 d5bb9a ffccb6 feba9b 643620 f3e3d1 b7a998 514639 120d08 18120b 1f1810 261e15 2d2419", "7d581d fff8f2 fecc85 644206 fadebc 624f34 86523a feba9b 643620 3a3125 695d4f beb09f fff8f4 fff1e4 faecdd f5e6d6 f0e0ce"],
  "luci": ["ff8f75 5f0f00 ff7858 4a0900 84222b ffc1c0 e8aaff e097fd 520c71 ffdedd dd9a9a 6c393a 130d0b 1a110f 221715 291d1a 30231f", "ad2a0a ffefec ff7858 4a0900 ffc3c2 85232c 803f9d e097fd 520c71 4e2122 834c4d df9c9c fff8f6 fff0ed ffe9e5 fae3de f6ddd8"],
  "s0": ["b3a1ff 310093 a690ff 250074 582e95 dec6ff ff9ac0 fd84b5 5c0033 efe0ff b6a3d1 504068 0f0e12 141318 1a191f 201f26 27252d", "6038dc f6f0ff a690ff 250074 dfc8ff 592f96 9c3664 ff8cb9 630338 36274d 65547d b8a5d3 fdf8fe f7f2fa f1ecf6 ece6f1 e6e0ec"],
  "s1": ["9aa8ff 001e8b 8899ff 00156d 3f369f cfcbff fface6 ff95e3 650d58 e6e2ff aaa6d5 46436c 0d0e12 121318 181920 1e1f26 24252e", "2547e5 f2f1ff 8899ff 00156d d0ccff 3f37a0 923880 ff95e3 650d58 2c2a51 595781 aca8d7 fbf8fe f5f2fb efedf6 e9e7f1 e3e1ed"],
  "s2": ["6ab2ff 003055 44a5ff 002442 095cb8 f7f7ff da9eff ce8ef6 45006b dbe5ff 97abd4 34486b 0c0e12 101418 161a1f 1c2026 21262d", "005e9f edf3ff 44a5ff 002442 bcd2ff 004690 7c40a2 d797ff 4c0a73 1a2f50 485c80 9aadd6 f9f9fe f2f3fa ebeef5 e5e8f0 dee3ec"],
  "s3": ["9dcfd9 0e474f 265962 b9ecf6 273f44 aac4c9 d0e4ff b8d7fd 2d4b6a dde7ea a2adaf 404a4c 0a0f10 0e1416 131b1c 192123 1e2729", "1d6874 edfcff aaedfb 025a66 cde7ed 3e565a 436181 b8d7fd 2d4b6a 2a3436 576163 a9b4b6 f6fafb eff5f6 e8eff1 e1eaec dae4e7"],
  "s4": ["9cd1c7 104841 275b53 b8eee4 27403c aac5bf d7f2ff b5e7fd 225668 dce8e4 a2adaa 3f4a48 0a0f0e 0e1513 131b1a 192120 1e2826", "1f6a61 e2fff9 a9f0e4 075c53 cce8e2 3d5752 336578 b5e7fd 225668 2a3432 56615f a9b4b1 f6faf8 eef5f2 e7f0ed e1eae7 dae5e1"],
  "s5": ["79fe7c 006017 2eb841 002a06 006d3a e3ffe6 90f1ff 11eafe 005159 cbf9d3 89b593 275035 0c0f0b 10150f 161b15 1b211a 21281f", "006b1b d1ffc8 79fe7c 006017 86faac 005f32 00656f 11eafe 005159 0b361d 3b6447 8bb795 f8faf2 f1f5eb ebf0e5 e4eade dee5d8"],
  "s6": ["fffdbd 636200 f4f200 5a5a00 705d00 fff7e6 ffd169 fac129 553e00 f9e59f bcaa6a 544711 0f0e08 14140c 1a1a11 202016 27261a", "5f5f00 fcfa08 f4f200 5a5a00 ffdb42 5d4d00 755700 fac129 553e00 382e00 695b23 beac6c fffbff fdf9eb f7f4e4 f2eedd ece9d5"],
  "s7": ["ffb957 5b3900 fda600 4e3000 7b5800 fff6ed ffeaa3 fedb42 5d4d00 ffe2b0 c8a669 5c4410 120d08 18120b 1f1810 261e15 2d2419", "7f5200 fff0e2 fda600 4e3000 ffc960 5e4300 6c5a00 fedb42 5d4d00 3f2b00 725722 caa86b fff8f4 fff1e5 faebdd f5e6d6 f1e0ce"],
  "s8": ["ff8f6f 5c1400 ff7851 470d00 842327 ffc1be edacff e699fd 570e70 ffdedc dd9a97 6c3938 130d0b 1a110f 221714 291d1a 30231f", "ab2d00 ffefec ff7851 470d00 ffc3c0 852327 833e9a e699fd 570e70 4e2120 834c4b e09c99 fff8f6 fff1ed ffe9e4 fae3de f6ddd7"],
  "s9": ["ff8e83 650006 ff766b 4f0004 842138 ffc0c7 d29dff c68df7 3e006a ffdde0 db9aa2 6b3941 130c0c 1a1110 221716 291d1b 302221", "af2623 ffefed ff766b 4f0004 ffc2c9 852139 7742a6 d19aff 490c77 4d2128 824c54 de9ca4 fff8f7 fff0ee fee9e7 f9e3e1 f6ddda"],
  "s10": ["ff8aa7 620029 ff7198 4c001e 7f2059 ffbedb ad9fff 9f8ffd 1f006f ffdcea d49bb5 663a50 130c0e 1a1113 211719 281d1f 2f2225", "ae1d53 ffeff0 ff7198 4c001e ffc0dc 7f2159 5c4bb4 b2a5ff 301887 492136 7c4d64 d69db7 fff8f7 fff0f1 fde9ec f8e3e6 f4dde0"],
  "s11": ["d8c2bb 4c3d38 53433e e2ccc4 413a37 c9bdb9 ffe7d2 ffd5af 65492c eee3e0 b2a9a6 4d4644 130d0a 1a110e 221714 281d19 30231e", "6b5b55 fff6f3 f5ded6 5e4e49 ede0dc 58504d 77593b ffd5af 65492c 37312f 655d5b b9b0ad fff8f6 fff1ec feeae3 fae4dd f6ddd5"],
  "stille": ["d5c2c6 4a3d40 514347 dfcbcf 413a3b c8bdbe ffebfb f8d9f6 614a61 ede3e4 b1a9aa 4c4647 130d0e 191113 21171a 271d20 2f2226", "6a5b5e fff5f6 f2dde1 5c4e51 ebe0e1 575051 6f576f f8d9f6 614a61 363132 645d5e b9b0b1 fff8f8 fff0f2 fce9ed f7e3e7 f3dde2"],
};
// "luci" è la scena disegnata dell'apertura; gli altri due sono registrazioni di pubblico dominio, intere, in audio/.
const BRANI = {
  luci: { titolo: "Kalulu", artista: "", tinta: "#d9583a", ombra: "#3a1420" },
  caruso: { titolo: "La donna è mobile", artista: "Enrico Caruso", album: "Rigoletto", anno: 1908, durata: 130, suono: "audio/caruso.mp3", tinta: "#c8923e", ombra: "#281d0c" },
  stille: { titolo: "Stille Nacht", artista: "Ernestine Schumann-Heink", album: "Victor 88138", anno: 1911, durata: 88, suono: "audio/stille.mp3", tinta: "#8d97a8", ombra: "#14171d" },
};
// I brani inventati dell'app (src/demo.rs): copertina disegnata, nessun suono. Servono alle scene di js/novita.js, ognuno con la sua tavolozza.
const FINTI = [
  ["notte", "Luci di mezzanotte", "Midnight Lights", "Vera Nova", "#d9583a", "#3a1420", "luci"], ["onde", "Onde lente", "Slow Waves", "Marea", "#2f8fb5", "#10263f", "s3"],
  ["neon", "Neon", "Neon", "Quartiere 9", "#9b4de0", "#1d1040", "s0"], ["stagione", "Fuori stagione", "Out of Season", "Alba Conti", "#d8a13a", "#4a2a10", "s7"],
  ["vetro", "Vetro", "Glass", "I Satelliti", "#3aa77a", "#0f2e2a", "s4"], ["corri", "Corri piano", "Run Softly", "Leo Brando", "#d6457a", "#36102e", "s10"],
  ["agosto", "Pioggia d’agosto", "August Rain", "Marea", "#5b78d6", "#151d45", "s1"], ["treno", "Ultimo metrò", "Last Train", "Quartiere 9", "#c9c14a", "#36350f", "s6"],
  ["mappa", "Senza mappa", "No Map", "Vera Nova", "#e07b4a", "#40190f", "s8"], ["cobalto", "Blu cobalto", "Cobalt Blue", "Nadir", "#3557d1", "#0d1238", "s2"],
  ["respira", "Respira", "Breathe", "Alba Conti", "#58b89a", "#12352f", "s4"], ["domenica", "Domenica", "Sunday", "I Satelliti", "#b85ac4", "#2f1238", "s0"],
];
for (const [k, titolo, en, artista, tinta, ombra, tavola] of FINTI) { BRANI["f-" + k] = { titolo, en, artista, tinta, ombra, finto: true }; SCHEMI["f-" + k] = SCHEMI[tavola]; }
// I dodici colori tra cui si sceglie nell'app.
const SEMI = ["#7a5af0", "#5c6bc0", "#2196f3", "#00acc1", "#009688", "#43a047", "#9e9d24", "#f9a825", "#f4511e", "#e53935", "#ec407a", "#8d6e63"];
window.K = { RUOLI, SCHEMI, BRANI, SEMI };
})();
