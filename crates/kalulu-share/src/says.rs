//! Come entrano le parole nei video: gli effetti valgono in ogni stile, dove sta il riquadro della frase.

use crate::film::{FRONT, Film, Label, ROW, Verse};
use crate::{Sung, mix};
use kalulu_wrapped::lettering::hex;
use kalulu_wrapped::motion::{FAST, SLOW, soft};
use kalulu_wrapped::space::{Color, Face, Pose, Scene};
use std::fmt::Write;
use std::sync::Arc;

/// Le parole stanno davanti alla scena e dietro ai nomi.
const WORDS: f32 = FRONT * 0.8;

/// Una parola del verso di adesso: dove comincia, il suo mezzo in altezza e quando la si canta.
struct Said {
    text: String,
    x: f32,
    y: f32,
    wide: f32,
    when: f32,
    end: f32,
    /// La prossima sta sulla stessa riga.
    joined: bool,
}

/// Quante lettere del verso sono già state cantate.
fn letters_sung(sung: &Sung, now: f32) -> f32 {
    let count = sung.text.chars().count() as f32;
    if sung.words.is_empty() {
        return count * ((now - sung.start) / (sung.end - sung.start).max(0.2)).clamp(0.0, 1.0);
    }
    let whole: usize = sung.words.iter().map(|w| w.0.chars().count() + 1).sum();
    let mut done = 0.0;
    for (word, start, end) in &sung.words {
        let long = word.chars().count() as f32 + 1.0;
        done += long * ((now - start) / (end - start).max(0.06)).clamp(0.0, 1.0);
    }
    done / whole.max(1) as f32 * count
}

/// Quando comincia e finisce ogni parola. Senza i loro tempi si divide quello del verso.
fn times(sung: &Sung) -> Vec<(f32, f32)> {
    let words: Vec<&str> = sung.text.split_whitespace().collect();
    if sung.words.len() == words.len() {
        return sung.words.iter().map(|w| (w.1, w.2)).collect();
    }
    let whole = words.iter().map(|w| w.chars().count() + 1).sum::<usize>().max(1) as f32;
    let long = (sung.end - sung.start).max(0.3).min(words.len() as f32 * 0.55);
    let mut at = sung.start;
    let one = |w: &&str| {
        let from = at;
        at += long * (w.chars().count() + 1) as f32 / whole;
        (from, at)
    };
    words.iter().map(one).collect()
}

impl Film {
    /// Le parole di un verso, ognuna al suo posto nel riquadro.
    fn spread(&self, verse: &Verse) -> Vec<Said> {
        let (a, size, align) = (self.said, verse.size, f32::from(self.s.align.min(2)));
        let mut when = times(&verse.sung).into_iter();
        let top = a.y + (a.h - verse.rows.len() as f32 * size * ROW) / 2.0;
        let mut all = Vec::new();
        for (i, row) in verse.rows.iter().enumerate() {
            let mut x = a.x + (a.w - self.l.width(row) * size) * align / 2.0;
            let y = top + (i as f32 + 0.5) * size * ROW;
            let words: Vec<&str> = row.split_whitespace().collect();
            for (n, word) in words.iter().enumerate() {
                let wide = self.l.width(word) * size;
                // Le scritte senza spazi, spezzate su più righe, sono più dei loro tempi.
                let (start, end) = when.next().unwrap_or((verse.sung.start, verse.sung.end));
                all.push(Said { text: (*word).into(), x, y, wide, when: start, end, joined: n + 1 < words.len() });
                x += wide + self.l.width(" ") * size;
            }
        }
        all
    }

    /// Le parole di adesso con l'effetto scelto.
    pub(crate) fn say(&mut self, scene: &mut Scene, t: f32) {
        if self.verses.is_empty() {
            return;
        }
        if self.effect == 1 {
            return scroll(self, scene, t);
        }
        let now = self.start + t;
        let at = self.verses.iter().rposition(|v| v.sung.start <= now + 0.05).unwrap_or(0);
        let (all, size, start) = (self.spread(&self.verses[at]), self.verses[at].size, self.verses[at].sung.start);
        // Il primo verso c'è già, più spento: è ciò che si vede nelle anteprime delle chat.
        let (enter, unsaid) = if at == 0 { (1.0, 0.42) } else { (soft(now, start - 0.05, start + 0.2), 0.16) };
        let (c, k) = (self.c, self.strength());
        let beat = self.pulse.beat(t) * k;
        let keep = std::mem::replace(&mut scene.bias, WORDS);
        match self.effect {
            2 => pop(self, scene, &all, size, now, unsaid * enter, beat),
            4 => typed(self, scene, &all, size, now, unsaid * enter),
            5 => rise(self, scene, &all, size, now, if at == 0 { 0.3 } else { 0.0 }),
            7 => alone(self, scene, &all, size, now, beat),
            8 => neon(self, scene, &all, size, now, t, unsaid * enter, beat),
            9 => marker(self, scene, &all, size, now, enter),
            10 => carved(self, scene, &all, size, now, t, beat),
            wave => {
                for (n, s) in all.iter().enumerate() {
                    // L'onda passa da una parola all'altra; col karaoke restano ferme.
                    let sway = if wave == 6 { (t * 3.4 - n as f32 * 0.6).sin() * size * 0.13 * k * (1.0 + beat) } else { 0.0 };
                    let at = (s.x, s.y + sway - size * 0.7);
                    self.word(scene, &s.text, at, size, c.quiet, unsaid.max(0.42) * enter, 1.0);
                    let part = ((now - s.when) / (s.end - s.when).max(0.06)).clamp(0.0, 1.0);
                    self.word(scene, &s.text, at, size, c.ink, enter, part);
                }
            }
        }
        scene.bias = keep;
    }

    /// Una parola dritta tra quelle della frase.
    #[allow(clippy::too_many_arguments)]
    fn word(&mut self, scene: &mut Scene, text: &str, at: (f32, f32), size: f32, ink: Color, alpha: f32, part: f32) {
        self.write(scene, text, at, size, 800, ink, 0, alpha, part);
    }

    /// Una parola accesa: l'alone colorato e le lettere quasi bianche.
    fn lit(&mut self, text: &str, size: f32, color: Color) -> Label {
        let key = (text.to_owned(), size.round() as u32, 9001, color);
        if let Some(ready) = self.labels.get(&key) {
            return ready.clone();
        }
        let (w, h) = (self.l.width(text) * size + size, size * 2.0);
        let mut svg = String::new();
        let at = (w / 2.0, h / 2.0 + size * 0.32);
        for (wide, alpha) in [(0.6, 0.05), (0.42, 0.08), (0.26, 0.14), (0.12, 0.32)] {
            let _ = write!(svg, r#"<g stroke="{}" stroke-width="{}" stroke-opacity="{alpha}" stroke-linejoin="round">"#, hex(color), size * wide);
            self.l.text(&mut svg, text, at, size, 800, color, alpha, 1);
            svg.push_str("</g>");
        }
        self.l.text(&mut svg, text, at, size, 800, mix(color, [255; 3], 0.8), 1.0, 1);
        let label = (Arc::new(self.l.picture(&svg, (w, h), 2.0)), (w, h));
        self.labels.insert(key, label.clone());
        label
    }
}

/// Il testo che scorre a tempo, col verso di adesso acceso.
fn scroll(f: &mut Film, scene: &mut Scene, t: f32) {
    let now = f.start + t;
    let a = f.said;
    let size = f.text;
    let at = f.verses.iter().rposition(|v| v.sung.start <= now + 0.12).unwrap_or(0);
    let center = |v: &Verse| v.top + v.rows.len() as f32 * size * 0.6;
    let to = center(&f.verses[at]);
    let from = if at > 0 { center(&f.verses[at - 1]) } else { to };
    let moved = if at > 0 { SLOW.at(now + 0.12 - f.verses[at].sung.start) } else { 1.0 };
    let scroll = a.y + a.h * 0.42 - (from + (to - from) * moved);
    let (c, align) = (f.c, f.s.align);
    let beat = f.pulse.beat(t) * f.strength();
    let mut todo = Vec::new();
    for (i, verse) in f.verses.iter().enumerate() {
        let done = letters_sung(&verse.sung, now);
        let mut before = 0.0;
        for (n, row) in verse.rows.iter().enumerate() {
            let y = verse.top + n as f32 * size * 1.2 + scroll;
            let count = row.chars().count() as f32;
            let near = ((y - a.y + size) / (size * 1.6)).min((a.y + a.h - y - size * 1.1) / (size * 1.6)).clamp(0.0, 1.0);
            if near > 0.0 {
                todo.push((i, row.clone(), y, ((done - before) / count.max(1.0)).clamp(0.0, 1.0), near));
            }
            before += count + 1.0;
        }
    }
    let x = [a.x, a.x + a.w / 2.0, a.x + a.w][usize::from(align.min(2))];
    for (i, row, y, part, near) in todo {
        let far = i.abs_diff(at) as f32;
        let alpha = near * if i == at { 0.42 } else { (0.5 - 0.09 * far).max(0.12) };
        f.write(scene, &row, (x, y), size, 800, c.quiet, align, alpha, 1.0);
        if i == at {
            // Scrivendo in mezzo o a destra la parte accesa parte comunque da sinistra.
            let (_, (w, _)) = f.label(&row, size, 800, c.ink);
            let left = [x, x - w / 2.0 + size * 0.15, x - w + size * 0.3][usize::from(align.min(2))];
            f.write(scene, &row, (left, y - 1.5 * beat), size, 800, c.ink, 0, near, part);
        } else if i + 1 == at {
            let leave = 1.0 - soft(now, f.verses[at].sung.start, f.verses[at].sung.start + 0.4);
            f.write(scene, &row, (x, y), size, 800, c.ink, align, near * leave * 0.6, 1.0);
        }
    }
}

/// Ogni parola salta fuori quando la si canta.
fn pop(f: &mut Film, scene: &mut Scene, all: &[Said], size: f32, now: f32, unsaid: f32, beat: f32) {
    let c = f.c;
    for (n, s) in all.iter().enumerate() {
        let since = now + 0.05 - s.when;
        let on = since > 0.0;
        let pop = FAST.at(since);
        let ink = if !on { c.quiet } else if n % 4 == 3 { c.primary } else { c.ink };
        let (picture, (pw, ph)) = f.label(&s.text, size, 900, ink);
        let grow = if on { 0.7 + 0.3 * pop } else { 1.0 } * (1.0 + 0.02 * beat);
        let lean = if on { (1.0 - pop) * 0.16 * if n % 2 == 0 { 1.0 } else { -1.0 } * f.strength() } else { 0.0 };
        scene.quad(&Pose::at(s.x + s.wide / 2.0, s.y, 0.0).roll(lean).scale(grow), pw, ph, Face::image(&picture).alpha(if on { 1.0 } else { unsaid }));
    }
}

/// Una lettera alla volta, col cursore che lampeggia.
fn typed(f: &mut Film, scene: &mut Scene, all: &[Said], size: f32, now: f32, unsaid: f32) {
    let c = f.c;
    let mut cursor = all.first().map_or((0.0, 0.0), |s| (s.x, s.y));
    for s in all {
        let letters: Vec<char> = s.text.chars().collect();
        // Si batte un po' più in fretta di come si canta.
        let part = ((now - s.when) / ((s.end - s.when) * 0.8).max(0.06)).clamp(0.0, 1.0);
        let shown: String = letters[..(letters.len() as f32 * part).ceil() as usize].iter().collect();
        let at = (s.x, s.y - size * 0.7);
        f.word(scene, &s.text, at, size, c.quiet, unsaid * 0.6, 1.0);
        if !shown.is_empty() {
            let wide = f.l.width(&shown) * size;
            f.word(scene, &s.text, at, size, c.ink, 1.0, (wide / s.wide.max(1.0)).min(1.0));
            cursor = (s.x + wide, s.y);
        }
    }
    if (now * 2.2).fract() < 0.6 {
        scene.quad(&Pose::at(cursor.0 + size * 0.14, cursor.1, 0.0), size * 0.09, size * 0.92, Face::flat(c.primary).round(size * 0.03));
    }
}

/// Le parole salgono al loro posto.
fn rise(f: &mut Film, scene: &mut Scene, all: &[Said], size: f32, now: f32, unsaid: f32) {
    let c = f.c;
    for s in all {
        let part = soft(now, s.when - 0.08, s.when + 0.34);
        let up = (1.0 - part) * size * 0.5 * f.strength();
        if unsaid > 0.0 {
            f.word(scene, &s.text, (s.x, s.y - size * 0.7), size, c.quiet, unsaid * (1.0 - part), 1.0);
        }
        f.word(scene, &s.text, (s.x, s.y - size * 0.7 + up), size, c.ink, part, 1.0);
    }
}

/// Una parola sola per volta, grande quanto il riquadro.
fn alone(f: &mut Film, scene: &mut Scene, all: &[Said], size: f32, now: f32, beat: f32) {
    let Some(at) = all.iter().rposition(|s| s.when <= now + 0.05).or((!all.is_empty()).then_some(0)) else { return };
    let (a, s) = (f.said, &all[at]);
    let big = (size * 2.4).min(a.w.max(f.points.0 * 0.6) * size / s.wide.max(1.0)).min(a.h.max(size));
    let pop = if now + 0.05 < s.when { 1.0 } else { FAST.at(now + 0.05 - s.when) };
    let ink = if at % 3 == 2 { f.c.primary } else { f.c.ink };
    let (picture, (w, h)) = f.label(&s.text, big, 900, ink);
    let turn = (1.0 - pop) * if at % 2 == 0 { 0.12 } else { -0.12 } * f.strength();
    let middle = a.middle();
    scene.quad(&Pose::at(middle.0, middle.1, 0.0).roll(turn).scale((0.6 + 0.4 * pop) * (1.0 + 0.03 * beat)), w, h, Face::image(&picture));
}

/// Le parole si accendono come tubi, e tremano appena.
#[allow(clippy::too_many_arguments)]
fn neon(f: &mut Film, scene: &mut Scene, all: &[Said], size: f32, now: f32, t: f32, unsaid: f32, beat: f32) {
    let c = f.c;
    for (n, s) in all.iter().enumerate() {
        f.word(scene, &s.text, (s.x, s.y - size * 0.7), size, c.quiet, unsaid, 1.0);
        let since = now - s.when;
        if since <= 0.0 {
            continue;
        }
        // Prima di restare accesa fa due lampi.
        let start = if since < 0.22 && (since * 30.0) as u32 % 3 == 1 { 0.25 } else { 1.0 };
        let shake = 0.88 + 0.12 * beat + 0.03 * (t * 31.0 + n as f32).sin();
        let (picture, (w, h)) = f.lit(&s.text, size, mix(c.primary, [255; 3], 0.1));
        scene.quad(&Pose::at(s.x + s.wide / 2.0, s.y, 0.0), w, h, Face::image(&picture).alpha((start * shake).min(1.0)));
    }
}

/// Il tratto dell'evidenziatore passa sotto alle parole mentre le si canta.
fn marker(f: &mut Film, scene: &mut Scene, all: &[Said], size: f32, now: f32, enter: f32) {
    let c = f.c;
    let space = f.l.width(" ") * size;
    for s in all {
        let part = ((now - s.when) / (s.end - s.when).max(0.12)).clamp(0.0, 1.0);
        if part > 0.0 {
            let long = (s.wide + if s.joined { space } else { size * 0.16 } + size * 0.16) * part;
            scene.bias = WORDS - 10.0;
            scene.quad(&Pose::at(s.x - size * 0.14 + long / 2.0, s.y + size * 0.04, 0.0), long, size * 1.04, Face::flat(c.primary).round(size * 0.12));
            scene.bias = WORDS;
        }
        let at = (s.x, s.y - size * 0.7);
        f.word(scene, &s.text, at, size, c.ink, enter * 0.75, 1.0);
        f.word(scene, &s.text, at, size, c.on_primary, enter, part);
    }
}

/// Lettere scolpite che ondeggiano; quelle da cantare sono più scure.
fn carved(f: &mut Film, scene: &mut Scene, all: &[Said], size: f32, now: f32, t: f32, beat: f32) {
    let (c, k) = (f.c, f.strength());
    for (w, s) in all.iter().enumerate() {
        let part = soft(now, s.when - 0.05, s.when + 0.2);
        let front = mix(mix(c.primary, c.deep, 0.55), c.primary, part);
        let up = part * (3.0 * beat + size * 0.04);
        f.l.carve(scene, &s.text, size, size * 0.24, front, mix(front, c.deep, 0.66), 1.0, |n, dx| {
            let wave = (t * 2.2 - (n + w * 3) as f32 * 0.35).sin();
            Pose::at(s.x + s.wide / 2.0 + dx, s.y - up - size * 0.05 * k * wave, 0.0).yaw(0.22 * k * (t * 0.9).sin()).pitch(0.12 * k * wave)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_has_its_moment() {
        let sung = Sung { text: "uno due tre".into(), start: 10.0, end: 12.0, words: Vec::new() };
        let all = times(&sung);
        assert_eq!(all.len(), 3);
        assert!(all[0].0 == 10.0 && all.windows(2).all(|w| w[0].1 <= w[1].0 + 0.001) && all[2].1 <= 12.0);
        assert_eq!(letters_sung(&sung, 9.0), 0.0);
        assert_eq!(letters_sung(&sung, 20.0), 11.0);
    }
}
