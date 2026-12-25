//! Lo spazio: oggetti in tre dimensioni proiettati sullo schermo e riempiti pixel per pixel, in ordine di
//! profondità. Il piano `z = 0` combacia con lo schermo, misurato in punti: chi sta lì si dispone come una
//! pagina normale; `z` cresce allontanandosi.

use crate::shapes::{Outline, RAYS};
use resvg::tiny_skia::{FillRule, Paint, Path, PathBuilder, PixmapMut, Stroke, Transform};
use std::sync::Arc;

pub type Point = [f32; 3];
pub type Color = [u8; 3];

/// La distanza dell'occhio dallo schermo.
pub const EYE: f32 = 900.0;
/// Più vicino di così all'occhio non si disegna.
const NEAR: f32 = -EYE * 0.86;

/// Dove sta un oggetto e com'è girato.
#[derive(Debug, Clone, Copy)]
pub struct Pose {
    turn: [[f32; 3]; 3],
    at: Point,
}

impl Pose {
    pub fn at(x: f32, y: f32, z: f32) -> Self {
        Self { turn: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], at: [x, y, z] }
    }

    fn with(self, other: [[f32; 3]; 3]) -> Self {
        let turn = std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| self.turn[r][k] * other[k][c]).sum()));
        Self { turn, at: self.at }
    }

    /// Attorno all'asse orizzontale: positivo inclina indietro la cima.
    pub fn pitch(self, angle: f32) -> Self {
        let (s, c) = angle.sin_cos();
        self.with([[1.0, 0.0, 0.0], [0.0, c, s], [0.0, -s, c]])
    }

    /// Attorno all'asse verticale: positivo allontana il lato destro.
    pub fn yaw(self, angle: f32) -> Self {
        let (s, c) = angle.sin_cos();
        self.with([[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]])
    }

    /// Sul piano, in senso orario.
    pub fn roll(self, angle: f32) -> Self {
        let (s, c) = angle.sin_cos();
        self.with([[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]])
    }

    pub fn scale(self, by: f32) -> Self {
        self.with([[by, 0.0, 0.0], [0.0, by, 0.0], [0.0, 0.0, by]])
    }

    /// Si sposta lungo i propri assi.
    pub fn shift(self, x: f32, y: f32, z: f32) -> Self {
        Self { at: self.point([x, y, z]), ..self }
    }

    pub fn point(&self, p: Point) -> Point {
        std::array::from_fn(|r| self.turn[r][0] * p[0] + self.turn[r][1] * p[1] + self.turn[r][2] * p[2] + self.at[r])
    }

    /// Una direzione, lunga 1.
    pub fn direction(&self, p: Point) -> Point {
        let d: Point = std::array::from_fn(|r| self.turn[r][0] * p[0] + self.turn[r][1] * p[1] + self.turn[r][2] * p[2]);
        let long = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6);
        d.map(|v| v / long)
    }

    pub fn depth(&self) -> f32 {
        self.at[2]
    }
}

/// Un'immagine con le sue copie dimezzate, per non sfarfallare da lontano. I colori hanno già dentro la
/// trasparenza.
pub struct Picture {
    levels: Vec<(u32, u32, Vec<[u8; 4]>)>,
    /// Non ha buchi: si copia senza mescolare.
    solid: bool,
}

impl Picture {
    pub fn new(width: u32, height: u32, pixels: Vec<[u8; 4]>) -> Self {
        let solid = pixels.iter().all(|p| p[3] == 255);
        let mut levels = vec![(width.max(1), height.max(1), pixels)];
        while let Some((w, h, from)) = levels.last().filter(|l| l.0 > 8 && l.1 > 8) {
            let (nw, nh) = (w / 2, h / 2);
            let mut half = Vec::with_capacity((nw * nh) as usize);
            for y in 0..nh {
                for x in 0..nw {
                    let at = |dx: u32, dy: u32| from[((y * 2 + dy) * w + x * 2 + dx) as usize];
                    let four = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
                    half.push(std::array::from_fn(|c| ((four.iter().map(|p| u32::from(p[c])).sum::<u32>() + 2) / 4) as u8));
                }
            }
            levels.push((nw, nh, half));
        }
        Self { levels, solid }
    }

    pub fn from_rgb(image: &image::RgbImage) -> Self {
        Self::new(image.width(), image.height(), image.pixels().map(|p| [p[0], p[1], p[2], 255]).collect())
    }

    pub fn size(&self) -> (f32, f32) {
        (self.levels[0].0 as f32, self.levels[0].1 as f32)
    }

    pub fn pixels(&self) -> &[[u8; 4]] {
        &self.levels[0].2
    }

    /// `step`: quanti punti dell'immagine ci sono in un pixel dello schermo.
    fn level(&self, step: f32) -> usize {
        (step.max(1.0).log2() + 0.25) as usize
    }

    #[inline]
    fn sample(level: &(u32, u32, Vec<[u8; 4]>), u: f32, v: f32) -> [f32; 4] {
        let (w, h, pixels) = level;
        let x = (u * *w as f32 - 0.5).clamp(0.0, (*w - 1) as f32);
        let y = (v * *h as f32 - 0.5).clamp(0.0, (*h - 1) as f32);
        let (x0, y0) = (x as u32, y as u32);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (((x - x0 as f32) * 256.0) as i32, ((y - y0 as f32) * 256.0) as i32);
        let (top, low) = ((y0 * w) as usize, (y1 * w) as usize);
        let (a, b) = (pixels[top + x0 as usize], pixels[top + x1 as usize]);
        let (c, d) = (pixels[low + x0 as usize], pixels[low + x1 as usize]);
        std::array::from_fn(|i| {
            let up = i32::from(a[i]) * 256 + (i32::from(b[i]) - i32::from(a[i])) * fx;
            let down = i32::from(c[i]) * 256 + (i32::from(d[i]) - i32::from(c[i])) * fx;
            (up * 256 + (down - up) * fy) as f32 * (1.0 / 65_536.0)
        })
    }
}

/// Un pixel tra quattro, con le coordinate in sessantaquattromillesimi già dentro all'immagine.
#[inline(always)]
fn fast(level: &(u32, u32, Vec<[u8; 4]>), x: i32, y: i32) -> [i32; 3] {
    let (w, h, pixels) = level;
    let (x, y) = (x.max(0), y.max(0));
    let (x0, y0) = (((x >> 16) as usize).min(*w as usize - 1), ((y >> 16) as usize).min(*h as usize - 1));
    let (x1, low) = ((x0 + 1).min(*w as usize - 1), (y0 + 1).min(*h as usize - 1) * *w as usize);
    let top = y0 * *w as usize;
    let (fx, fy) = ((x >> 8) & 255, (y >> 8) & 255);
    let (a, b, c, d) = (pixels[top + x0], pixels[top + x1], pixels[low + x0], pixels[low + x1]);
    std::array::from_fn(|i| {
        let up = i32::from(a[i]) * 256 + (i32::from(b[i]) - i32::from(a[i])) * fx;
        let down = i32::from(c[i]) * 256 + (i32::from(d[i]) - i32::from(c[i])) * fx;
        (up * 256 + (down - up) * fy) >> 16
    })
}

/// Di che cosa è fatto un riquadro.
#[derive(Clone)]
pub enum Skin {
    Flat(Color),
    /// Un'immagine, o il suo pezzo da `(u, v)` a `(u, v)`.
    Image(Arc<Picture>, [f32; 4]),
}

/// Come si presenta un riquadro.
#[derive(Clone)]
pub struct Face {
    pub skin: Skin,
    /// Gli angoli tondi, nelle misure dell'oggetto.
    pub round: f32,
    /// La sagoma che lo ritaglia, grande quanto il lato corto.
    pub cut: Option<Box<Outline>>,
    pub alpha: f32,
    /// Quanta luce prende: 1 è il suo colore.
    pub light: f32,
    /// Quanto sfuma il bordo: serve alle ombre.
    pub blur: f32,
    /// Quanto svanisce verso il basso, per i riflessi.
    pub melt: f32,
    /// La striscia di luce che attraversa le carte, coi colori dell'arcobaleno: dove sta e quanto è forte.
    pub foil: Option<(f32, f32)>,
}

impl Default for Face {
    fn default() -> Self {
        Self { skin: Skin::Flat([0; 3]), round: 0.0, cut: None, alpha: 1.0, light: 1.0, blur: 0.0, melt: 0.0, foil: None }
    }
}

impl Face {
    pub fn flat(color: Color) -> Self {
        Self { skin: Skin::Flat(color), ..Default::default() }
    }

    pub fn image(picture: &Arc<Picture>) -> Self {
        Self { skin: Skin::Image(picture.clone(), [0.0, 0.0, 1.0, 1.0]), ..Default::default() }
    }

    pub fn round(self, round: f32) -> Self {
        Self { round, ..self }
    }

    pub fn light(self, light: f32) -> Self {
        Self { light, ..self }
    }

    pub fn alpha(self, alpha: f32) -> Self {
        Self { alpha: alpha.clamp(0.0, 1.0), ..self }
    }

    pub fn cut(self, outline: Outline) -> Self {
        Self { cut: Some(Box::new(outline)), ..self }
    }
}

struct Quad {
    /// Angolo, poi quello a destra e quello in basso: punti dello schermo e vicinanza.
    corners: [(f32, f32); 4],
    /// `u`, `v` e 1, divisi per la distanza: `a·x + b·y + c`.
    plane: [[f32; 3]; 3],
    size: (f32, f32),
    face: Face,
    level: usize,
}

enum Shape {
    Quad(Box<Quad>),
    Patch(Patch),
    Fill(Path, Color, f32),
    Line(Path, Color, f32, f32),
    /// Luce che si somma: centro, raggio, colore e forza.
    Glow((f32, f32), f32, Color, f32),
}

/// Quattro angoli e un colore: i mattoni di palazzi, fianchi e nastri, che sono centinaia.
struct Patch {
    corners: [(f32, f32); 4],
    color: Color,
    alpha: f32,
}

impl Patch {
    fn draw(&self, pixels: &mut [u8], width: usize, first: usize, rows: usize, scale: f32) {
        let at = self.corners.map(|(x, y)| (x * scale, y * scale));
        let turned: f32 = (0..4).map(|i| at[i].0 * at[(i + 1) % 4].1 - at[(i + 1) % 4].0 * at[i].1).sum();
        if turned.abs() < 0.02 {
            return;
        }
        let way = turned.signum();
        // Ogni lato come distanza dal bordo, positiva dentro. Mezzo decimo in più chiude le fessure tra vicini.
        let mut edges = [(0.0f32, 0.0f32, f32::MAX); 4];
        for i in 0..4 {
            let ((ax, ay), (bx, by)) = (at[i], at[(i + 1) % 4]);
            let long = (bx - ax).hypot(by - ay);
            if long > 1e-3 {
                let (nx, ny) = (way * (ay - by) / long, way * (bx - ax) / long);
                edges[i] = (nx, ny, 0.62 - nx * ax - ny * ay);
            }
        }
        let bound = |of: fn(&(f32, f32)) -> f32| (at.iter().map(of).fold(f32::MAX, f32::min) - 1.0, at.iter().map(of).fold(f32::MIN, f32::max) + 1.0);
        let ((left, right), (top, low)) = (bound(|p| p.0), bound(|p| p.1));
        let from = (top.max(first as f32) as usize).max(first);
        let to = (low.ceil().max(0.0) as usize).min(first + rows);
        let (left, right) = (left.max(0.0), right.min(width as f32));
        let color = self.color.map(f32::from);
        for y in from..to {
            let cy = y as f32 + 0.5;
            // Dove ogni lato comincia e dove è già pieno: in mezzo non serve più guardare.
            let (mut start, mut end, mut full, mut last) = (left, right, left, right);
            for (nx, ny, c) in edges {
                if c == f32::MAX {
                    continue;
                }
                let here = ny * cy + c;
                if nx.abs() < 1e-4 {
                    if here <= 0.0 {
                        end = start - 1.0;
                    } else if here < 1.0 {
                        last = full - 1.0;
                    }
                } else if nx > 0.0 {
                    start = start.max(-here / nx);
                    full = full.max((1.0 - here) / nx);
                } else {
                    end = end.min(-here / nx);
                    last = last.min((1.0 - here) / nx);
                }
            }
            let (start, end) = ((start - 0.5).floor().max(0.0) as usize, ((end + 0.5).ceil().max(0.0) as usize).min(width));
            let line = (y - first) * width * 4;
            let opaque = self.alpha >= 0.998;
            for x in start..end {
                let cx = x as f32 + 0.5;
                let to = &mut pixels[line + x * 4..line + x * 4 + 3];
                if opaque && cx >= full && cx <= last {
                    to.copy_from_slice(&self.color);
                    continue;
                }
                let cover = edges.iter().fold(1.0f32, |all, (nx, ny, c)| all.min(nx * cx + ny * cy + c));
                if cover <= 0.0 {
                    continue;
                }
                let alpha = cover * self.alpha;
                for (to, c) in to.iter_mut().zip(color) {
                    *to = (f32::from(*to) + (c - f32::from(*to)) * alpha) as u8;
                }
            }
        }
    }
}

/// Ciò che si vede in un istante, dal fondo al davanti.
#[derive(Default)]
pub struct Scene {
    shapes: Vec<(f32, f32, Shape)>,
    /// Chi si disegna più avanti della sua profondità, o più indietro.
    pub bias: f32,
    /// Ciò che si aggiunge ora sta lontano da tutto: si disegna piccolo e si allarga, un po' sfocato.
    pub far: bool,
    behind: Vec<(f32, usize)>,
    order: Vec<(f32, usize)>,
    /// Il centro dello sguardo.
    pub look: (f32, f32),
}

/// Da un punto dello spazio allo schermo; il terzo numero è quanto lo ingrandisce la vicinanza.
pub fn project(look: (f32, f32), p: Point) -> (f32, f32, f32) {
    let near = EYE / (EYE + p[2].max(NEAR));
    (look.0 + (p[0] - look.0) * near, look.1 + (p[1] - look.1) * near, near)
}

/// La luce viene dall'alto a sinistra, da dietro chi guarda.
pub fn lit(normal: Point) -> f32 {
    const SUN: Point = [-0.36, -0.58, -0.73];
    let towards = normal[0] * SUN[0] + normal[1] * SUN[1] + normal[2] * SUN[2];
    0.62 + 0.44 * towards.max(-0.35)
}

impl Scene {
    pub fn new(look: (f32, f32)) -> Self {
        Self { look, ..Default::default() }
    }

    pub fn len(&self) -> usize {
        self.shapes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty()
    }

    fn push(&mut self, depth: f32, top: f32, low: f32, shape: Shape) {
        let place = (depth - self.bias, self.shapes.len());
        if self.far { self.behind.push(place) } else { self.order.push(place) }
        self.shapes.push((top, low, shape));
    }

    pub fn see(&self, p: Point) -> (f32, f32, f32) {
        project(self.look, p)
    }

    /// Un riquadro largo `w` e alto `h`, centrato nella posa.
    pub fn quad(&mut self, pose: &Pose, w: f32, h: f32, face: Face) {
        if face.alpha <= 0.004 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let space = [[-w, -h], [w, -h], [w, h], [-w, h]].map(|[x, y]| pose.point([x / 2.0, y / 2.0, 0.0]));
        if space.iter().any(|p| p[2] <= NEAR) {
            return;
        }
        let seen = space.map(|p| self.see(p));
        let (a, b, d) = (seen[0], seen[1], seen[3]);
        let area = (b.0 - a.0) * (d.1 - a.1) - (d.0 - a.0) * (b.1 - a.1);
        if area.abs() < 0.05 {
            return;
        }
        // Tre valori noti in tre punti: il piano che ci passa.
        let plane = |va: f32, vb: f32, vd: f32| {
            let x = ((vb - va) * (d.1 - a.1) - (vd - va) * (b.1 - a.1)) / area;
            let y = ((vd - va) * (b.0 - a.0) - (vb - va) * (d.0 - a.0)) / area;
            [x, y, va - x * a.0 - y * a.1]
        };
        let plane = [plane(0.0, b.2, 0.0), plane(0.0, 0.0, d.2), plane(a.2, b.2, d.2)];
        let level = match &face.skin {
            Skin::Image(picture, part) => {
                let (pw, _) = picture.size();
                let wide = (b.0 - a.0).hypot(b.1 - a.1).max((seen[2].0 - d.0).hypot(seen[2].1 - d.1));
                picture.level(pw * (part[2] - part[0]).abs() / wide.max(1.0)).min(picture.levels.len() - 1)
            }
            Skin::Flat(_) => 0,
        };
        let corners = seen.map(|p| (p.0, p.1));
        let extra = 2.0 + face.blur * seen.iter().map(|p| p.2).fold(0.0, f32::max);
        let top = corners.iter().map(|c| c.1).fold(f32::MAX, f32::min) - extra;
        let low = corners.iter().map(|c| c.1).fold(f32::MIN, f32::max) + extra;
        let depth = space.iter().map(|p| p[2]).sum::<f32>() / 4.0;
        self.push(depth, top, low, Shape::Quad(Box::new(Quad { corners, plane, size: (w, h), face, level })));
    }

    /// Un riquadro qualunque dati i quattro angoli in ordine, di un colore solo.
    pub fn patch(&mut self, corners: [Point; 4], color: Color, light: f32, alpha: f32) {
        if alpha <= 0.004 || corners.iter().any(|p| p[2] <= NEAR) {
            return;
        }
        let depth = corners.iter().map(|p| p[2]).sum::<f32>() / 4.0;
        let seen = corners.map(|p| self.see(p)).map(|p| (p.0, p.1));
        let top = seen.iter().map(|p| p.1).fold(f32::MAX, f32::min) - 1.5;
        let low = seen.iter().map(|p| p.1).fold(f32::MIN, f32::max) + 1.5;
        self.push(depth, top, low, Shape::Patch(Patch { corners: seen, color: shade(color, light), alpha: alpha.min(1.0) }));
    }

    /// Un poligono nello spazio.
    pub fn area(&mut self, points: &[Point], depth: f32, color: Color, alpha: f32) {
        if points.iter().any(|p| p[2] <= NEAR) {
            return;
        }
        let mut path = PathBuilder::with_capacity(points.len() + 2, points.len() + 1);
        for (i, p) in points.iter().enumerate() {
            let (x, y, _) = self.see(*p);
            if i == 0 { path.move_to(x, y) } else { path.line_to(x, y) }
        }
        path.close();
        if let Some(path) = path.finish() {
            self.fill(path, depth, color, alpha);
        }
    }

    /// Un tracciato già sullo schermo.
    pub fn fill(&mut self, path: Path, depth: f32, color: Color, alpha: f32) {
        let bounds = path.bounds();
        self.push(depth, bounds.top() - 1.0, bounds.bottom() + 1.0, Shape::Fill(path, color, alpha.clamp(0.0, 1.0)));
    }

    pub fn line(&mut self, path: Path, depth: f32, width: f32, color: Color, alpha: f32) {
        let bounds = path.bounds();
        self.push(depth, bounds.top() - width, bounds.bottom() + width, Shape::Line(path, color, width, alpha.clamp(0.0, 1.0)));
    }

    pub fn glow(&mut self, at: Point, radius: f32, color: Color, power: f32) {
        if power <= 0.004 || at[2] <= NEAR {
            return;
        }
        let (x, y, near) = self.see(at);
        let radius = radius * near;
        // Le luci grandi stanno sempre dietro a tutto, e sfocate sono uguali.
        let keep = std::mem::replace(&mut self.far, self.far || radius > 90.0);
        self.push(at[2], y - radius, y + radius, Shape::Glow((x, y), radius, color, power));
        self.far = keep;
    }

    /// Una scatola con la faccia davanti fatta di `front`, i fianchi e il retro di `side`.
    pub fn slab(&mut self, pose: &Pose, (w, h, deep): (f32, f32, f32), front: Face, side: Color) {
        let normal = pose.direction([0.0, 0.0, -1.0]);
        let light = lit(normal);
        let middle = pose.point([0.0, 0.0, 0.0]);
        let sees = |normal: Point, on: Point| {
            let to = [self.look.0 - on[0], self.look.1 - on[1], -EYE - on[2]];
            normal[0] * to[0] + normal[1] * to[1] + normal[2] * to[2] > 0.0
        };
        let (hw, hh, hd) = (w / 2.0, h / 2.0, deep / 2.0);
        let corner = |x: f32, y: f32, z: f32| pose.point([x * hw, y * hh, z * hd]);
        let alpha = front.alpha;
        let round = front.round.min(w.min(h) / 2.0);
        let mut sides: Vec<([Point; 4], f32)> = Vec::with_capacity(4);
        for (nx, ny) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0f32)] {
            let normal = pose.direction([nx, ny, 0.0]);
            if sees(normal, corner(nx, ny, 0.0)) {
                // Gli spigoli tondi accorciano i fianchi.
                let (sx, sy) = (1.0 - round * 0.6 / hw, 1.0 - round * 0.6 / hh);
                let (a, b) = if nx != 0.0 { ((nx, -sy), (nx, sy)) } else { ((-sx, ny), (sx, ny)) };
                sides.push(([corner(a.0, a.1, -1.0), corner(b.0, b.1, -1.0), corner(b.0, b.1, 1.0), corner(a.0, a.1, 1.0)], lit(normal)));
            }
        }
        let facing = sees(normal, corner(0.0, 0.0, -1.0));
        let keep = self.bias;
        let front_pose = pose.shift(0.0, 0.0, -hd);
        let back_pose = pose.shift(0.0, 0.0, hd);
        // Il retro, i fianchi, il davanti: l'ordine giusto per una scatola, tenuto insieme dalla sua profondità.
        let level = |scene: &mut Self, of: &Pose, step: f32| scene.bias = keep + of.depth() - middle[2] + step;
        let back = Face { round, alpha, ..Face::flat(side) };
        if facing {
            level(self, &back_pose, 0.0);
            self.quad(&back_pose, w, h, back.clone().light(0.62));
        } else {
            level(self, &front_pose, 0.0);
            self.quad(&front_pose, w, h, front.clone().light(0.6));
        }
        for (points, light) in sides {
            let depth = points.iter().map(|p| p[2]).sum::<f32>() / 4.0;
            self.bias = keep + depth - middle[2] + 0.01;
            self.patch(points, side, light, alpha);
        }
        if facing {
            level(self, &front_pose, 0.02);
            let light = front.light * light;
            self.quad(&front_pose, w, h, front.light(light));
        } else {
            level(self, &back_pose, 0.02);
            self.quad(&back_pose, w, h, back.light(lit(pose.direction([0.0, 0.0, 1.0]))));
        }
        self.bias = keep;
    }

    /// Una sagoma con lo spessore: come una moneta, ma nella forma che si vuole.
    pub fn medal(&mut self, pose: &Pose, radius: f32, deep: f32, outline: &Outline, front: Face, back: Face, side: Color) {
        let middle = pose.depth();
        let normal = pose.direction([0.0, 0.0, -1.0]);
        let on = pose.point([0.0, 0.0, 0.0]);
        let to = [self.look.0 - on[0], self.look.1 - on[1], -EYE - on[2]];
        let facing = normal[0] * to[0] + normal[1] * to[1] + normal[2] * to[2] > 0.0;
        let hd = deep / 2.0;
        let rim = |i: usize, z: f32| {
            let (x, y) = outline.point(i);
            pose.point([x * radius, y * radius, z])
        };
        let keep = self.bias;
        // Tutto lo spessore di un colore, poi i pezzi di bordo che si vedono: così non restano fessure.
        let (far, near) = if facing { (hd, -hd) } else { (-hd, hd) };
        let points: Vec<Point> = (0..RAYS).map(|i| rim(i, far)).collect();
        self.bias = keep;
        self.area(&points, middle, shade(side, 0.62), front.alpha);
        let step = 2;
        for i in (0..RAYS).step_by(step) {
            let (a, b) = (rim(i, far), rim(i + step, far));
            let (c, d) = (rim(i + step, near), rim(i, near));
            let (x, y) = outline.point(i);
            let (x2, y2) = outline.point(i + step);
            let normal = pose.direction([y2 - y, x - x2, 0.0]);
            let to = [self.look.0 - a[0], self.look.1 - a[1], -EYE - a[2]];
            if normal[0] * to[0] + normal[1] * to[1] + normal[2] * to[2] > -40.0 {
                let depth = (a[2] + b[2] + c[2] + d[2]) / 4.0;
                self.bias = keep + depth - middle + 0.01;
                self.patch([a, b, c, d], side, lit(normal), front.alpha);
            }
        }
        self.bias = keep + pose.shift(0.0, 0.0, near).depth() - middle + 0.02;
        let mut face = if facing { front } else { back };
        face.light *= if facing { lit(normal) } else { lit(normal.map(|n| -n)) };
        // Girata, si vede dal retro: l'immagine torna dritta.
        let turned = if facing { pose.shift(0.0, 0.0, near) } else { pose.shift(0.0, 0.0, near).yaw(std::f32::consts::PI) };
        let mut cut = *outline;
        if !facing {
            cut.0 = std::array::from_fn(|i| outline.0[(RAYS + RAYS / 2 - i) % RAYS]);
        }
        self.quad(&turned, radius * 2.32, radius * 2.32, face.cut(cut));
        self.bias = keep;
    }

    /// L'ombra morbida di una cosa larga `w` e alta `h`, un po' più in basso e dietro.
    pub fn shadow(&mut self, pose: &Pose, w: f32, h: f32, round: f32, power: f32) {
        let mut under = pose.shift(0.0, 0.0, 30.0);
        under.at[1] += h * 0.06 + 6.0;
        self.quad(&under, w, h, Face { round, blur: 26.0, alpha: 0.42 * power, ..Face::flat([0, 0, 0]) });
    }

    /// Mette in ordine: prima chi sta lontano. A parità resta l'ordine in cui si è aggiunto.
    fn sort(&mut self) {
        for order in [&mut self.order, &mut self.behind] {
            order.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        }
    }

    /// Le cose lontane, in un'immagine piccola: `scale` è il suo.
    pub fn draw_far(&mut self, pixels: &mut [u8], width: usize, scale: f32) {
        self.sort();
        self.band(&self.behind, pixels, width, 0, scale);
    }

    /// Disegna in un'immagine larga `width` pixel, `scale` pixel per punto. I pixel hanno già lo sfondo.
    pub fn draw(&mut self, pixels: &mut [u8], width: usize, scale: f32, hands: usize) {
        self.sort();
        let height = pixels.len() / 4 / width.max(1);
        let rows = height.div_ceil(hands.max(1)).max(1);
        let this = &*self;
        if hands <= 1 {
            return this.band(&this.order, pixels, width, 0, scale);
        }
        std::thread::scope(|all| {
            for (i, band) in pixels.chunks_mut(rows * width * 4).enumerate() {
                all.spawn(move || this.band(&this.order, band, width, i * rows, scale));
            }
        });
    }

    /// Una striscia dello schermo, dalla riga `first`.
    fn band(&self, order: &[(f32, usize)], pixels: &mut [u8], width: usize, first: usize, scale: f32) {
        let rows = pixels.len() / 4 / width.max(1);
        let (from, to) = (first as f32 / scale, (first + rows) as f32 / scale);
        let place = Transform::from_row(scale, 0.0, 0.0, scale, 0.0, -(first as f32));
        for (_, i) in order {
            let (top, low, shape) = &self.shapes[*i];
            if *low < from || *top > to {
                continue;
            }
            match shape {
                Shape::Quad(quad) => quad.draw(pixels, width, first, rows, scale),
                Shape::Patch(patch) => patch.draw(pixels, width, first, rows, scale),
                Shape::Glow(at, radius, color, power) => glow(pixels, width, first, rows, scale, *at, *radius, *color, *power),
                Shape::Fill(path, color, alpha) => {
                    if let Some(mut map) = PixmapMut::from_bytes(pixels, width as u32, rows as u32) {
                        map.fill_path(path, &paint(*color, *alpha), FillRule::Winding, place, None);
                    }
                }
                Shape::Line(path, color, wide, alpha) => {
                    if let Some(mut map) = PixmapMut::from_bytes(pixels, width as u32, rows as u32) {
                        let stroke = Stroke { width: *wide, line_cap: resvg::tiny_skia::LineCap::Round, line_join: resvg::tiny_skia::LineJoin::Round, ..Default::default() };
                        map.stroke_path(path, &paint(*color, *alpha), &stroke, place, None);
                    }
                }
            }
        }
    }
}

fn paint(color: Color, alpha: f32) -> Paint<'static> {
    let mut paint = Paint { anti_alias: true, ..Default::default() };
    paint.set_color_rgba8(color[0], color[1], color[2], (alpha * 255.0) as u8);
    paint
}

pub fn shade(color: Color, light: f32) -> Color {
    color.map(|c| (f32::from(c) * light + (light - 1.0).max(0.0) * 60.0).clamp(0.0, 255.0) as u8)
}

pub fn blend(a: Color, b: Color, part: f32) -> Color {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * part.clamp(0.0, 1.0)) as u8)
}

#[allow(clippy::too_many_arguments)]
fn glow(pixels: &mut [u8], width: usize, first: usize, rows: usize, scale: f32, at: (f32, f32), radius: f32, color: Color, power: f32) {
    let (cx, cy, r) = (at.0 * scale, at.1 * scale, radius * scale);
    let from = ((cy - r).floor().max(first as f32) as usize).max(first);
    let to = ((cy + r).ceil().max(0.0) as usize).min(first + rows);
    let color = color.map(|c| f32::from(c) * power);
    for y in from..to {
        let dy = (y as f32 + 0.5 - cy) / r;
        let room = 1.0 - dy * dy;
        if room <= 0.0 {
            continue;
        }
        let half = room.sqrt() * r;
        let (left, right) = ((cx - half).max(0.0) as usize, ((cx + half).max(0.0) as usize).min(width));
        let line = (y - first) * width;
        for x in left..right {
            let dx = (x as f32 + 0.5 - cx) / r;
            let light = (room - dx * dx).max(0.0);
            let light = light * light;
            let at = (line + x) * 4;
            for c in 0..3 {
                let to = &mut pixels[at + c];
                // Come due luci sovrapposte: non brucia mai.
                let add = color[c] * light;
                *to = (f32::from(*to) + add * (1.0 - f32::from(*to) / 255.0)) as u8;
            }
        }
    }
}

impl Quad {
    /// I pixel da guardare in una riga: tra il bordo sinistro e il destro, con un po' di agio.
    fn span(&self, y: f32, scale: f32, extra: f32) -> Option<(f32, f32)> {
        let (mut left, mut right) = (f32::MAX, f32::MIN);
        for i in 0..4 {
            let ((ax, ay), (bx, by)) = (self.corners[i], self.corners[(i + 1) % 4]);
            let (ax, ay, bx, by) = (ax * scale, ay * scale, bx * scale, by * scale);
            let (low, high) = (y - extra - 0.5, y + extra + 0.5);
            if ay.max(by) < low || ay.min(by) > high {
                continue;
            }
            if (by - ay).abs() < 1e-3 {
                (left, right) = (left.min(ax.min(bx)), right.max(ax.max(bx)));
                continue;
            }
            for edge in [low, high] {
                let part = ((edge - ay) / (by - ay)).clamp(0.0, 1.0);
                let x = ax + (bx - ax) * part;
                (left, right) = (left.min(x), right.max(x));
            }
        }
        (left <= right).then_some((left - extra - 1.0, right + extra + 1.0))
    }

    fn draw(&self, pixels: &mut [u8], width: usize, first: usize, rows: usize, scale: f32) {
        let face = &self.face;
        let near = self.plane[2];
        let blur = face.blur;
        let grown = blur * self.corners.iter().map(|c| near[0] * c.0 + near[1] * c.1 + near[2]).fold(0.0, f32::max) * scale;
        let top = self.corners.iter().map(|c| c.1).fold(f32::MAX, f32::min) * scale - grown - 1.0;
        let low = self.corners.iter().map(|c| c.1).fold(f32::MIN, f32::max) * scale + grown + 1.0;
        let from = (top.floor().max(first as f32) as usize).max(first);
        let to = (low.ceil().max(0.0) as usize).min(first + rows);
        let step = 1.0 / scale;
        let [pu, pv, pw] = self.plane;
        let (w, h) = self.size;
        let (hw, hh) = (w / 2.0, h / 2.0);
        let round = face.round.min(hw).min(hh);
        let radius = hw.min(hh) / 1.16;
        let safe = face.cut.as_ref().map(|c| c.smallest() * radius * 0.97);
        let largest = face.cut.as_ref().map_or(0.0, |c| c.largest() * radius);
        // Un pezzo tutto dentro, lontano dai bordi, dove basta riempire: un cerchio o un rettangolo più piccoli.
        let pixel = step / self.corners.iter().map(|c| near[0] * c.0 + near[1] * c.1 + near[2]).fold(f32::MAX, f32::min).max(1e-3);
        let edge = blur + pixel * 2.5;
        let (bx, by) = (hw - round * 0.3 - edge, hh - round * 0.3 - edge);
        let disc = safe.map(|s| (s - edge).max(0.0).powi(2));
        let within = |lx: f32, ly: f32| disc.map_or(lx.abs() < bx && ly.abs() < by, |d| lx * lx + ly * ly < d);
        let plain = face.melt <= 0.0 && match &face.skin { Skin::Flat(_) => true, Skin::Image(picture, _) => picture.solid };
        let shine = (face.light * 256.0) as i32;
        let flat = match &face.skin {
            Skin::Flat(color) => color.map(|c| f32::from(c)),
            Skin::Image(..) => [0.0; 3],
        };
        let lift = (face.light - 1.0).max(0.0) * 60.0;
        for y in from..to {
            let sy = (y as f32 + 0.5) * step;
            let Some((left, right)) = self.span(y as f32 + 0.5, scale, grown) else { continue };
            let (left, right) = (left.max(0.0) as usize, (right.max(0.0) as usize).min(width));
            let line = (y - first) * width;
            let spot = |x: usize| {
                let sx = (x as f32 + 0.5) * step;
                let far = 1.0 / (pw[0] * sx + pw[1] * sy + pw[2]).max(1e-5);
                ((pu[0] * sx + pu[1] * sy + pu[2]) * far, (pv[0] * sx + pv[1] * sy + pv[2]) * far)
            };
            const RUN: usize = 12;
            let mut x = left;
            let mut ahead = None;
            while x < right {
                if plain && x + RUN < right {
                    let (a, b) = (ahead.unwrap_or_else(|| spot(x)), spot(x + RUN));
                    ahead = Some(b);
                    if within(a.0 * w - hw, a.1 * h - hh) && within(b.0 * w - hw, b.1 * h - hh) {
                        self.run(&mut pixels[(line + x) * 4..(line + x + RUN) * 4], a, b, shine, lift);
                        x += RUN;
                        continue;
                    }
                }
                ahead = None;
                // Un pezzo sul bordo: pixel per pixel.
                let stop = (x + RUN).min(right);
                let from = std::mem::replace(&mut x, stop);
                for x in from..stop {
                let sx = (x as f32 + 0.5) * step;
                let over = pw[0] * sx + pw[1] * sy + pw[2];
                if over <= 1e-5 {
                    continue;
                }
                let far = 1.0 / over;
                let u = (pu[0] * sx + pu[1] * sy + pu[2]) * far;
                let v = (pv[0] * sx + pv[1] * sy + pv[2]) * far;
                let (lx, ly) = (u * w - hw, v * h - hh);
                // Quanto si è fuori dal bordo, e da che parte: solo vicino al bordo serve la misura precisa.
                let mut cover = 1.0;
                let (off, nx, ny) = match (&face.cut, safe) {
                    (Some(cut), Some(safe)) => {
                        let away = lx * lx + ly * ly;
                        if away < safe * safe {
                            (f32::MIN, 0.0, 0.0)
                        } else if away > (largest + edge * 2.0).powi(2) {
                            continue;
                        } else {
                            let away = away.sqrt();
                            (away - cut.toward(lx, ly) * radius, lx / away, ly / away)
                        }
                    }
                    _ => {
                        let (qx, qy) = (lx.abs() - hw + round, ly.abs() - hh + round);
                        if qx > 0.0 && qy > 0.0 {
                            let away = qx.hypot(qy).max(1e-6);
                            (away - round, qx / away * lx.signum(), qy / away * ly.signum())
                        } else if qx > qy {
                            (qx - round, lx.signum(), 0.0)
                        } else {
                            (qy - round, 0.0, ly.signum())
                        }
                    }
                };
                if blur > 0.0 {
                    let p = ((off + blur) / (2.0 * blur)).clamp(0.0, 1.0);
                    cover = 1.0 - p * p * (3.0 - 2.0 * p);
                } else {
                    // Quante misure dell'oggetto ci sono in un pixel, nella direzione del bordo.
                    let (ux, uy) = ((pu[0] - u * pw[0]) * w, (pu[1] - u * pw[1]) * w);
                    let (vx, vy) = ((pv[0] - v * pw[0]) * h, (pv[1] - v * pw[1]) * h);
                    let across = (nx * ux + ny * vx).hypot(nx * uy + ny * vy) * far * step;
                    if off > -across {
                        cover = (0.5 - off / across.max(1e-6)).clamp(0.0, 1.0);
                    }
                }
                let mut alpha = cover * face.alpha;
                if face.melt > 0.0 {
                    alpha *= (1.0 - v * face.melt).clamp(0.0, 1.0);
                }
                if alpha <= 0.002 {
                    continue;
                }
                let (mut color, own) = match &face.skin {
                    Skin::Flat(_) => (flat, 1.0),
                    Skin::Image(picture, part) => {
                        let (u, v) = (part[0] + (part[2] - part[0]) * u, part[1] + (part[3] - part[1]) * v);
                        let c = Picture::sample(&picture.levels[self.level], u.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
                        ([c[0], c[1], c[2]], c[3] / 255.0)
                    }
                };
                for c in &mut color {
                    *c = *c * face.light + lift * own;
                }
                if let Some((where_, power)) = face.foil {
                    foil(&mut color, u, v, where_, power * own);
                }
                let at = (line + x) * 4;
                let keep = 1.0 - own * alpha;
                for (to, c) in pixels[at..at + 3].iter_mut().zip(color) {
                    *to = (f32::from(*to) * keep + c * alpha + 0.5).min(255.0) as u8;
                }
                }
            }
        }
    }

    /// Un tratto tutto dentro al riquadro, da `a` a `b` dell'immagine.
    #[inline]
    fn run(&self, pixels: &mut [u8], a: (f32, f32), b: (f32, f32), shine: i32, lift: f32) {
        let face = &self.face;
        let count = pixels.len() / 4;
        match &face.skin {
            Skin::Flat(color) => {
                let mut color = color.map(f32::from);
                color.iter_mut().for_each(|c| *c = (*c * face.light + lift).min(255.0));
                if face.foil.is_none() && face.alpha >= 0.998 {
                    let color = [color[0] as u8, color[1] as u8, color[2] as u8, 255];
                    pixels.as_chunks_mut::<4>().0.fill(color);
                } else {
                    let alpha = (face.alpha * 256.0) as i32;
                    let color = [color[0] as i32, color[1] as i32, color[2] as i32, 255];
                    for to in pixels.as_chunks_mut::<4>().0 {
                        for (to, c) in to.iter_mut().zip(color) {
                            *to = (i32::from(*to) + (((c - i32::from(*to)) * alpha) >> 8)) as u8;
                        }
                    }
                }
            }
            Skin::Image(picture, part) => {
                let level = &picture.levels[self.level];
                let (w, h) = (level.0 as f32, level.1 as f32);
                let place = |(u, v): (f32, f32)| ((part[0] + (part[2] - part[0]) * u) * w - 0.5, (part[1] + (part[3] - part[1]) * v) * h - 0.5);
                let (from, to) = (place(a), place(b));
                let fixed = |v: f32| (v * 65_536.0) as i32;
                let (mut x, mut y) = (fixed(from.0), fixed(from.1));
                let (dx, dy) = ((fixed(to.0) - x) / count as i32, (fixed(to.1) - y) / count as i32);
                let lift_i = lift as i32;
                let alpha = (face.alpha * 256.0) as i32;
                for (i, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let mut c = fast(level, x, y).map(|c| ((c * shine) >> 8) + lift_i);
                    (x, y) = (x + dx, y + dy);
                    if let Some((at, power)) = face.foil {
                        let p = i as f32 / count as f32;
                        let mut color = c.map(|c| c as f32);
                        foil(&mut color, a.0 + (b.0 - a.0) * p, a.1 + (b.1 - a.1) * p, at, power);
                        c = color.map(|c| c as i32);
                    }
                    for k in 0..3 {
                        let under = i32::from(pixel[k]);
                        pixel[k] = if alpha >= 256 { c[k].clamp(0, 255) } else { (under + (((c[k].min(255) - under) * alpha) >> 8)).clamp(0, 255) } as u8;
                    }
                }
            }
        }
    }
}

/// Il riflesso delle carte da collezione: una banda chiara e, attorno, i colori che cambiano.
#[inline]
fn foil(color: &mut [f32; 3], u: f32, v: f32, at: f32, power: f32) {
    let along = u * 0.72 + v * 0.5 - at;
    let band = (1.0 - (along * 4.2).abs()).max(0.0);
    let wide = (1.0 - (along * 1.5).abs()).max(0.0) * 0.6;
    // Un'onda a triangoli per ogni colore basta per l'arcobaleno, senza funzioni lente.
    let hue = along * 3.4 + v * 1.3;
    for (i, c) in color.iter_mut().enumerate() {
        let wave = ((hue + i as f32 / 3.0).rem_euclid(1.0) * 2.0 - 1.0).abs();
        let light = (band * band * 90.0 + wide * wave * 95.0) * power;
        *c += light * (1.0 - *c / 290.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    const WIDE: usize = 100;

    fn sheet() -> Vec<u8> {
        [0u8, 0, 0, 255].repeat(WIDE * WIDE)
    }

    fn red(pixels: &[u8], x: usize, y: usize) -> u8 {
        pixels[(y * WIDE + x) * 4]
    }

    #[test]
    fn the_screen_plane_stays_where_it_is_and_far_things_shrink() {
        assert_eq!(project((50.0, 50.0), [10.0, 20.0, 0.0]), (10.0, 20.0, 1.0));
        let (x, _, near) = project((50.0, 50.0), [10.0, 50.0, EYE]);
        assert_eq!((x, near), (30.0, 0.5));
        let turned = Pose::at(0.0, 0.0, 0.0).yaw(PI / 2.0).point([1.0, 0.0, 0.0]);
        assert!(turned[0].abs() < 1e-6 && (turned[2] - 1.0).abs() < 1e-6, "il lato destro si allontana");
        let back = Pose::at(0.0, 0.0, 0.0).pitch(PI / 2.0).point([0.0, -1.0, 0.0]);
        assert!((back[2] - 1.0).abs() < 1e-6, "la cima va indietro {back:?}");
        // Girare e tornare indietro non sposta niente.
        let p = Pose::at(3.0, 4.0, 5.0).yaw(0.7).pitch(-0.4).roll(1.2).roll(-1.2).pitch(0.4).yaw(-0.7).point([1.0, 2.0, 3.0]);
        assert!(p.iter().zip([4.0, 6.0, 8.0]).all(|(a, b)| (a - b).abs() < 1e-5));
    }

    #[test]
    fn a_flat_square_fills_exactly_its_place() {
        let mut scene = Scene::new((50.0, 50.0));
        scene.quad(&Pose::at(50.0, 50.0, 0.0), 40.0, 40.0, Face::flat([200, 0, 0]));
        let mut pixels = sheet();
        scene.draw(&mut pixels, WIDE, 1.0, 1);
        let lit = (0..WIDE * WIDE).filter(|i| pixels[i * 4] > 100).count();
        assert!((1560..=1640).contains(&lit), "{lit}");
        assert_eq!((red(&pixels, 50, 50), red(&pixels, 31, 31), red(&pixels, 28, 50)), (200, 200, 0));
    }

    #[test]
    fn near_covers_far_whatever_the_order() {
        for turn in [false, true] {
            let mut scene = Scene::new((50.0, 50.0));
            let mut both = [(0.0, [200, 0, 0]), (200.0, [90, 0, 0])];
            if turn {
                both.reverse();
            }
            for (z, color) in both {
                scene.quad(&Pose::at(50.0, 50.0, z), 40.0, 40.0, Face::flat(color));
            }
            let mut pixels = sheet();
            scene.draw(&mut pixels, WIDE, 1.0, 1);
            assert_eq!(red(&pixels, 50, 50), 200);
        }
    }

    #[test]
    fn textures_follow_the_perspective() {
        // Metà nera e metà rossa: girata, la metà lontana occupa meno schermo.
        let picture = Arc::new(Picture::new(64, 64, (0..64 * 64).map(|i| if i % 64 < 32 { [0, 0, 255, 255] } else { [250, 0, 0, 255] }).collect()));
        let mut scene = Scene::new((50.0, 50.0));
        scene.quad(&Pose::at(50.0, 50.0, 0.0).scale(8.0).yaw(1.0), 10.0, 10.0, Face::image(&picture));
        let mut pixels = sheet();
        scene.draw(&mut pixels, WIDE, 1.0, 1);
        let row = 50 * WIDE;
        let count = |c: usize| (0..WIDE).filter(|x| pixels[(row + x) * 4 + c] > 125).count();
        let (left, right) = (count(2), count(0));
        assert!(left > right && right > 5, "{left} {right}");
    }

    #[test]
    fn bands_drawn_together_give_the_same_picture() {
        let draw = |hands| {
            let mut scene = Scene::new((50.0, 50.0));
            let pose = Pose::at(50.0, 50.0, 20.0).yaw(0.5).pitch(0.3);
            scene.slab(&pose, (50.0, 50.0, 12.0), Face::flat([220, 80, 0]).round(8.0), [120, 40, 0]);
            scene.medal(&Pose::at(30.0, 40.0, -60.0).yaw(-0.6), 16.0, 6.0, &Outline::of(crate::shapes::Shape::Sunny, 0.0), Face::flat([0, 200, 0]), Face::default(), [0, 90, 0]);
            scene.glow([60.0, 60.0, -90.0], 20.0, [255, 255, 255], 0.5);
            let mut pixels = sheet();
            scene.draw(&mut pixels, WIDE, 1.0, hands);
            pixels
        };
        let (one, four) = (draw(1), draw(4));
        let off = one.iter().zip(&four).filter(|(a, b)| a.abs_diff(**b) > 3).count();
        assert!(off < 40, "{off} pixel diversi");
    }

    #[test]
    fn what_is_behind_the_eye_is_not_drawn() {
        let mut scene = Scene::new((50.0, 50.0));
        scene.quad(&Pose::at(50.0, 50.0, -EYE * 1.2), 40.0, 40.0, Face::flat([200, 0, 0]));
        scene.glow([0.0, 0.0, -EYE], 10.0, [1, 1, 1], 1.0);
        assert!(scene.is_empty());
    }
}
