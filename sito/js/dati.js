/* Brani e colori. Le tavolozze sono quelle di Material 3 (specifica 2025) con le regole di src/theme.rs,
   calcolate una volta dai colori delle copertine: prima quella scura, poi quella chiara. */
(() => {
const RUOLI = "primary on-primary primary-container on-primary-container secondary-container on-secondary-container tertiary tertiary-container on-tertiary-container on-surface on-surface-variant outline-variant surface low container high highest".split(" ");
const SCHEMI = {
  "scimmie": ["88522c fff7f4 fbb486 61320f ffdbc7 674c3a 6a5f27 f8e9a3 60551e 3d3028 6c5c52 c2aea3 fff8f5 fff1ea feeae0 f9e4d9 f5ded2", "
"],
  "zitto": ["62588a fdf7ff cbbff8 433969 e7dff8 544f64 7a5273 f7c5eb 623d5c 34313a 615d68 b5b0bb fdf8fe f7f2fa f1ecf6 ece6f1 e6e0ec", "
"],
  "leggero": ["376386 f6f9ff a8d3fb 19496b d4e4f6 445362 5b5b85 cccafb 42426a 2d3339 596067 acb2ba f8f9fd f1f4f9 eaeef5 e4e8f0 dde3eb", "
"],
  "ascensore": ["9b4000 fff0ea ff7a2b 401600 ffc69e 713800 7a5500 f7b21f 4f3600 4a2506 7f512e dba177 fff8f6 fff1eb feeae1 f9e4db f5ded4", "
"],
  "papera": ["a01e95 ffeef7 fd74e9 52004c f5bfff 6d2783 1059b6 89b0ff 002f68 3f2446 705176 c6a1cb fff7f9 fef0f6 f9eaf1 f4e4ec efdee7", "
"],
  "cifra": ["1d6874 edfcff a4e8f5 005762 cde7ed 3e565a 436181 b8d7fd 2d4b6a 2a3436 576163 a9b4b6 f6fafb eff5f6 e8eff1 e1eaec dae4e7", "
"],
  "indagini": ["1a696c e2feff a8eff1 005b5e cce8e8 3d5657 3c637e b1d9f8 244d67 2a3435 566161 a9b4b4 f6fafa eef5f5 e7efef e1eaea d9e5e5", "
"],
  "carta": ["814f70 fff7f8 fcbce2 653655 fbdaeb 634b59 6c567f e9cdfd 57426a 3a2f35 695b62 beadb5 fff8f9 fff0f5 faeaf0 f5e4eb f0dee6", "
"],
  "gufo": ["705900 fff2d4 fdcc00 584500 fae44d 5c5200 586100 ecfb6d 575f00 352f00 645c25 b9ae6e fff8f0 fbf3e4 f6eddd f0e7d6 ebe1ce", "
"],
  "caruso": ["7d581d fff8f2 fecc85 644206 fadebc 624f34 86523a feba9b 643620 3a3125 695d4f beb09f fff8f4 fff1e4 faecdd f5e6d6 f0e0ce", "
"],
  "luci": ["ff8f75 5f0f00 ff7858 4a0900 84222b ffc1c0 e8aaff e097fd 520c71 ffdedd dd9a9a 6c393a 130d0b 1a110f 221715 291d1a 30231f", "ad2a0a ffefec ff7858 4a0900 ffc3c2 85232c 803f9d e097fd 520c71 4e2122 834c4d df9c9c fff8f6 fff0ed ffe9e5 fae3de f6ddd8"],
  "onde": ["a3cce3 194557 2e576b c1e9ff 2a3e48 adc2cf ced9ff bdcbf8 354368 dee7ed a4acb2 41494e 0b0f11 0f1417 141a1e 1a2124 1f272b", "2a657f f3faff a4dcfa 074f68 d0e6f3 41545f 515e85 bdcbf8 354368 2b3438 586065 abb3b9 f7fafd f0f4f8 e9eff3 e2e9ee dbe4ea"],
  "neon": ["ce96ff 48007a c483ff 370060 6b2784 f2bfff ff959e fe7e8c 570016 fadcff c29fca 5a3e62 100d11 151218 1c181f 221e25 29242c", "812bc8 fbefff c483ff 370060 f3c0ff 6c2885 a03645 ff909a 65071e 3f2447 6f5177 c4a1cc fff7fd faf1f9 f4ebf5 efe5ef e9dfeb"],
  "stagione": ["e5c187 543c0e 684e1f ffdfad 483920 d3bc9a ffcdb3 fdbb97 63371c f2e3d1 b6a998 504739 110e08 18130b 1f1910 251f15 2c2519", "7a591b fff8f2 face84 614405 f8dfbb 604f34 855336 fdbb97 63371c 393125 685e4f bdb09f fff8f3 fef2e4 f9ecdd f4e6d6 efe0ce"],
  "vetro": ["a3d1b7 1d4835 305b46 bfeed3 2b4035 adc5b6 d3fbff b5eff6 1f5b61 dee8df a3aea6 414a44 0b0f0d 0f1511 141b17 1a211d 1f2822", "2f6a4f e6ffee b2f0ce 205c42 d0e9d8 41574a 2d676d b5eff6 1f5b61 2b352f 58615b aab4ad f7faf5 eff5ef e8f0e9 e2eae3 dbe5dd"],
  "corri": ["ff89ac 62002d ff709f 4c0022 7d205d ffbede a9a0ff 9a90fe 1a0073 ffdceb d39bb7 653a52 130d0e 191113 211719 281d1f 2f2225", "ae1d5a ffeff1 ff709f 4c0022 ffbfdf 7e215e 574cb5 afa6ff 2b1a88 492138 7b4d66 d59db9 fff8f8 fff0f2 fce9ec f8e3e6 f3dde1"],
  "pioggia": ["92aaff 002778 7e9cff 001c5e 3539a1 cbccff ffb0f1 fd99ee 651161 e4e3ff a6a7d5 42446c 0d0e12 121318 181920 1e1f26 24252e", "004edc f1f2ff 7e9cff 001c5e cdceff 353aa1 8f3988 fd99ee 651161 292b51 565881 a8a9d7 fbf8fe f4f3fb eeedf6 e8e7f1 e2e1ed"],
  "metro": ["fffadf 666100 fcf000 5e5900 735c00 fff7e9 ffd177 ffbf2a 573e00 fce49e bfa96a 564610 0f0e08 14140c 1b1a10 212015 27261a", "635d00 fff786 fcf000 5e5900 fed33a 5b4900 775600 ffbf2a 573e00 3a2d00 6b5a22 c1ab6b fffbff fef9eb f8f4e3 f2eedd ede8d5"],
  "mappa": ["ff915c 541d00 ff7a34 411500 964900 fff6f2 fdb325 eda611 462e00 ffdfcd d99e77 683d1e 130d0a 1a110e 211713 281d18 30231d", "9d3d00 fff0ea ff7a34 411500 ffc6a1 733700 7b5400 eda611 462e00 4a2507 7f502f dca079 fff8f6 fff1ec feeae2 f9e4dc f5ded4"],
  "cobalto": ["96a9ff 002380 839bff 001a64 3a38a0 cdccff ffa7eb f993e5 610a5a e5e3ff a8a7d5 44446c 0d0e12 121318 181920 1e1f26 24252e", "0d49e5 f2f1ff 839bff 001a64 cecdff 3a38a1 913984 f993e5 610a5a 2b2b51 585881 aaa9d7 fbf8fe f4f2fb eeedf6 e8e7f1 e2e1ed"],
  "respira": ["9fd1be 17483a 2c5b4c bbeeda 294038 abc5ba ddf8ff b7effb 215b66 dde8e2 a3aea8 404a46 0a0f0d 0e1512 141b18 19211e 1e2824", "286a56 e4fff3 adf0d7 175c49 cee9dc 3f574e 2f6772 b7effb 215b66 2b3530 57615c aab4af f6faf6 eff5f0 e8f0ea e1eae5 dae5df"],
  "domenica": ["f282ff 540062 e771f6 41004c 78226d ffbced ff9782 ff8168 550800 ffdbf3 cd9dbf 613b59 110d11 171217 1e181d 241d24 2b232b", "9721aa ffeefb ed76fc 490055 ffbeee 78236e 9f3a26 ff937d 640e02 45223f 774e6d cf9fc1 fff7fa fcf0f8 f7eaf3 f2e4ee eddee9"],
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
  "elementi": ["ad2911 ffefec ff775d 4c0600 ffc3c4 85222f 7e3f9f da96fc 4f0970 4d2124 834c4f df9c9e fff8f6 fff0ee ffe9e5 fae3df f6ddd8", "
"],
  "insieme": ["1d6874 edfcff aaedfb 025a66 cde7ed 3e565a 436181 b6d4fa 2b4a68 2a3436 576163 a9b4b6 f6fafb eff5f6 e8eff1 e1eaec dae4e7", "
"],
  "lobacevski": ["ae2815 ffefec ff775f 4d0400 ffc2c5 852230 7d40a1 d996fe 4e0972 4d2124 824c4f df9c9f fff8f6 fff0ee fee9e5 fae3df f6ddd9", "
"],
  "nuovamath": ["ae2620 ffefed ff7668 4f0002 ffc2c8 852237 7941a4 d399ff 4a0b76 4d2127 824c53 de9ca2 fff8f7 fff0ee fee9e6 fae3e0 f6ddda", "
"],
  "vaticano": ["7f5074 fff7f9 f8bde8 623759 f8daed 614b5b 695781 e4ceff 54436b 3a2f36 685c63 bdaeb6 fff7f9 fef0f6 f9eaf1 f4e4ec efdee7", "
"];
const BRANI = {
  scimmie: { titolo: "Monkeys Spinning Monkeys", artista: "Kevin MacLeod", tinta: "#d89970", ombra: "#2b1e16" },
  zitto: { titolo: "Sneaky Snitch", artista: "Kevin MacLeod", tinta: "#6b5ca5", ombra: "#151221" },
  leggero: { titolo: "Carefree", artista: "Kevin MacLeod", tinta: "#39709a", ombra: "#0b161e" },
  ascensore: { titolo: "Local Forecast - Elevator", artista: "Kevin MacLeod", tinta: "#be5001", ombra: "#261000" },
  papera: { titolo: "Fluffing a Duck", artista: "Kevin MacLeod", tinta: "#96158c", ombra: "#1e041c" },
  cifra: { titolo: "Cipher", artista: "Kevin MacLeod", tinta: "#29707c", ombra: "#081618" },
  indagini: { titolo: "Investigations", artista: "Kevin MacLeod", tinta: "#3db3b7", ombra: "#0c2324" },
  carta: { titolo: "Wallpaper", artista: "Kevin MacLeod", tinta: "#6a3f5b", ombra: "#150c12" },
  gufo: { titolo: "Night Owl", artista: "Broke For Free", tinta: "#f1c41d", ombra: "#302705" },
  elementi: { titolo: "The Elements", artista: "Tom Lehrer", tinta: "#d5381c", ombra: "#2a0b05" },
  insieme: { titolo: "We Will All Go Together When We Go", artista: "Tom Lehrer", tinta: "#108e9f", ombra: "#031c1f" },
  lobacevski: { titolo: "Lobachevsky", artista: "Tom Lehrer", tinta: "#ed6952", ombra: "#2f1510" },
  nuovamath: { titolo: "New Math", artista: "Tom Lehrer", tinta: "#b73d33", ombra: "#240c0a" },
  vaticano: { titolo: "The Vatican Rag", artista: "Tom Lehrer", tinta: "#793b6e", ombra: "#180b16" },
  caruso: { titolo: "La donna è mobile", artista: "Enrico Caruso", tinta: "#c8923e", ombra: "#281d0c" },
  luci: { titolo: "Luci di mezzanotte", en: "Midnight Lights", artista: "Vera Nova", tinta: "#d9583a", ombra: "#3a1420" },
  onde: { titolo: "Onde lente", en: "Slow Waves", artista: "Marea", tinta: "#2f8fb5", ombra: "#10263f" },
  neon: { titolo: "Neon", artista: "Quartiere 9", tinta: "#9b4de0", ombra: "#1d1040" },
  stagione: { titolo: "Fuori stagione", en: "Off Season", artista: "Alba Conti", tinta: "#d8a13a", ombra: "#4a2a10" },
  vetro: { titolo: "Vetro", en: "Glass", artista: "I Satelliti", tinta: "#3aa77a", ombra: "#0f2e2a" },
  corri: { titolo: "Corri piano", en: "Run Slowly", artista: "Leo Brando", tinta: "#d6457a", ombra: "#36102e" },
  pioggia: { titolo: "Pioggia d’agosto", en: "August Rain", artista: "Marea", tinta: "#5b78d6", ombra: "#151d45" },
  metro: { titolo: "Ultimo metrò", en: "Last Metro", artista: "Quartiere 9", tinta: "#c9c14a", ombra: "#36350f" },
  mappa: { titolo: "Senza mappa", en: "No Map", artista: "Vera Nova", tinta: "#e07b4a", ombra: "#40190f" },
  cobalto: { titolo: "Blu cobalto", en: "Cobalt Blue", artista: "Nadir", tinta: "#3557d1", ombra: "#0d1238" },
  respira: { titolo: "Respira", en: "Breathe", artista: "Alba Conti", tinta: "#58b89a", ombra: "#12352f" },
  domenica: { titolo: "Domenica", en: "Sunday", artista: "I Satelliti", tinta: "#b85ac4", ombra: "#2f1238" },
};
// I dodici colori tra cui si sceglie nell'app.
const SEMI = ["#7a5af0", "#5c6bc0", "#2196f3", "#00acc1", "#009688", "#43a047", "#9e9d24", "#f9a825", "#f4511e", "#e53935", "#ec407a", "#8d6e63"];
window.K = { RUOLI, SCHEMI, BRANI, SEMI };
})();
