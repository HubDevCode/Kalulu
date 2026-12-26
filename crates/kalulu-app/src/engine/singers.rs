//! Gli artisti del brano in ascolto: toccando il nome si apre la pagina, o si sceglie quale.

use kalulu_lang::tr;
use super::*;
use crate::{Bench, Singers};

/// In quante file, e di quanti: mai più di tre, piene in modo che il disegno resti simmetrico.
fn benches(count: usize) -> Vec<usize> {
    match count {
        0 => return Vec::new(),
        1..=2 => return vec![count],
        // Due sopra e il terzo in mezzo, sotto.
        3 => return vec![2, 1],
        _ => {}
    }
    let rows = count.div_ceil(3);
    let mut all = vec![3; rows];
    let mut short = rows * 3 - count;
    // La fila corta da sola sta in mezzo, o in cima se un mezzo non c'è; in coppia stanno ai due capi.
    if short % 2 == 1 {
        all[if rows % 2 == 1 { rows / 2 } else { 0 }] = 2;
        short -= 1;
    }
    let (mut top, mut low) = (0, rows - 1);
    while short > 0 && top < low {
        if all[top] == 3 && all[low] == 3 {
            (all[top], all[low]) = (2, 2);
            short -= 2;
        }
        (top, low) = (top + 1, low - 1);
    }
    all
}

pub(super) fn connect(app: &App) {
    let singers = app.global::<Singers>();
    singers.on_ask(|| with(|e| e.ask_singer()));
    singers.on_open(|id| with(|e| e.open_singer(id.as_str())));
}

/// Il codice con cui l'interfaccia lo chiama: chi non ha una pagina ha solo il nome.
fn key_of(artist: &yt::ArtistRef) -> String {
    artist.id.clone().filter(|id| !id.is_empty()).unwrap_or_else(|| artist.name.clone())
}

impl Engine {
    /// Quelli del brano in ascolto, ognuno una volta.
    fn singers(&self) -> Vec<yt::ArtistRef> {
        let state = self.state.borrow();
        let mut all: Vec<yt::ArtistRef> = Vec::new();
        for artist in state.song.iter().flat_map(|s| &s.artists).filter(|a| !a.name.trim().is_empty()) {
            if !all.iter().any(|a| key_of(a) == key_of(artist)) {
                all.push(artist.clone());
            }
        }
        all
    }

    fn ask_singer(self: &Rc<Self>) {
        let all = self.singers();
        match all.as_slice() {
            [] => {}
            [one] => self.open_singer(&key_of(one)),
            _ => self.show_singers(&all),
        }
    }

    fn show_singers(&self, all: &[yt::ArtistRef]) {
        let people: Vec<Song> = all.iter().map(|a| self.look(&key_of(a), &self.aliases.borrow().resolve(a.id.as_deref(), &a.name), String::new(), None)).collect();
        let rows = benches(people.len());
        let mut rest = people.into_iter();
        let widest = rows.iter().copied().max().unwrap_or(2);
        let models: Vec<Bench> = rows.iter().map(|n| Bench { people: list(rest.by_ref().take(*n).collect()) }).collect();
        self.ui(|app| {
            let singers = app.global::<Singers>();
            singers.set_benches(list(models));
            singers.set_widest(widest as i32);
            app.global::<Nav>().set_dialog(Dialog::Artists);
        });
        for artist in all {
            let (youtube, artist) = (self.youtube.clone(), artist.clone());
            work(move || (key_of(&artist), picture(&youtube, &artist)), |e, (key, url)| {
                if let Some(url) = url {
                    e.covers.borrow_mut().ask(&url, LARGE, true);
                    e.singer_rows(|one| {
                        let mine = one.id == key.as_str() && one.art.is_empty();
                        if mine {
                            one.art = url.as_str().into();
                        }
                        mine
                    });
                    e.paint_singers();
                }
            });
        }
    }

    fn singer_rows(&self, change: impl Fn(&mut Song) -> bool) {
        self.ui(|app| {
            for bench in app.global::<Singers>().get_benches().iter() {
                repaint(&bench.people, &change);
            }
        });
    }

    /// I ritratti appena arrivati.
    pub(super) fn paint_singers(&self) {
        self.singer_rows(|one| {
            if one.art.is_empty() || one.cover.size().width > 0 {
                return false;
            }
            let covers = self.covers.borrow();
            let Some(cover) = covers.get(&one.art, LARGE) else { return false };
            (one.cover, one.tint, one.shade) = (cover.image.clone(), cover.tint, cover.shade);
            true
        });
    }

    fn open_singer(self: &Rc<Self>, key: &str) {
        let Some(artist) = self.singers().into_iter().find(|a| key_of(a) == key) else { return };
        self.ui(|app| app.global::<Nav>().set_dialog(Dialog::None));
        if let Some(id) = artist.id.filter(|id| !id.is_empty()) {
            return self.show(Found::Artist(yt::Artist { id, title: artist.name, ..Default::default() }));
        }
        // Di alcuni brani si sa solo il nome: la pagina si cerca.
        let youtube = self.youtube.clone();
        work(move || search(&youtube, &artist.name), |e, found| match found {
            Some(found) => e.show(Found::Artist(found)),
            None => e.toast(tr("I can't find this artist's page")),
        });
    }

    pub(super) fn show_singing(&self, app: &App) {
        app.global::<Singers>().set_some(!self.singers().is_empty());
    }
}

fn search(youtube: &YouTube, name: &str) -> Option<yt::Artist> {
    let found = youtube.search_only(name, yt::Filter::Artists).ok()?;
    found.items.into_iter().find_map(|i| if let yt::Item::Artist(a) = i { Some(a) } else { None })
}

fn picture(youtube: &YouTube, artist: &yt::ArtistRef) -> Option<String> {
    match artist.id.as_deref().filter(|id| !id.is_empty()) {
        Some(id) => youtube.artist(id).ok()?.thumbnail,
        None => search(youtube, &artist.name)?.thumbnail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artists_sit_in_balanced_rows() {
        let wanted: [&[usize]; 12] = [&[1], &[2], &[2, 1], &[2, 2], &[2, 3], &[3, 3], &[2, 3, 2], &[3, 2, 3], &[3, 3, 3], &[2, 3, 3, 2], &[2, 3, 3, 3], &[3, 3, 3, 3]];
        for (i, rows) in wanted.into_iter().enumerate() {
            assert_eq!(benches(i + 1), rows, "{}", i + 1);
        }
        for count in 1..60 {
            assert_eq!(benches(count).iter().sum::<usize>(), count);
        }
    }

    #[test]
    fn an_artist_without_a_page_goes_by_name() {
        let named = |id: Option<&str>| key_of(&yt::ArtistRef { id: id.map(Into::into), name: "Marea".into() });
        assert_eq!([named(Some("UC1")), named(Some("")), named(None)], ["UC1", "Marea", "Marea"]);
    }
}
