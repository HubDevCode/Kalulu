use super::*;
use crate::matching::Step;
use crate::model::Artist;
use crate::resolver::Finder;
use kalulu_youtube::pages::ArtistRef;

fn track(n: usize) -> Track {
    let artists = vec![Artist {
        name: "Mina".into(),
        ..Default::default()
    }];
    Track {
        id: format!("sp{n}"),
        name: format!("Canzone {n}"),
        artists,
        duration_ms: 200_000,
        ..Default::default()
    }
}

fn song(n: usize) -> Song {
    let artists = vec![ArtistRef {
        id: None,
        name: "Mina".into(),
    }];
    Song {
        id: format!("yt{n}"),
        title: format!("Canzone {n}"),
        artists,
        duration: Some(200),
        ..Default::default()
    }
}

fn number(text: &str) -> usize {
    text.rsplit(' ').next().unwrap().parse().unwrap()
}

#[derive(Default)]
struct Net {
    /// Dal più recente.
    liked: Mutex<Vec<Entry>>,
    added: Mutex<Vec<String>>,
    removed: Mutex<Vec<String>>,
    error: Mutex<Option<Error>>,
    searches: Mutex<usize>,
    pages: Mutex<usize>,
    /// Brani che YouTube non ha, e brani per cui non risponde.
    missing: Mutex<Vec<usize>>,
    failing: Mutex<Vec<usize>>,
    wrong: Mutex<bool>,
}

impl Net {
    fn check(&self) -> Result<()> {
        self.error.lock().unwrap().clone().map_or(Ok(()), Err)
    }

    fn like(&self, numbers: &[usize]) {
        let mut liked = self.liked.lock().unwrap();
        for n in numbers {
            let at = format!("2026-01-01T00:{:02}:{:02}Z", n / 60 % 60, n % 60);
            let uri = Some(track(*n).uri());
            liked.insert(
                0,
                Entry {
                    uri,
                    added_at: Some(at),
                    track: Some(track(*n)),
                    ..Default::default()
                },
            );
        }
    }

    fn unlike(&self, n: usize) {
        self.liked
            .lock()
            .unwrap()
            .retain(|e| e.track.as_ref().unwrap().id != track(n).id);
    }
}

impl Remote for Net {
    fn liked(&self, offset: u32) -> Result<Page<Entry>> {
        self.check()?;
        *self.pages.lock().unwrap() += 1;
        let liked = self.liked.lock().unwrap();
        let items: Vec<Entry> = liked
            .iter()
            .skip(offset as usize)
            .take(50)
            .cloned()
            .collect();
        let end = offset as usize + items.len();
        Ok(Page {
            total: Some(liked.len() as u32),
            next: (end < liked.len()).then_some(end as u32),
            items,
        })
    }
    fn find(&self, text: &str) -> Result<Vec<Track>> {
        self.check()?;
        *self.searches.lock().unwrap() += 1;
        let found = track(number(text));
        let wrong = Track {
            name: "Un'altra".into(),
            duration_ms: 95_000,
            ..found.clone()
        };
        Ok(vec![if *self.wrong.lock().unwrap() {
            wrong
        } else {
            found
        }])
    }
    fn add(&self, uris: &[String]) -> Result<()> {
        self.check()?;
        self.added.lock().unwrap().extend_from_slice(uris);
        for uri in uris {
            let n = number(&uri.replace("track:sp", " "));
            self.unlike(n);
            self.like(&[n]);
        }
        Ok(())
    }
    fn remove(&self, uris: &[String]) -> Result<()> {
        self.check()?;
        self.removed.lock().unwrap().extend_from_slice(uris);
        uris.iter()
            .for_each(|uri| self.unlike(number(&uri.replace("track:sp", " "))));
        Ok(())
    }
}

impl Finder for Net {
    fn search(&self, step: &Step) -> std::result::Result<Vec<Song>, String> {
        let n = number(&step.text);
        if self.failing.lock().unwrap().contains(&n) {
            return Err("rete".into());
        }
        Ok(if self.missing.lock().unwrap().contains(&n) {
            vec![]
        } else {
            vec![song(n)]
        })
    }
    fn song(&self, id: &str) -> std::result::Result<Option<Song>, String> {
        Ok(Some(song(id.trim_start_matches("yt").parse().unwrap())))
    }
}

struct Scene {
    core: Core,
    net: Arc<Net>,
    data: Data,
}

fn open(net: Arc<Net>, data: Data) -> Scene {
    let state = State {
        options: Options {
            push: true,
            pull: true,
        },
        memory: data.get(LIKED, "").unwrap().unwrap_or_default(),
        liked: data
            .all(LIKED)
            .unwrap()
            .into_iter()
            .filter(|(id, _)| !id.is_empty())
            .collect(),
        outgoing: data.all(OUTGOING).unwrap().into_iter().collect(),
        ..Default::default()
    };
    let core = Core {
        remote: net.clone(),
        resolver: Resolver::new(net.clone(), data.clone()),
        data: data.clone(),
        on_change: Box::new(|_, _| {}),
        state: Mutex::new(state),
        listeners: Mutex::default(),
    };
    core.adopt(Link::Connected("io".into()));
    Scene { core, net, data }
}

fn scene() -> Scene {
    open(Arc::default(), Data::in_memory().unwrap())
}

impl Scene {
    fn vote(&self, n: usize, liked: bool) {
        self.data.set_liked(&song(n), liked).unwrap();
        self.core.record(&song(n).id, liked);
    }
    fn pull(&self) {
        self.core.pull(false, &mut || {}).unwrap();
    }
    fn added(&self) -> Vec<String> {
        self.net
            .added
            .lock()
            .unwrap()
            .iter()
            .map(|u| u.replace(URI, ""))
            .collect()
    }
    fn removed(&self) -> Vec<String> {
        self.net
            .removed
            .lock()
            .unwrap()
            .iter()
            .map(|u| u.replace(URI, ""))
            .collect()
    }
    fn liked(&self) -> Vec<String> {
        let songs = self.data.liked_songs(kalulu_data::Sort::default()).unwrap();
        let mut ids: Vec<String> = songs.into_iter().map(|s| s.song.id).collect();
        ids.sort();
        ids
    }
    fn pending(&self) -> usize {
        self.core.state().status.pending
    }
}

#[test]
fn un_mi_piace_senza_rete_si_manda_dopo_il_riavvio() {
    let s = scene();
    s.vote(1, true);
    *s.net.error.lock().unwrap() = Some(Error::Offline("rete".into()));
    assert!(matches!(s.core.flush(), Err(Error::Offline(_))));
    assert_eq!(s.pending(), 1);
    let s = open(s.net, s.data);
    *s.net.error.lock().unwrap() = None;
    assert_eq!(s.pending(), 1);
    s.core.flush().unwrap();
    s.core.flush().unwrap();
    assert_eq!((s.added(), s.pending()), (vec!["sp1".into()], 0));
}

#[test]
fn i_gesti_opposti_si_annullano() {
    let s = scene();
    s.vote(2, true);
    s.vote(2, false);
    s.core.flush().unwrap();
    s.vote(3, true);
    s.vote(3, true);
    s.core.flush().unwrap();
    s.vote(3, false);
    s.vote(3, true);
    s.core.flush().unwrap();
    assert_eq!((s.added(), s.removed().len()), (vec!["sp3".into()], 0));
    s.vote(3, false);
    s.core.flush().unwrap();
    assert_eq!(s.removed(), ["sp3"]);
    assert_eq!(*s.net.searches.lock().unwrap(), 1);
}

#[test]
fn un_altro_account_non_riceve_niente() {
    let s = scene();
    s.net.like(&[5]);
    s.pull();
    *s.net.error.lock().unwrap() = Some(Error::Unavailable(503));
    s.vote(1, true);
    s.core.flush().unwrap_err();
    *s.net.error.lock().unwrap() = None;
    s.core.adopt(Link::Paused);
    s.core.flush().unwrap();
    assert_eq!(
        (s.added().len(), s.pending()),
        (0, 1),
        "senza accesso si aspetta"
    );
    s.core.adopt(Link::Connected("altro".into()));
    s.core.flush().unwrap();
    assert_eq!((s.added().len(), s.pending()), (0, 0));
    assert_eq!(s.liked(), ["yt1", "yt5"]);
    s.core.adopt(Link::Disconnected);
    s.vote(5, false);
    assert_eq!(s.pending(), 0);
}

#[test]
fn si_manda_solo_quello_che_e_sicuro() {
    let s = scene();
    *s.net.wrong.lock().unwrap() = true;
    s.vote(8, true);
    s.core.flush().unwrap();
    assert_eq!(
        (
            s.added().len(),
            s.pending(),
            s.core.state().status.not_found
        ),
        (0, 0, 1)
    );
    *s.net.wrong.lock().unwrap() = false;
    s.core.retry_not_found();
    s.core.flush().unwrap();
    assert_eq!(s.added(), ["sp8"]);
    // Un brano senza durata si completa prima di cercarlo.
    let bare = Song {
        duration: None,
        ..song(7)
    };
    assert_eq!(s.core.find_on_spotify(&bare).unwrap().unwrap().id, "sp7");
    // L'abbinamento trovato così vale anche nell'altro verso.
    assert_eq!(
        s.core.resolver.known("sp7").unwrap().song().unwrap().id,
        "yt7"
    );
}

#[test]
fn porta_qui_i_brani_nuovi_e_non_rimanda_niente() {
    let s = scene();
    s.net.like(&[1, 2, 3, 4]);
    s.net.missing.lock().unwrap().push(2);
    s.data.put(DISLIKED, "yt4", &song(4)).unwrap();
    s.pull();
    assert_eq!(s.liked(), ["yt1", "yt3"]);
    s.core.flush().unwrap();
    assert!(s.added().is_empty());
    let dates: Vec<_> = [1, 3]
        .map(|n| s.data.song(&song(n).id).unwrap().unwrap().liked_at)
        .into();
    assert!(dates[0] < dates[1], "si tengono le date di Spotify");
    // Se non è cambiato niente si legge solo la prima pagina.
    let pages = *s.net.pages.lock().unwrap();
    s.pull();
    assert_eq!(*s.net.pages.lock().unwrap(), pages + 1);
}

#[test]
fn porta_qui_anche_i_brani_tolti_da_spotify_ma_non_li_rimanda() {
    let s = scene();
    s.net.like(&[1, 2]);
    s.net.missing.lock().unwrap().push(2);
    for entry in s.net.liked.lock().unwrap().iter_mut() {
        entry.track.as_mut().unwrap().playable = Some(false);
    }
    s.pull();
    assert_eq!(s.liked(), ["yt1"]);
    // Un brano di qui abbinato a uno tolto: se ne cerca uno che si può ancora ascoltare.
    let gone = Track { id: "tolto".into(), playable: Some(false), ..track(6) };
    s.core.resolver.resolve(&gone);
    s.vote(6, true);
    s.core.flush().unwrap();
    assert_eq!(s.added(), ["sp6"]);
}

#[test]
fn toglie_solo_quello_che_e_sparito_da_spotify() {
    let s = scene();
    s.data.set_liked(&song(999), true).unwrap();
    s.net.like(&(1..=120).collect::<Vec<_>>());
    s.pull();
    assert_eq!(s.liked().len(), 121);
    for n in 1..=100 {
        s.net.unlike(n);
    }
    s.pull();
    assert_eq!(s.liked().len(), 21);
    assert!(s.removed().is_empty() && s.added().is_empty());
}

#[test]
fn un_importazione_interrotta_riprende() {
    let s = scene();
    s.net.like(&[1, 2]);
    s.net.failing.lock().unwrap().push(1);
    s.pull();
    assert_eq!(s.liked(), ["yt2"]);
    s.net.failing.lock().unwrap().clear();
    s.pull();
    assert_eq!(s.liked(), ["yt1", "yt2"]);
}

#[test]
fn un_brano_di_spotify_piace_e_smette_di_piacere() {
    let s = scene();
    s.core.set_liked(&track(6), true).unwrap();
    s.pull();
    assert_eq!(
        (s.added(), s.liked()),
        (vec!["sp6".into()], vec!["yt6".to_owned()])
    );
    s.core.set_liked(&track(6), false).unwrap();
    assert_eq!((s.removed(), s.liked().len()), (vec!["sp6".into()], 0));
}

#[test]
fn ordina_la_lista_di_youtube_con_le_date_di_spotify() {
    let s = scene();
    let mut mixed: Vec<usize> = (1..=30).map(|n| n * 7 % 31).collect();
    s.net.like(&(1..=30).collect::<Vec<_>>());
    s.pull();
    mixed.insert(0, 99);
    let recency: Vec<String> = mixed.iter().map(|n| song(*n).id).collect();
    let shown = s.core.order(&recency, &HashMap::new());
    let expected: Vec<String> = std::iter::once(99)
        .chain((1..=30).rev())
        .map(|n| song(n).id)
        .collect();
    assert_eq!(shown, expected);
}

#[test]
fn il_thread_sincronizza_da_solo() {
    let net: Arc<Net> = Arc::default();
    let data = Data::in_memory().unwrap();
    net.like(&[1]);
    let resolver = Resolver::new(net.clone(), data.clone());
    let options = Options {
        push: true,
        pull: true,
    };
    let likes = Likes::new(
        net.clone(),
        resolver,
        data.clone(),
        options,
        Box::new(|_, _| {}),
    );
    likes.set_link(Link::Connected("io".into()));
    data.set_liked(&song(2), true).unwrap();
    likes.voted("yt2", true);
    likes.sync_now();
    let events = likes.subscribe();
    while likes.status().result.is_none() {
        events.recv_timeout(Duration::from_secs(10)).unwrap();
    }
    assert!(likes.status().result.unwrap().is_ok());
    assert_eq!(*net.added.lock().unwrap(), ["spotify:track:sp2"]);
    assert!(data.is_liked("yt1").unwrap() && likes.is_liked("sp1") && likes.is_liked("sp2"));
}
