//! I dischi che scorrono nella prima pagina della configurazione: hanno fatto la storia del loro genere. Dentro
//! Kalulu ci sono solo gli indirizzi: le copertine si prendono dalla rete come tutte le altre, e senza rete resta il colore.

const PLACE: &str = "https://is1-ssl.mzstatic.com/image/thumb/";

/// Artista, disco e dove sta la copertina.
const RECORDS: [(&str, &str, &str); 30] = [
    ("Queen", "A Night at the Opera", "Music211/v4/dd/86/92/dd86925d-484d-8ee7-3985-ef3264214269/602527644264.jpg"),
    ("Daft Punk", "Discovery", "Music221/v4/fd/4a/77/fd4a77db-0ebc-d043-41a2-f32fa1bb0fb4/dj.qrikkdwj.jpg"),
    ("Bob Marley & The Wailers", "Legend", "Music221/v4/3c/c2/0d/3cc20dcc-8f4e-f060-36dd-7de52a7ec8fe/12UMGIM14712.rgb.jpg"),
    ("The Beatles", "Abbey Road", "Music211/v4/48/53/43/485343e3-dd6a-0034-faec-f4b6403f8108/13UMGIM63890.rgb.jpg"),
    ("Eminem", "The Eminem Show", "Music118/v4/dd/5c/e6/dd5ce621-f7d2-f767-7a08-e7a7eaa7870b/00602537526994.rgb.jpg"),
    ("Fleetwood Mac", "Rumours", "Music124/v4/4d/13/ba/4d13bac3-d3d5-7581-2c74-034219eadf2b/081227970949.jpg"),
    ("Miles Davis", "Kind of Blue", "Music/7f/9f/d6/mzi.vtnaewef.jpg"),
    ("Gorillaz", "Demon Days", "Music125/v4/1c/0f/81/1c0f818a-e458-dd84-6f1b-ccbdf5fe14d6/825646291045.jpg"),
    ("The Clash", "London Calling", "Music115/v4/93/cb/20/93cb201b-154b-7b74-a10b-48fbef9b3281/888880348937.jpg"),
    ("Adele", "21", "Music221/v4/eb/ca/25/ebca2596-cd1e-b295-91a3-771c868d0a79/191404113868.png"),
    ("Michael Jackson", "Thriller", "Music115/v4/32/4f/fd/324ffda2-9e51-8f6a-0c2d-c6fd2b41ac55/074643811224.jpg"),
    ("Pink Floyd", "The Dark Side of the Moon", "Music221/v4/3e/76/b0/3e76b0e3-762b-2286-a019-8afb19cee541/886445635829.jpg"),
    ("Prince", "Purple Rain", "Music211/v4/00/17/f2/0017f24f-e580-b77a-71a8-1bc7b75881bf/603497822065.jpg"),
    ("AC/DC", "Back In Black", "Music115/v4/1e/14/58/1e145814-281a-58e0-3ab1-145f5d1af421/886443673441.jpg"),
    ("Aretha Franklin", "I Never Loved a Man the Way I Love You", "Music124/v4/d1/31/ee/d131eec4-614c-d661-b580-3dc32b8547e8/603497896622.jpg"),
    ("Nirvana", "MTV Unplugged in New York", "Music125/v4/46/24/33/462433f9-ee74-2d60-4538-859826a7bed7/00720642472729.rgb.jpg"),
    ("Lauryn Hill", "The Miseducation of Lauryn Hill", "Music125/v4/09/6b/55/096b55c4-ee8f-23bd-df8f-0ca0821f3028/886446727189.jpg"),
    ("Depeche Mode", "Violator", "Music125/v4/5c/0e/66/5c0e66c0-d383-5641-3ec0-4bdb629c49ad/886445705119.jpg"),
    ("Oasis", "What's the Story Morning Glory", "Music113/v4/04/92/e0/0492e08b-cbcc-9969-9ad6-8f5a0888068c/5051961007107.jpg"),
    ("Bee Gees", "Saturday Night Fever", "Music113/v4/45/db/1d/45db1dac-fe00-3681-b216-266deea6e4cc/17UM1IM26789.rgb.jpg"),
    ("David Bowie", "The Rise and Fall of Ziggy Stardust", "Music114/v4/5f/fa/56/5ffa56c2-ea1f-7a17-6bad-192ff9b6476d/825646124206.jpg"),
    ("Kendrick Lamar", "DAMN.", "Music112/v4/ab/16/ef/ab16efe9-e7f1-66ec-021c-5592a23f0f9e/17UMGIM88793.rgb.jpg"),
    ("Johnny Cash", "At Folsom Prison", "Music115/v4/f3/75/c1/f375c1d8-9666-0119-c54b-f06e9759da5b/886444492690.jpg"),
    ("Coldplay", "Parachutes", "Music221/v4/f5/93/8c/f5938c49-964c-31d1-4b33-78b634f71fb7/190295978075.jpg"),
    ("Marvin Gaye", "What's Going On", "Music112/v4/76/36/2d/76362d74-cb7a-8ef9-104e-cde1d858e9a9/20UMGIM95279.rgb.jpg"),
    ("The Prodigy", "The Fat of the Land", "Music126/v4/96/8b/08/968b08e4-cb2b-54c2-32bb-dba77ad1c2ca/634904912161.png"),
    ("Led Zeppelin", "Led Zeppelin IV", "Music115/v4/5c/15/9b/5c159b27-95ca-b9a7-84e3-28e795fffd39/dj.kvkrpptq.jpg"),
    ("Amy Winehouse", "Back to Black", "Music112/v4/cf/3f/09/cf3f0994-980d-d8ed-088d-ae89af256b73/15UMGIM24224.rgb.jpg"),
    ("Black Sabbath", "Paranoid", "Music125/v4/be/27/91/be279120-2285-16c6-c7ba-9d6643d4a948/075992732727.jpg"),
    ("Radiohead", "OK Computer", "Music116/v4/07/60/ba/0760ba0f-148c-b18f-d0ff-169ee96f3af5/634904078164.png"),
];

/// Artista, disco e indirizzo.
pub(super) fn records() -> impl Iterator<Item = (&'static str, &'static str, String)> {
    RECORDS.iter().map(|(artist, title, at)| (*artist, *title, format!("{PLACE}{at}/300x300bb.jpg")))
}
