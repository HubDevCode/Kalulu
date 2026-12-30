//! "Mi piace" e "non mi piace", qui e su YouTube Music. Quello che non parte resta in attesa della rete.

use kalulu_lang::tr;
use kalulu_data::{Data, Result, Sort};
use kalulu_home::filter::{block_song, unblock_song};
use kalulu_youtube::pages::{MAX_PAGES, Song};
use kalulu_youtube::{Error, Vote, YouTube};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const PENDING: &str = "voti in attesa";
/// Mi piace messi qui che non si vogliono mandare a YouTube.
const HELD: &str = "voti solo qui";
/// Dopo questo tempo un voto mandato si vede anche nella lista di YouTube.
const SETTLED_MS: i64 = 10 * 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Choice {
    Like,
    Dislike,
    None,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Pending {
    choice: Choice,
    /// Quando è partito.
    sent: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VotesOptions {
    /// Tiene uguali le due liste.
    pub sync: bool,
    /// I "mi piace" messi qui vanno anche su YouTube Music.
    pub likes_to_youtube: bool,
}

impl Default for VotesOptions {
    fn default() -> Self {
        Self {
            sync: true,
            likes_to_youtube: true,
        }
    }
}

trait Remote: Send + Sync {
    fn signed_in(&self) -> bool;
    fn vote(&self, id: &str, vote: Vote) -> Result<(), Error>;
    /// Tutta la lista, dal più recente.
    fn liked(&self) -> Result<Vec<Song>, Error>;
}

impl Remote for YouTube {
    fn signed_in(&self) -> bool {
        self.is_authenticated()
    }
    fn vote(&self, id: &str, vote: Vote) -> Result<(), Error> {
        YouTube::vote(self, id, vote)
    }
    fn liked(&self) -> Result<Vec<Song>, Error> {
        let mut pages = 0;
        let songs = self.playlist_songs("LM", |_| {
            pages += 1;
            true
        })?;
        // Con una lista tronca sembrerebbero tolti tutti i brani che mancano.
        if pages > MAX_PAGES {
            Err(Error::Unexpected(tr("too many likes").into()))
        } else {
            Ok(songs)
        }
    }
}

type OnVote = Box<dyn Fn(&str, bool) + Send + Sync>;

/// Copiarlo costa poco: le copie sono la stessa cosa.
#[derive(Clone)]
pub struct Votes(Arc<Inner>);

struct Inner {
    remote: Box<dyn Remote>,
    data: Data,
    options: Mutex<VotesOptions>,
    on_vote: OnVote,
    /// Un invio o una lettura alla volta.
    busy: Mutex<()>,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

impl Votes {
    /// `on_vote` sa di ogni gesto di chi ascolta: serve a mandarlo anche a Spotify.
    pub fn new(
        youtube: YouTube,
        data: Data,
        on_vote: impl Fn(&str, bool) + Send + Sync + 'static,
    ) -> Self {
        Self::with(Box::new(youtube), data, Box::new(on_vote))
    }

    fn with(remote: Box<dyn Remote>, data: Data, on_vote: OnVote) -> Self {
        Self(Arc::new(Inner {
            remote,
            data,
            options: Mutex::default(),
            on_vote,
            busy: Mutex::new(()),
        }))
    }

    pub fn set_options(&self, options: VotesOptions) {
        *self.0.options.lock().unwrap() = options;
        self.flush_later();
    }

    /// Salva subito qui e manda il voto in un altro thread.
    pub fn set_liked(&self, song: &Song, liked: bool) -> Result<()> {
        let data = &self.0.data;
        data.set_liked(song, liked)?;
        if liked {
            unblock_song(data, &song.id)?;
        }
        (self.0.on_vote)(&song.id, liked);
        self.queue(song, if liked { Choice::Like } else { Choice::None })
    }

    /// "Mi piace" già salvati qui con la loro data, che i servizi collegati non sanno ancora. Parte prima il primo.
    pub fn announce(&self, songs: &[Song]) -> Result<()> {
        for song in songs {
            (self.0.on_vote)(&song.id, true);
            self.remember(song, Choice::Like)?;
        }
        self.flush_later();
        Ok(())
    }

    /// Tanti "mi piace" insieme; il primo resta in cima. Dà quanti sono nuovi.
    pub fn like_all(&self, songs: &[Song]) -> Result<usize> {
        let (mut new, mut seen) = (0, HashSet::new());
        let once: Vec<&Song> = songs.iter().filter(|s| seen.insert(&s.id)).collect();
        for song in once.into_iter().rev() {
            if !self.0.data.is_liked(&song.id)? {
                self.0.data.set_liked(song, true)?;
                unblock_song(&self.0.data, &song.id)?;
                (self.0.on_vote)(&song.id, true);
                self.remember(song, Choice::Like)?;
                new += 1;
            }
        }
        self.flush_later();
        Ok(new)
    }

    /// Un brano che non piace non si mostra più e non si suona da solo.
    /// "Mi piace" già salvati da un'altra parte, come una libreria importata: resta da dirli a YouTube.
    pub fn send_likes(&self, songs: &[Song]) -> Result<()> {
        for song in songs.iter().rev() {
            unblock_song(&self.0.data, &song.id)?;
            (self.0.on_vote)(&song.id, true);
            self.remember(song, Choice::Like)?;
        }
        self.flush_later();
        Ok(())
    }

    pub fn set_disliked(&self, song: &Song, disliked: bool) -> Result<()> {
        let data = &self.0.data;
        if disliked {
            if data.is_liked(&song.id)? {
                data.set_liked(song, false)?;
                (self.0.on_vote)(&song.id, false);
            }
            block_song(data, song)?;
        } else {
            unblock_song(data, &song.id)?;
        }
        self.queue(
            song,
            if disliked {
                Choice::Dislike
            } else {
                Choice::None
            },
        )
    }

    fn queue(&self, song: &Song, choice: Choice) -> Result<()> {
        self.remember(song, choice)?;
        self.flush_later();
        Ok(())
    }

    fn remember(&self, song: &Song, choice: Choice) -> Result<()> {
        let (data, id) = (&self.0.data, song.id.as_str());
        if kalulu_youtube::elsewhere::is_unknown(id) {
            return Ok(());
        }
        let held = data.get::<i64>(HELD, id)?.is_some();
        let hold = choice == Choice::Like && !self.0.options.lock().unwrap().likes_to_youtube;
        if hold {
            data.put(HELD, id, &now())?;
            return data.delete(PENDING, Some(id));
        }
        data.delete(HELD, Some(id))?;
        // YouTube non ha mai saputo di questo "mi piace": non c'è niente da togliere.
        if held && choice == Choice::None {
            return Ok(());
        }
        data.put(PENDING, id, &Pending { choice, sent: None })
    }

    fn flush_later(&self) {
        let votes = self.clone();
        std::thread::spawn(move || votes.flush());
    }

    /// Manda i voti in attesa. Si richiama quando torna la rete o si fa l'accesso.
    pub fn flush(&self) -> Result<(), Error> {
        let _busy = self.0.busy.lock().unwrap();
        self.send_pending()
    }

    fn send_pending(&self) -> Result<(), Error> {
        let inner = &self.0;
        if !inner.options.lock().unwrap().sync || !inner.remote.signed_in() {
            return Ok(());
        }
        let pending: Vec<(String, Pending)> = inner.data.all(PENDING).unwrap_or_default();
        for (id, pending) in pending.into_iter().filter(|p| p.1.sent.is_none()) {
            let vote = match pending.choice {
                Choice::Like => Vote::Like,
                Choice::Dislike => Vote::Dislike,
                Choice::None => Vote::None,
            };
            match inner.remote.vote(&id, vote) {
                // Un brano rifiutato non blocca gli altri.
                Err(e) if e.is_network() || matches!(e, Error::SignedOut) => return Err(e),
                _ => {}
            }
            // Intanto può essere cambiato di nuovo.
            let same = |p: &Pending| p.choice == pending.choice && p.sent.is_none();
            if inner
                .data
                .get::<Pending>(PENDING, &id)
                .ok()
                .flatten()
                .as_ref()
                .is_some_and(same)
            {
                if pending.choice == Choice::Dislike {
                    inner.data.delete(PENDING, Some(&id)).ok();
                } else {
                    inner
                        .data
                        .put(
                            PENDING,
                            &id,
                            &Pending {
                                sent: Some(now()),
                                ..pending
                            },
                        )
                        .ok();
                }
            }
        }
        Ok(())
    }

    /// Manda i voti e poi rilegge la lista di YouTube: quello che è cambiato là cambia anche qui.
    pub fn sync(&self) -> Result<(), Error> {
        let inner = &self.0;
        if !inner.options.lock().unwrap().sync || !inner.remote.signed_in() {
            return Ok(());
        }
        let _busy = inner.busy.lock().unwrap();
        self.send_pending()?;
        let remote = inner.remote.liked()?;
        self.merge(&remote).ok();
        Ok(())
    }

    fn merge(&self, remote: &[Song]) -> Result<()> {
        let data = &self.0.data;
        let there: HashSet<&str> = remote.iter().map(|s| s.id.as_str()).collect();
        let mut pending: HashMap<String, Pending> = data.all(PENDING)?.into_iter().collect();
        for id in &there {
            data.delete(HELD, Some(id))?;
        }
        // Un voto è arrivato quando la lista gli dà ragione, o quando ha avuto tutto il tempo per farlo.
        let limit = now() - SETTLED_MS;
        let done = |id: &str, p: &Pending| {
            let agrees = (p.choice == Choice::Like) == there.contains(id);
            p.sent.is_some_and(|sent| agrees || sent < limit)
                || p.sent.is_none() && agrees && p.choice != Choice::Dislike
        };
        for (id, _) in pending.extract_if(|id, p| done(id, p)) {
            data.delete(PENDING, Some(&id))?;
        }
        let held: HashSet<String> = data.all::<i64>(HELD)?.into_iter().map(|h| h.0).collect();
        let local = data.liked_songs(Sort::Added)?;
        for stored in &local {
            let id = stored.song.id.as_str();
            let keep = there.contains(id)
                || held.contains(id)
                || pending.contains_key(id)
                || stored.is_local;
            if !keep {
                data.set_liked(&stored.song, false)?;
            }
        }
        // I nuovi prendono un'ora che li mette nello stesso ordine di YouTube.
        let times: HashMap<&str, i64> = local
            .iter()
            .filter_map(|s| Some((s.song.id.as_str(), s.liked_at?)))
            .collect();
        let mut last = now();
        for song in remote.iter().filter(|s| !pending.contains_key(&s.id)) {
            if let Some(at) = times.get(song.id.as_str()) {
                last = *at;
                continue;
            }
            last -= 1;
            data.set_liked_at(song, Some(last))?;
            unblock_song(data, &song.id)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalulu_home::filter::blocked_songs;

    #[derive(Default)]
    struct Fake {
        sent: Mutex<Vec<(String, Vote)>>,
        liked: Mutex<Vec<Song>>,
        out: Mutex<bool>,
    }

    impl Remote for Arc<Fake> {
        fn signed_in(&self) -> bool {
            !*self.out.lock().unwrap()
        }
        fn vote(&self, id: &str, vote: Vote) -> Result<(), Error> {
            self.sent.lock().unwrap().push((id.into(), vote));
            Ok(())
        }
        fn liked(&self) -> Result<Vec<Song>, Error> {
            Ok(self.liked.lock().unwrap().clone())
        }
    }

    fn songs(ids: &str) -> Vec<Song> {
        ids.chars()
            .map(|c| Song {
                id: c.into(),
                title: c.into(),
                ..Default::default()
            })
            .collect()
    }

    fn scene() -> (Votes, Arc<Fake>, Data) {
        let (fake, data) = (Arc::new(Fake::default()), Data::in_memory().unwrap());
        *fake.out.lock().unwrap() = true;
        (
            Votes::with(Box::new(fake.clone()), data.clone(), Box::new(|_, _| {})),
            fake,
            data,
        )
    }

    fn liked(data: &Data) -> String {
        data.liked_songs(Sort::Added)
            .unwrap()
            .iter()
            .map(|s| s.song.id.as_str())
            .collect()
    }

    #[test]
    fn i_voti_partono_quando_si_puo() {
        let (votes, fake, data) = scene();
        let [a, b, c] = &songs("abc")[..] else {
            panic!()
        };
        votes.set_liked(a, true).unwrap();
        votes.set_liked(b, true).unwrap();
        votes.set_liked(b, false).unwrap();
        votes.set_disliked(c, true).unwrap();
        *fake.out.lock().unwrap() = false;
        votes.flush().unwrap();
        let mut sent = fake.sent.lock().unwrap().clone();
        sent.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            sent,
            [
                ("a".into(), Vote::Like),
                ("b".into(), Vote::None),
                ("c".into(), Vote::Dislike)
            ]
        );
        assert_eq!(blocked_songs(&data).unwrap().len(), 1);
        // Appena mandato, YouTube può non mostrarlo ancora: non si toglie.
        votes.sync().unwrap();
        assert_eq!(liked(&data), "a");
        assert_eq!(fake.sent.lock().unwrap().len(), 3);
    }

    #[test]
    fn quelli_arrivati_da_una_copia_non_spariscono() {
        let (votes, fake, data) = scene();
        let new = songs("ab");
        for (i, song) in new.iter().enumerate() {
            data.set_liked_at(song, Some(10 + i as i64)).unwrap();
        }
        votes.announce(&new).unwrap();
        *fake.out.lock().unwrap() = false;
        votes.sync().unwrap();
        let all = data.liked_songs(Sort::Added).unwrap();
        assert_eq!(all.iter().map(|s| s.liked_at).collect::<Vec<_>>(), [Some(11), Some(10)]);
        assert_eq!(fake.sent.lock().unwrap().len(), 2);
    }

    #[test]
    fn la_lista_segue_youtube() {
        let (votes, fake, data) = scene();
        *fake.out.lock().unwrap() = false;
        for (i, song) in songs("yx").iter().enumerate() {
            data.set_liked_at(song, Some(1000 + 100 * i as i64))
                .unwrap();
        }
        votes.set_options(VotesOptions {
            likes_to_youtube: false,
            sync: true,
        });
        votes.set_liked(&songs("h")[0], true).unwrap();
        *fake.liked.lock().unwrap() = songs("nxm");
        votes.sync().unwrap();
        // "y" è stato tolto là; "h" è solo nostro; "n" e "m" stanno intorno a "x" come nella lista.
        let mut order = liked(&data);
        order.retain(|c| c != 'h');
        assert_eq!(order, "nxm");
        assert!(data.is_liked("h").unwrap());
        votes.set_liked(&songs("h")[0], false).unwrap();
        votes.flush().unwrap();
        assert!(fake.sent.lock().unwrap().is_empty());
    }
}
