//! Trova le barre in un'immagine. Il codice può essere storto, visto di lato, piccolo, chiaro su scuro o
//! scuro su chiaro: si cercano macchie allungate tutte in fila e alla stessa distanza, poi si misura quanto è
//! alta ognuna sull'immagine vera, a frazioni di punto.

use crate::{BARS, Code, MIDDLE, read};

/// Un'immagine in scala di grigi, una riga dopo l'altra.
#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub light: &'a [u8],
    pub width: usize,
    pub height: usize,
}

type Point = (f32, f32);

/// Le misure del disegno di Spotify: barra più bassa e più alta, scatto tra due livelli, passo tra due barre.
const LOW: f32 = 11.0;
const HIGH: f32 = 60.0;
const STEP: f32 = 7.0;
const PITCH: f32 = 12.42;

/// Una macchia: dov'è, quanto è lunga e larga, da che parte è girata.
#[derive(Clone, Copy)]
struct Blob {
    at: Point,
    long: f32,
    wide: f32,
    along: Point,
}

/// Il codice nell'immagine, se c'è e si legge.
pub fn find(look: Look) -> Option<Code> {
    if look.width < 60 || look.height < 20 || look.light.len() < look.width * look.height {
        return None;
    }
    let sums = Sums::new(look);
    let side = look.width.max(look.height);
    let mut best: Option<Code> = None;
    // La luce attorno si guarda in un quadrato poco più grande del codice: non si sa quanto è grande, si prova.
    for reach in [side / 22, side / 9, side / 45] {
        for lighter in [true, false] {
            let blobs = blobs(look, &sums, reach.max(6), lighter);
            for row in rows(&blobs) {
                if let Some(code) = measure(look, &row).filter(|c| best.is_none_or(|b| c.distance < b.distance)) {
                    best = Some(code);
                }
            }
            if best.is_some_and(|b| b.distance < 1.0) {
                return best;
            }
        }
    }
    best
}

/// Le somme parziali: danno la luce media di un rettangolo con quattro letture.
struct Sums(Vec<u32>, usize);

impl Sums {
    fn new(look: Look) -> Self {
        let across = look.width + 1;
        let mut all = vec![0u32; across * (look.height + 1)];
        for (y, line) in look.light.chunks_exact(look.width).take(look.height).enumerate() {
            let (above, here) = all[y * across..].split_at_mut(across);
            let mut sum = 0u32;
            for (x, light) in line.iter().enumerate() {
                sum += u32::from(*light);
                // Le immagini enormi farebbero il giro: la differenza torna giusta lo stesso.
                here[x + 1] = above[x + 1].wrapping_add(sum);
            }
        }
        Self(all, across)
    }
}

struct Run {
    from: usize,
    to: usize,
    name: usize,
}

#[derive(Default, Clone, Copy)]
struct Weight {
    n: f64,
    x: f64,
    y: f64,
    xx: f64,
    yy: f64,
    xy: f64,
}

fn root(names: &mut [usize], mut name: usize) -> usize {
    while names[name] != name {
        names[name] = names[names[name]];
        name = names[name];
    }
    name
}

/// Le macchie più chiare (o più scure) di ciò che hanno attorno, della forma di una barra.
fn blobs(look: Look, sums: &Sums, reach: usize, lighter: bool) -> Vec<Blob> {
    const CONTRAST: i32 = 9;
    let (Sums(sums, across), width, height) = (sums, look.width, look.height);
    let (mut names, mut weights): (Vec<usize>, Vec<Weight>) = (Vec::new(), Vec::new());
    let (mut above, mut here): (Vec<Run>, Vec<Run>) = (Vec::new(), Vec::new());
    for y in 0..height {
        let (top, bottom) = (y.saturating_sub(reach), (y + reach + 1).min(height));
        let (up, down) = (&sums[top * across..][..*across], &sums[bottom * across..][..*across]);
        let line = &look.light[y * width..][..width];
        here.clear();
        let mut open = None;
        for x in 0..=width {
            let inside = x < width && {
                let (left, right) = (x.saturating_sub(reach), (x + reach + 1).min(width));
                let sum = down[right].wrapping_sub(down[left]).wrapping_sub(up[right]).wrapping_add(up[left]);
                let count = ((right - left) * (bottom - top)) as i32;
                let more = (i32::from(line[x]) - CONTRAST) * count - sum as i32;
                let less = sum as i32 - (i32::from(line[x]) + CONTRAST) * count;
                if lighter { more > 0 } else { less > 0 }
            };
            match (inside, open) {
                (true, None) => open = Some(x),
                (false, Some(from)) => {
                    here.push(Run { from, to: x, name: usize::MAX });
                    open = None;
                }
                _ => {}
            }
        }
        // Ogni tratto prende il nome di quelli che tocca nella riga sopra.
        let mut first = 0;
        for run in &mut here {
            while above.get(first).is_some_and(|a| a.to <= run.from) {
                first += 1;
            }
            for up in above[first..].iter().take_while(|a| a.from < run.to) {
                let up = root(&mut names, up.name);
                if run.name == usize::MAX {
                    run.name = up;
                } else {
                    let mine = root(&mut names, run.name);
                    names[up.max(mine)] = up.min(mine);
                    run.name = up.min(mine);
                }
            }
            if run.name == usize::MAX {
                run.name = names.len();
                names.push(run.name);
                weights.push(Weight::default());
            }
            let (n, y) = ((run.to - run.from) as f64, y as f64);
            let middle = (run.from + run.to - 1) as f64 / 2.0;
            let w = &mut weights[run.name];
            w.n += n;
            w.x += n * middle;
            w.y += n * y;
            w.xx += n * (middle * middle + (n * n - 1.0) / 12.0);
            w.yy += n * y * y;
            w.xy += n * middle * y;
        }
        std::mem::swap(&mut above, &mut here);
    }
    for name in (0..names.len()).rev() {
        let owner = names[name];
        if owner != name {
            let w = weights[name];
            let o = &mut weights[owner];
            (o.n, o.x, o.y, o.xx, o.yy, o.xy) = (o.n + w.n, o.x + w.x, o.y + w.y, o.xx + w.xx, o.yy + w.yy, o.xy + w.xy);
            weights[name].n = 0.0;
        }
    }
    weights.iter().filter_map(bar).collect()
}

/// La macchia come barra, se ne ha la forma.
fn bar(w: &Weight) -> Option<Blob> {
    if w.n < 6.0 {
        return None;
    }
    let (x, y) = (w.x / w.n, w.y / w.n);
    // Ogni punto è un quadratino, non un punto: da qui il dodicesimo.
    let (xx, yy, xy) = (w.xx / w.n - x * x + 1.0 / 12.0, w.yy / w.n - y * y + 1.0 / 12.0, w.xy / w.n - x * y);
    let (mean, half) = ((xx + yy) / 2.0, (((xx - yy) / 2.0).powi(2) + xy * xy).sqrt());
    let (long, wide) = ((12.0 * (mean + half)).sqrt(), (12.0 * (mean - half).max(0.0)).sqrt());
    if wide < 1.2 || long > wide * 16.0 || !(0.7..1.3).contains(&(w.n / (long * wide))) {
        return None;
    }
    let turn = 0.5 * (2.0 * xy).atan2(xx - yy);
    Some(Blob { at: (x as f32, y as f32), long: long as f32, wide: wide as f32, along: (turn.cos() as f32, turn.sin() as f32) })
}

fn minus(a: Point, b: Point) -> Point {
    (a.0 - b.0, a.1 - b.1)
}

fn plus(a: Point, b: Point, much: f32) -> Point {
    (a.0 + b.0 * much, a.1 + b.1 * much)
}

fn dot(a: Point, b: Point) -> f32 {
    a.0 * b.0 + a.1 * b.1
}

/// Le file di 23 barre alla stessa distanza; una che manca resta vuota.
fn rows(blobs: &[Blob]) -> Vec<[Option<Blob>; BARS]> {
    const CELL: f32 = 24.0;
    let cell = |p: Point| ((p.0 / CELL).floor() as i32, (p.1 / CELL).floor() as i32);
    let mut cells = std::collections::HashMap::<(i32, i32), Vec<usize>>::new();
    for (i, blob) in blobs.iter().enumerate() {
        cells.entry(cell(blob.at)).or_default().push(i);
    }
    let near = |p: Point, far: f32| {
        let (from, to) = (cell((p.0 - far, p.1 - far)), cell((p.0 + far, p.1 + far)));
        let cells = &cells;
        (from.1..=to.1).flat_map(move |y| (from.0..=to.0).filter_map(move |x| cells.get(&(x, y)))).flatten().copied()
    };
    let mut used = vec![false; blobs.len()];
    let mut found = Vec::new();
    for (i, seed) in blobs.iter().enumerate() {
        // Si parte da una barra lunga: di quelle basse non si capisce da che parte sono girate.
        if used[i] || seed.long < seed.wide * 2.2 {
            continue;
        }
        let far = seed.wide * 3.2;
        for next in near(seed.at, far) {
            let step = minus(blobs[next].at, seed.at);
            let size = dot(step, step).sqrt();
            let alike = |b: &Blob| b.wide > seed.wide * 0.5 && b.wide < seed.wide * 1.9;
            if next == i || size < seed.wide * 1.15 || size > far || !alike(&blobs[next]) || dot(step, seed.along).abs() > size * 0.45 {
                continue;
            }
            let walk = |mut step: Point| {
                let (mut at, mut all) = (seed.at, Vec::new());
                while all.len() < BARS + 4 {
                    let size = dot(step, step).sqrt();
                    let closest = |jump: f32| {
                        let to = plus(at, step, jump);
                        let gap = |b: usize| dot(minus(blobs[b].at, to), minus(blobs[b].at, to)).sqrt();
                        near(to, size * 0.36).filter(|b| alike(&blobs[*b]) && gap(*b) < size * 0.36).min_by(|a, b| gap(*a).total_cmp(&gap(*b)))
                    };
                    let (one, jump) = match closest(1.0) {
                        Some(one) => (one, 1.0),
                        None => match closest(2.0) {
                            Some(one) => (one, 2.0),
                            None => break,
                        },
                    };
                    if jump > 1.0 {
                        all.push(None);
                    }
                    let moved = minus(blobs[one].at, at);
                    step = ((step.0 + moved.0 / jump) / 2.0, (step.1 + moved.1 / jump) / 2.0);
                    at = blobs[one].at;
                    all.push(Some(one));
                }
                all
            };
            let mut line = walk((-step.0, -step.1));
            line.reverse();
            line.push(Some(i));
            line.extend(walk(step));
            if line.len() < BARS || line.iter().filter(|b| b.is_none()).count() > 3 {
                continue;
            }
            line.iter().flatten().for_each(|b| used[*b] = true);
            found.extend(line.windows(BARS).map(|w| std::array::from_fn(|k| w[k].map(|b| blobs[b]))));
            break;
        }
    }
    found
}

/// Il minimo dei quadrati: `rows` sono i coefficienti e il risultato atteso.
fn solve<const N: usize>(rows: impl Iterator<Item = ([f64; N], f64)>) -> Option<[f64; N]> {
    let (mut m, mut v) = ([[0f64; N]; N], [0f64; N]);
    for (row, value) in rows {
        for i in 0..N {
            for j in 0..N {
                m[i][j] += row[i] * row[j];
            }
            v[i] += row[i] * value;
        }
    }
    for i in 0..N {
        let pivot = (i..N).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs()))?;
        m.swap(i, pivot);
        v.swap(i, pivot);
        if m[i][i].abs() < 1e-9 {
            return None;
        }
        for j in (0..N).filter(|j| *j != i) {
            let much = m[j][i] / m[i][i];
            for k in i..N {
                m[j][k] -= much * m[i][k];
            }
            v[j] -= much * v[i];
        }
    }
    Some(std::array::from_fn(|i| v[i] / m[i][i]))
}

/// Misura le barre di una fila e ne legge il codice, dal verso giusto.
fn measure(look: Look, row: &[Option<Blob>; BARS]) -> Option<Code> {
    let seen = || row.iter().enumerate().filter_map(|(i, b)| Some((i as f64 - MIDDLE as f64, (*b)?)));
    // La riga su cui stanno i centri e il verso delle barre, che di lato non è per forza ad angolo retto.
    let [ax, bx] = solve(seen().map(|(i, b)| ([i, 1.0], f64::from(b.at.0))))?;
    let [ay, by] = solve(seen().map(|(i, b)| ([i, 1.0], f64::from(b.at.1))))?;
    let pitch = ax.hypot(ay);
    let across = ((ax / pitch) as f32, (ay / pitch) as f32);
    let square = (-across.1, across.0);
    let up = seen().fold((0.0, 0.0), |sum, (_, b)| if b.long > b.wide * 2.0 { plus(sum, b.along, b.long * dot(b.along, square).signum()) } else { sum });
    let size = dot(up, up).sqrt();
    if size == 0.0 {
        return None;
    }
    let up = (up.0 / size, up.1 / size);
    // Chi è più lontano sembra più piccolo: quanto, lo dice il passo tra le barre che cambia.
    let along = |p: Point| f64::from(dot(minus(p, (bx as f32, by as f32)), across));
    let [a, _, lean] = solve(seen().map(|(i, b)| ([i, 1.0, -along(b.at) * i], along(b.at))))?;
    let lean = lean.clamp(-0.03, 0.03);
    let depth = |i: usize| 1.0 + lean * (i as f64 - MIDDLE as f64);

    let mut tall = [None; BARS];
    for (i, blob) in row.iter().enumerate() {
        let Some(blob) = blob else { continue };
        tall[i] = height(look, blob, across, up, (a / depth(i)) as f32 / PITCH);
    }
    // Dalle lunghezze ai livelli: il metro sono le tre barre note, poi tutte quante.
    let fixed = |i: usize| if i == MIDDLE { Some(7.0) } else if i == 0 || i == BARS - 1 { Some(0.0) } else { None };
    let real = |i: usize| tall[i].map(|t| f64::from(t) * depth(i));
    let (mut scale, mut extra) = (real(MIDDLE)? / f64::from(HIGH), 0.0);
    for _ in 0..4 {
        let level = |i: usize| Some(fixed(i).unwrap_or((((real(i)? - extra) / scale - f64::from(LOW)) / f64::from(STEP)).round().clamp(0.0, 7.0)));
        let known = (0..BARS).filter_map(|i| Some(([f64::from(LOW) + f64::from(STEP) * level(i)?, 1.0], real(i)?)));
        let [s, e] = solve(known)?;
        if s <= 0.0 {
            return None;
        }
        (scale, extra) = (s, e);
    }
    let levels: [Option<f32>; BARS] = std::array::from_fn(|i| Some((((real(i)? - extra) / scale - f64::from(LOW)) / f64::from(STEP)) as f32));
    let right = |i: usize, level: f32| levels[i].is_none_or(|l| (l - level).abs() < 0.8);
    if !right(0, 0.0) || !right(MIDDLE, 7.0) || !right(BARS - 1, 0.0) || levels.iter().flatten().any(|l| !(-0.9..7.9).contains(l)) || levels.iter().flatten().count() < BARS - 3 {
        return None;
    }
    let mut turned = levels;
    turned.reverse();
    [read(&levels), read(&turned)].into_iter().flatten().min_by(|a, b| a.distance.total_cmp(&b.distance))
}

fn light(look: Look, at: Point) -> Option<f32> {
    if at.0 < 0.0 || at.1 < 0.0 {
        return None;
    }
    let (x, y) = (at.0 as usize, at.1 as usize);
    if x + 1 >= look.width || y + 1 >= look.height {
        return None;
    }
    let (fx, fy) = (at.0.fract(), at.1.fract());
    let one = |x: usize, y: usize| f32::from(look.light[y * look.width + x]);
    Some((one(x, y) * (1.0 - fx) + one(x + 1, y) * fx) * (1.0 - fy) + (one(x, y + 1) * (1.0 - fx) + one(x + 1, y + 1) * fx) * fy)
}

/// Quanto è lunga una barra, fino a dove la luce è a metà tra la sua e quella dello sfondo. `unit` è quanto è
/// grande qui un'unità del disegno di Spotify.
fn height(look: Look, blob: &Blob, across: Point, up: Point, unit: f32) -> Option<f32> {
    if unit <= 0.0 {
        return None;
    }
    let sample = |far: f32| {
        let mut sum = 0.0;
        for side in [-1.2, 0.0, 1.2] {
            sum += light(look, plus(plus(blob.at, up, far), across, side * unit))?;
        }
        Some(sum / 3.0)
    };
    let inside = (sample(-2.5 * unit)? + sample(0.0)? + sample(2.5 * unit)?) / 3.0;
    let mut whole = 0.0;
    for way in [-1.0, 1.0] {
        let outside = (sample(way * 34.0 * unit)? + sample(way * 36.0 * unit)? + sample(way * 38.0 * unit)?) / 3.0;
        if (inside - outside).abs() < 12.0 {
            return None;
        }
        let half = (inside + outside) / 2.0;
        let (mut last, mut far, step) = (inside, 0.0, 0.5f32.min(unit));
        loop {
            far += step;
            if far > 38.0 * unit {
                return None;
            }
            let now = sample(way * far)?;
            if (now - half) * (inside - half) <= 0.0 {
                whole += far - step * (half - now) / (last - now);
                break;
            }
            last = now;
        }
    }
    Some(whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Disegna un codice come lo farebbe una fotocamera: `view` porta da un punto dell'immagine a uno del
    /// disegno di Spotify, largo 400 e alto 100.
    fn photo(number: u64, size: (usize, usize), ink: f32, paper: f32, noise: f32, blur: usize, view: impl Fn(f32, f32) -> Point) -> Vec<u8> {
        let bars = crate::heights(number);
        let shade = |(x, y): Point| {
            if !(0.0..400.0).contains(&x) || !(0.0..100.0).contains(&y) {
                return 120.0 + 40.0 * (x / 60.0).sin();
            }
            let logo = (x - 50.0).hypot(y - 50.0) < 30.0;
            let bar = (0..BARS).any(|i| {
                let (cx, half) = (103.36 + PITCH * i as f32, (LOW + STEP * f32::from(bars[i])) / 2.0);
                let round = ((y - 50.0).abs() - (half - 3.36)).max(0.0);
                (x - cx).hypot(round) < 3.36
            });
            if logo || bar { ink } else { paper }
        };
        let mut dice = number | 1;
        let mut raw = vec![0f32; size.0 * size.1];
        for (i, out) in raw.iter_mut().enumerate() {
            let (x, y) = ((i % size.0) as f32, (i / size.0) as f32);
            let four = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
            dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            *out = four.iter().map(|(a, b)| shade(view(x + a - 0.5, y + b - 0.5))).sum::<f32>() / 4.0 + ((dice >> 40) as f32 / 16777216.0 - 0.5) * noise;
        }
        for _ in 0..blur {
            let old = raw.clone();
            for y in 1..size.1 - 1 {
                for x in 1..size.0 - 1 {
                    raw[y * size.0 + x] = (0..9).map(|k| old[(y + k / 3 - 1) * size.0 + x + k % 3 - 1]).sum::<f32>() / 9.0;
                }
            }
        }
        raw.into_iter().map(|v| v.clamp(0.0, 255.0) as u8).collect()
    }

    /// Girato di `turn` gradi e visto di lato di `lean`, largo `wide` punti al centro dell'immagine.
    fn posed(size: (usize, usize), wide: f32, turn: f32, lean: f32) -> impl Fn(f32, f32) -> Point {
        let (sin, cos) = turn.to_radians().sin_cos();
        move |x, y| {
            let (x, y) = (x - size.0 as f32 / 2.0, y - size.1 as f32 / 2.0);
            let (x, y) = ((x * cos + y * sin) / wide, (y * cos - x * sin) / wide);
            let deep = 1.0 - lean * x;
            (x / deep * 400.0 + 200.0, y / deep * 400.0 + 50.0)
        }
    }

    fn sees(size: (usize, usize), light: &[u8]) -> Option<u64> {
        find(Look { light, width: size.0, height: size.1 }).map(|c| c.number)
    }

    #[test]
    fn straight_tilted_and_from_the_side() {
        let size = (960, 720);
        for (i, turn) in [0.0, 7.0, -20.0, 45.0, 90.0, 180.0, 200.0].into_iter().enumerate() {
            for lean in [0.0, 0.35, -0.35] {
                let number = 26560102031 + i as u64 * 7919;
                let (ink, paper) = if i % 2 == 0 { (240.0, 40.0) } else { (20.0, 170.0) };
                let light = photo(number, size, ink, paper, 24.0, 1, posed(size, 560.0, turn, lean));
                assert_eq!(sees(size, &light), Some(number), "girato di {turn}, di lato {lean}");
            }
        }
    }

    #[test]
    fn small_large_and_blurred() {
        let size = (1280, 720);
        for (wide, blur) in [(260.0, 0), (330.0, 1), (640.0, 3), (1240.0, 4)] {
            let light = photo(67775490487, size, 250.0, 90.0, 12.0, blur, posed(size, wide, 3.0, 0.1));
            assert_eq!(sees(size, &light), Some(67775490487), "largo {wide}, sfocato {blur}");
        }
    }

    #[test]
    fn nothing_where_there_is_no_code() {
        let size = (640, 480);
        let lines: Vec<u8> = (0..size.0 * size.1).map(|i| if i % size.0 % 12 < 6 && i / size.0 % 60 < 40 { 230 } else { 20 }).collect();
        assert_eq!(sees(size, &lines), None);
        assert_eq!(sees(size, &vec![128; size.0 * size.1]), None);
        assert_eq!(find(Look { light: &[], width: 640, height: 480 }), None);
    }
}
