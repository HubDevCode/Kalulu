//! Il filo delle cuffie del coniglio: una curva sola che attraversa tutte le pagine della configurazione. Le misure
//! sono parti di una pagina; le figure stanno dove passa il filo, e la grafica le prende da qui.

use std::cell::RefCell;
use std::fmt::Write;

type Point = (f32, f32);

/// Come sta messa la finestra: alta, larga o quadrata.
const EDGE: [f32; 3] = [0.36, 0.97, 0.8];
/// Quanto si allarga la curva attorno a un punto.
const BEND: f32 = 0.38;
/// Fin dove può scendere il filo.
const LOWEST: f32 = 0.98;
/// In quanti pezzi si disegna ogni tratto.
const PIECES: usize = 18;

/// Di una pagina: i punti prima delle figure, le figure, i punti dopo.
type Way = (&'static [Point], &'static [Point], &'static [Point]);

fn way(kind: &str, shape: usize) -> Way {
    let ways: [Way; 3] = match kind {
        "hello" => [
            (&[], &[(0.5, 0.31)], &[(0.82, 0.47)]),
            (&[], &[(0.73, 0.5)], &[(0.93, 0.84)]),
            (&[], &[(0.78, 0.46)], &[(0.95, 0.72)]),
        ],
        "install" => [
            (&[], &[(0.5, 0.27)], &[(0.86, 0.45)]),
            (&[(0.36, 0.95)], &[(0.73, 0.48)], &[(0.93, 0.88)]),
            (&[(0.4, 0.8)], &[(0.8, 0.42)], &[(0.95, 0.7)]),
        ],
        "backup" => [
            (&[], &[(0.2, 0.15), (0.79, 0.14), (0.5, 0.3)], &[(0.88, 0.38)]),
            (&[(0.36, 0.95)], &[(0.57, 0.34), (0.88, 0.28), (0.73, 0.6)], &[(0.92, 0.9)]),
            (&[], &[], &[]),
        ],
        "sources" => [
            (&[], &[(0.17, 0.17), (0.45, 0.12), (0.81, 0.17), (0.82, 0.38), (0.42, 0.36)], &[(0.72, 0.49)]),
            (&[(0.36, 0.95)], &[(0.54, 0.34), (0.71, 0.2), (0.89, 0.32), (0.9, 0.62), (0.7, 0.6)], &[(0.86, 0.9)]),
            (&[(0.36, 0.82)], &[(0.6, 0.29), (0.755, 0.19), (0.92, 0.29), (0.92, 0.56), (0.74, 0.5)], &[(0.9, 0.76)]),
        ],
        "name" => [
            (&[], &[(0.23, 0.17), (0.76, 0.15), (0.52, 0.41)], &[(0.9, 0.46)]),
            (&[(0.36, 0.95)], &[(0.57, 0.3), (0.87, 0.26), (0.74, 0.7)], &[(0.92, 0.92)]),
            (&[(0.4, 0.82)], &[(0.66, 0.28), (0.91, 0.25), (0.8, 0.58)], &[(0.94, 0.76)]),
        ],
        "follow" => [
            (&[], &[(0.23, 0.17), (0.77, 0.14), (0.5, 0.36)], &[(0.88, 0.46)]),
            (&[(0.36, 0.95)], &[(0.57, 0.33), (0.88, 0.28), (0.72, 0.64)], &[(0.91, 0.91)]),
            (&[(0.4, 0.82)], &[(0.65, 0.28), (0.91, 0.24), (0.78, 0.53)], &[(0.94, 0.76)]),
        ],
        "language" => [
            (&[(0.1, 0.31), (0.5, 0.35), (0.92, 0.3)], &[], &[]),
            (&[(0.36, 0.95), (0.52, 0.72), (0.74, 0.7), (0.95, 0.74)], &[], &[]),
            (&[], &[], &[]),
        ],
        "look" => [
            (&[], &[(0.5, 0.235)], &[]),
            (&[(0.36, 0.95)], &[(0.73, 0.5)], &[(0.94, 0.86)]),
            (&[], &[], &[]),
        ],
        "sound" => [
            (&[(0.06, 0.24)], &[(0.5, 0.235)], &[(0.94, 0.24)]),
            (&[(0.36, 0.94), (0.49, 0.54)], &[(0.73, 0.5)], &[(0.96, 0.55)]),
            (&[], &[], &[]),
        ],
        "accounts" => [
            (&[], &[(0.2, 0.25), (0.5, 0.17), (0.8, 0.27)], &[]),
            (&[(0.36, 0.95)], &[(0.57, 0.42), (0.74, 0.62), (0.9, 0.36)], &[(0.985, 0.72)]),
            (&[], &[], &[]),
        ],
        // Qui il filo finisce, nella cuffia.
        _ => [
            (&[(0.1, 0.43)], &[(0.5, 0.28)], &[]),
            (&[(0.36, 0.95), (0.5, 0.82)], &[(0.73, 0.5)], &[]),
            (&[(0.45, 0.8)], &[(0.78, 0.46)], &[]),
        ],
    };
    ways[shape.min(2)]
}

/// Dove stanno le figure di una pagina.
pub(super) fn figures(kind: &str, shape: usize) -> &'static [Point] {
    way(kind, shape).1
}

/// La curva intera, a pezzetti: ogni punto con la strada fatta fin lì, e dove finisce ogni pagina.
struct Thread {
    points: Vec<(Point, f32)>,
    ends: Vec<f32>,
}

impl Thread {
    fn new(kinds: &[&str], size: Point, shape: usize) -> Self {
        let mut knots: Vec<Point> = Vec::new();
        for (page, kind) in kinds.iter().enumerate() {
            let (before, on, after) = way(kind, shape);
            if page > 0 {
                knots.push((page as f32, EDGE[shape.min(2)]));
            }
            knots.extend(before.iter().chain(on).chain(after).map(|p| (p.0 + page as f32, p.1)));
        }
        let knots: Vec<Point> = knots.into_iter().map(|p| (p.0 * size.0, p.1 * size.1)).collect();
        let mut points = vec![(knots[0], 0.0)];
        for i in 0..knots.len() - 1 {
            let (b, c) = (knots[i], knots[i + 1]);
            let (a, d) = (if i > 0 { knots[i - 1] } else { b }, *knots.get(i + 2).unwrap_or(&c));
            // La curva si allarga in proporzione al tratto: tra due punti vicini non fa spigoli.
            let reach = (c.0 - b.0).hypot(c.1 - b.1) * BEND;
            let toward = |p: Point, q: Point| {
                let far = (q.0 - p.0).hypot(q.1 - p.1).max(0.001);
                ((q.0 - p.0) / far * reach, (q.1 - p.1) / far * reach)
            };
            let (out, back) = (toward(a, c), toward(b, d));
            let (from, to) = ((b.0 + out.0, b.1 + out.1), (c.0 - back.0, c.1 - back.1));
            for step in 1..=PIECES {
                let t = step as f32 / PIECES as f32;
                let u = 1.0 - t;
                let mix = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
                // In basso la curva scenderebbe un poco sotto alla finestra.
                let next = (mix(b.0, from.0, to.0, c.0), mix(b.1, from.1, to.1, c.1).min(size.1 * LOWEST));
                let (last, done) = points[points.len() - 1];
                points.push((next, done + (next.0 - last.0).hypot(next.1 - last.1)));
            }
        }
        let whole = points[points.len() - 1].1;
        let ends = (1..=kinds.len()).map(|page| points.iter().find(|p| p.0.0 >= page as f32 * size.0 - 0.5).map_or(whole, |p| p.1)).collect();
        Self { points, ends }
    }

    /// Da pagine a strada: 1,5 è a metà della seconda pagina.
    fn far(&self, pages: f32) -> f32 {
        let pages = pages.clamp(0.0, self.ends.len() as f32);
        let page = (pages as usize).min(self.ends.len() - 1);
        let start = if page == 0 { 0.0 } else { self.ends[page - 1] };
        start + (self.ends[page] - start) * (pages - page as f32)
    }

    /// Il pezzo di filo tra due pagine, visto da dove si è arrivati.
    fn piece(&self, seen: f32, from: f32, to: f32) -> String {
        let (from, to) = (self.far(from), self.far(to));
        let mut text = String::new();
        if to <= from {
            return text;
        }
        let mut put = |p: Point| {
            let _ = write!(text, "{} {:.1} {:.1} ", if text.is_empty() { 'M' } else { 'L' }, p.0 - seen, p.1);
        };
        for pair in self.points.windows(2) {
            let ((a, start), (b, end)) = (pair[0], pair[1]);
            if end <= from || start >= to || end <= start {
                continue;
            }
            let at = |far: f32| {
                let t = (far - start) / (end - start);
                (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
            };
            if start <= from {
                put(at(from));
            }
            put(at(end.min(to)));
        }
        text
    }
}

/// Da che misure viene la curva: pagine, larghezza, altezza e forma.
type Key = (usize, u32, u32, usize);

thread_local! {
    /// L'ultima curva fatta: cambia solo con la finestra e con le pagine.
    static LAST: RefCell<Option<(Key, Thread)>> = const { RefCell::new(None) };
}

pub(super) fn piece(kinds: &[&str], size: Point, shape: usize, at: f32, from: f32, to: f32) -> String {
    if kinds.is_empty() || size.0 < 1.0 || size.1 < 1.0 {
        return String::new();
    }
    let key = (kinds.len(), size.0.to_bits(), size.1.to_bits(), shape);
    LAST.with_borrow_mut(|last| {
        if last.as_ref().is_none_or(|l| l.0 != key) {
            *last = Some((key, Thread::new(kinds, size, shape)));
        }
        last.as_ref().map(|l| l.1.piece(at * size.0, from, to)).unwrap_or_default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [&str; 11] = ["hello", "install", "backup", "sources", "name", "follow", "language", "look", "sound", "accounts", "ready"];

    #[test]
    fn the_thread_crosses_every_page() {
        for (shape, size) in [(0, (390.0, 844.0)), (1, (1280.0, 800.0)), (2, (360.0, 360.0))] {
            let thread = Thread::new(&KINDS, size, shape);
            assert!(thread.ends.windows(2).all(|e| e[1] > e[0]), "una pagina senza filo: {:?}", thread.ends);
            // Non esce dalla finestra, e in ogni pagina se ne vede.
            assert!(thread.points.iter().all(|p| p.0.1 > 0.0 && p.0.1 < size.1));
            for page in 0..KINDS.len() {
                let seen = thread.piece(page as f32 * size.0, page as f32, page as f32 + 1.0);
                assert!(seen.starts_with('M') && seen.matches('L').count() > 5, "pagina {page}: {seen}");
            }
            assert!(thread.piece(0.0, 2.0, 2.0).is_empty());
        }
    }
}
