//! The passive tree on the screen: where it is and with which zoom it is being seen.
use crate::data::{Get, Json, as_int, truthy};
use crate::picture::{Gray, Picture, THREADS, blur, in_bands, percentile, percentile_of_many, shrink};
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

/// Which window of the game is open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Open {
    Tree,
    Cutting,
}

/// Measures are for a screen 1080 high: everything grows with the height.
pub fn which(p: &Picture) -> Option<Open> {
    let (w, k) = (p.w as f64, p.h as f64 / 1080.0);
    // the red button to close it, right in its place
    let cross = |dx: f64, y: f64| {
        let n = (19.0 * k) as i64;
        let (x, y) = ((w / 2.0 + dx * k - n as f64 / 2.0) as i64, (y * k - n as f64 / 2.0) as i64);
        let red = p.crop(x, y, x + n, y + n).filter(|c| c[0] > 90 && c[0] as f64 > 1.8 * c[1] as f64 && c[0] as f64 > 1.8 * c[2] as f64).count();
        let share = red as f64 / (n * n) as f64;
        0.15 < share && share < 0.5
    };
    if cross(256.0, 30.0) {
        return Some(Open::Tree);
    }
    if cross(336.0, 81.0) {
        return Some(Open::Cutting);
    }
    // its golden edge: something can be covering the cross
    let (x, y, n, m) = ((w / 2.0 - 358.0 * k) as i64, (300.0 * k) as i64, 4.max((10.0 * k) as i64), (560.0 * k) as i64);
    let golden = |c: [u8; 3]| c[0] > 110 && c[0] as f64 > 1.25 * c[2] as f64 && c[1] > 70;
    let rows = (y..y + m).filter(|&y| p.crop(x, y, x + n, y + 1).any(golden)).count();
    (rows as f64 / m as f64 > 0.98).then_some(Open::Cutting)
}

/// Zooms of the game, on a screen 1080 high.
const ZOOMS: [f64; 9] = [0.108, 0.135, 0.1755, 0.2021, 0.2431, 0.3105, 0.3775, 0.444, 0.537];
/// Height of each counter of the panel on the right ("Skill points", "Ascendancy points"...).
pub const ROW: f64 = 126.0;

/// The part of that row where the tree is seen: without the bars, the globes nor the panel of points.
fn visible_row(y: i64, w: i64, h: i64) -> std::ops::Range<i64> {
    let at = |v: f64| (v * h as f64 / 1080.0) as i64;
    if y < at(56.0) || y >= at(1048.0) {
        return 0..0;
    }
    let from = if y >= at(965.0) { at(615.0) } else if y >= at(800.0) { at(557.0) } else { 0 };
    let to = if y >= at(800.0) { w - at(580.0) } else if y < at(270.0) { w - at(290.0) } else { w };
    from..to
}

pub fn visible(x: i64, y: i64, w: i64, h: i64) -> bool {
    visible_row(y, w, h).contains(&x)
}

/// To go from the map to the screen: x * scale + dx.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Where {
    pub scale: f64,
    pub dx: f64,
    pub dy: f64,
}

#[derive(Default)]
pub struct Tree {
    pub place: HashMap<i64, (f64, f64)>,
    p: Vec<(f64, f64)>,
    /// The portrait in the middle: the passives around it and, at the end, its frame.
    center: Vec<(f64, f64)>,
    ascendancy: Vec<(f64, f64)>,
    last: Option<f64>,
    pub sure: f64,
}

/// A picture ready to be searched: (width, height, values)
type Small = (usize, usize, Vec<f32>);
/// A place found: (score, scale, x, y)
type Found = (f64, f64, f64, f64);
/// How many points stand for the frame of the portrait: two circles, the same for everyone.
const FRAME: usize = 240;

impl Tree {
    /// `t`: what the engine tells about the tree: {"nodos": [[number, x, y, type, name, ?, is of the ascendancy], ...], "inicio": [x, y]}
    pub fn new(t: &Json) -> Self {
        let mut r = Tree::default();
        let nodes = t.list("nodos");
        let xy = |n: &Json| (n[1].as_f64().unwrap_or(0.0), n[2].as_f64().unwrap_or(0.0));
        for n in nodes.iter().filter(|n| !truthy(&n[6])) {
            r.place.insert(as_int(&n[0]), xy(n));
            if n[3] != "ClassStart" {
                r.p.push(xy(n));
            }
        }
        // the game draws the ascendancy on the edge of the portrait, with the same size but in another place than Path of Building
        let base = nodes.iter().find(|n| truthy(&n[6]) && n[3] == "AscendClassStart");
        let c: Vec<f64> = t.list("inicio").iter().filter_map(Json::as_f64).collect();
        if let (Some(b), &[x, y]) = (base, c.as_slice()) {
            if x != 0.0 || y != 0.0 {
                let (near, b) = (1.0 - 138.0 / x.hypot(y), xy(b));
                let d = (x * near - b.0, y * near - b.1);
                for n in nodes.iter().filter(|n| truthy(&n[6])) {
                    let (x, y) = xy(n);
                    r.place.insert(as_int(&n[0]), (x + d.0, y + d.1));
                    r.ascendancy.push((x + d.0, y + d.1));
                }
            }
        }
        r.center = r.p.iter().filter(|p| p.0.hypot(p.1) < 4500.0).copied().collect();
        for radius in [1518.0, 1572.0] {
            let turn = std::f64::consts::TAU / (FRAME / 2) as f64;
            r.center.extend((0..FRAME / 2).map(|i| (i as f64 * turn).sin_cos()).map(|(y, x)| (x * radius, y * radius + 9.0)));
        }
        r
    }

    /// The best place for those points with that zoom.
    fn search(points: &[(f64, f64)], small: &[Small; 2], s: f64, k: f64) -> Found {
        let q = if s < 0.17 * k { 4.0 } else { 8.0 }; // it is searched in a smaller picture and then refined
        let (w, h, v) = &small[if q == 4.0 { 0 } else { 1 }];
        let p: Vec<(f64, f64)> = points.iter().map(|p| (p.0 * s / q, p.1 * s / q)).collect();
        let o = p.iter().fold((f64::MAX, f64::MAX), |o, p| (o.0.min(p.0), o.1.min(p.1)));
        let at: Vec<(usize, usize)> = p.iter().map(|p| ((p.0 - o.0).round_ties_even() as usize, (p.1 - o.1).round_ties_even() as usize)).collect();
        let far = at.iter().fold((0, 0), |f, p| (f.0.max(p.0), f.1.max(p.1)));
        let (tw, th) = (fast_size(far.0 + w + 8), fast_size(far.1 + h + 8));
        let mut dots = vec![0f32; tw * th];
        for (x, y) in at {
            dots[y * tw + x] += 1.0;
        }
        let c = correlate(&dots, (*w, *h, v), tw, th);
        let (mut best, mut sum, mut squares) = ((f32::MIN, 0usize), 0f64, 0f64);
        for (i, v) in c.iter().enumerate() {
            if *v > best.0 {
                best = (*v, i);
            }
            sum += *v as f64;
            squares += *v as f64 * *v as f64;
        }
        let n = c.len() as f64;
        let spread = (squares / n - (sum / n) * (sum / n)).max(0.0).sqrt();
        let wrap = |v: usize, n: usize, m: usize| if v < n - m { v as f64 } else { v as f64 - n as f64 };
        let (x, y) = (wrap(best.1 % tw, tw, *w), wrap(best.1 / tw, th, *h));
        (best.0 as f64 / spread, s, -(x + o.0) * q, -(y + o.1) * q)
    }

    /// From close up there are almost no passives at the portrait: it is searched only there, with its frame. None if it is not clear.
    fn portrait(&self, (w, h, v): &Small, shown: impl Fn(usize, usize) -> bool, k: f64, search: impl Fn(&[(f64, f64)], &[f64]) -> Vec<Found>) -> Option<Found> {
        let top = |points: &[(f64, f64)], scales: &[f64]| search(points, scales).into_iter().fold(Found::default(), |t, x| if x.0 > t.0 { x } else { t });
        let between: Vec<f64> = (0..22).map(|i| 0.31 * (0.54f64 / 0.31).powf(i as f64 / 21.0) * k).collect();
        let r = top(&self.center, &ZOOMS.map(|z| z * k)[5..]);
        // it fits better with a zoom that the game does not have: it is not there
        if r.0 < 11.5 || r.0 < 0.95 * top(&self.center, &between).0 {
            return None;
        }
        let fine = [0.99, 1.0, 1.01].map(|f| r.1 * f);
        let (r, all) = (top(&self.center, &fine), [&self.ascendancy[..], &self.center[..]].concat());
        // your ascendancy is drawn inside: if it is there, it tells the place better
        let r = Some(top(&all, &fine)).filter(|o| o.0 > 1.05 * r.0).unwrap_or(r);
        // the frame has to be really seen
        let frame: Vec<f64> = self.center[self.center.len() - FRAME..]
            .iter()
            .map(|p| (((p.0 * r.1 + r.2) / 8.0).round_ties_even(), ((p.1 * r.1 + r.3) / 8.0).round_ties_even()))
            .filter(|p| p.0 >= 0.0 && p.1 >= 0.0 && p.0 < *w as f64 && p.1 < *h as f64)
            .map(|p| (p.0 as usize, p.1 as usize))
            .filter(|p| shown(p.0 * 8, p.1 * 8))
            .map(|p| v[p.1 * w + p.0] as f64)
            .collect();
        Some(r).filter(|_| !frame.is_empty() && frame.iter().sum::<f64>() / frame.len() as f64 >= 1.0)
    }

    /// Where the tree is, or None if it is not clear.
    pub fn locate(&mut self, gray: &Gray) -> Option<Where> {
        let (w, h) = (gray.w, gray.h);
        let k = h as f64 / 1080.0;
        let mut seen = vec![false; w * h];
        for (y, row) in seen.chunks_exact_mut(w).enumerate() {
            let r = visible_row(y as i64, w as i64, h as i64);
            row[r.start as usize..(r.end as usize).max(r.start as usize)].fill(true);
        }
        // only what stands out from its surroundings: passives and lines, not the stains of colour
        let root: [f32; 256] = std::array::from_fn(|i| (i as f32).sqrt());
        let g: Vec<f32> = gray.px.iter().map(|v| root[*v as usize]).collect();
        let around = blur(&g, w, h, (15.0 * k) as usize | 1);
        let d: Vec<f32> = g.iter().zip(&around).map(|(g, a)| (g - a) * (g - a)).collect();
        let mut v = blur(&d, w, h, 3);
        in_bands(&mut v, w, |_, part| part.iter_mut().for_each(|v| *v = v.max(0.0).sqrt()));
        let small = [4, 8].map(|q| {
            let (sw, sh, mut b) = shrink(&v, w, h, q);
            let shown = |i: usize| seen[(i / sw * q) * w + i % sw * q];
            let mut inside: Vec<f32> = b.iter().enumerate().filter(|x| shown(x.0)).map(|x| *x.1).collect();
            let top = percentile(&mut inside, 0.97);
            let n = inside.len().max(1) as f64;
            let mean = inside.iter().map(|v| v.min(top) as f64).sum::<f64>() / n;
            let spread = (inside.iter().map(|v| (v.min(top) as f64 - mean).powi(2)).sum::<f64>() / n).sqrt().max(1e-3);
            b.iter_mut().enumerate().for_each(|(i, b)| *b = if shown(i) { ((b.min(top) as f64 - mean) / spread) as f32 } else { 0.0 });
            (sw, sh, b)
        });
        let search_for = |points: &[(f64, f64)], scales: &[f64]| -> Vec<Found> {
            let next = std::sync::atomic::AtomicUsize::new(0);
            let found = Mutex::new(vec![Found::default(); scales.len()]);
            std::thread::scope(|t| {
                for _ in 0..scales.len().min(THREADS) {
                    t.spawn(|| {
                        while let Some((i, s)) = Some(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)).and_then(|i| Some((i, *scales.get(i)?))) {
                            let r = Self::search(points, &small, s, k);
                            found.lock().unwrap()[i] = r;
                        }
                    });
                }
            });
            found.into_inner().unwrap()
        };
        let search = |scales: &[f64]| search_for(&self.p, scales);
        let mut best = Found::default();
        let keep = |best: &mut Found, l: Vec<Found>| l.into_iter().for_each(|x| if x.0 > best.0 { *best = x });
        // the game has fixed levels of zoom (each turn of the wheel jumps to the next one): the little zoom bar tells which one it is
        let level = zoom_bar(gray).and_then(|(_, z)| ZOOMS.into_iter().min_by(|a, b| (a * k / z).ln().abs().total_cmp(&(b * k / z).ln().abs()))).map(|z| z * k);
        let near = |l: &f64| level.is_none_or(|z| (l / z - 1.0).abs() < 0.03);
        for l in [self.last.filter(near).or(level), self.last.filter(|l| !near(l))].into_iter().flatten() {
            if best.0 < 30.0 {
                keep(&mut best, search(&[l * 0.99, l, l * 1.01]));
            }
        }
        if best.0 < 30.0 {
            // it could not be read, or it is not clear: one try for each level
            keep(&mut best, search(&ZOOMS.map(|z| z * k)));
            let s = best.1;
            keep(&mut best, search(&[s * 0.99, s * 1.01]));
        }
        if best.0 < 15.0 {
            if let Some(r) = self.portrait(&small[1], |x, y| seen[y * w + x], k, search_for) {
                self.sure = r.0;
                return Some(Where { scale: r.1, dx: r.2, dy: r.3 });
            }
            // last resort: every zoom, first in big steps and then finely around the best ones
            let steps: Vec<f64> = (0..28).map(|i| (0.09f64.ln() + (0.62f64 / 0.09).ln() * i as f64 / 27.0).exp() * k).collect();
            let mut rough = search(&steps);
            rough.sort_by(|a, b| b.0.total_cmp(&a.0));
            rough.truncate(2);
            let fine: Vec<f64> = rough.iter().flat_map(|r| [0.97, 0.985, 1.015, 1.03].map(|f| r.1 * f)).chain(rough.iter().map(|r| r.1)).collect();
            keep(&mut best, search(&fine));
        }
        self.sure = best.0;
        if best.0 < 15.0 {
            return None;
        }
        self.last = Some(best.1);
        // refines: moves scale and place until the passives fit better
        let (_, mut s, tx, ty) = best;
        let top = percentile_of_many(&v, 0.97);
        v.iter_mut().for_each(|v| *v = v.min(top));
        let soft = blur(&v, w, h, 3.max((90.0 * s) as usize) | 1);
        let (mx, my) = (w as f64 / 2.0, h as f64 / 2.0);
        let mut c = ((mx - tx) / s, (my - ty) / s);
        let score = |s: f64, c: (f64, f64)| -> f64 {
            let mut t = 0.0;
            for p in &self.p {
                let (x, y) = (((p.0 - c.0) * s + mx).round_ties_even(), ((p.1 - c.1) * s + my).round_ties_even());
                if x >= 0.0 && y >= 0.0 && x < w as f64 && y < h as f64 {
                    let i = y as usize * w + x as usize;
                    if seen[i] {
                        t += soft[i] as f64;
                    }
                }
            }
            t
        };
        let mut now = score(s, c);
        for step in [4.0, 2.0, 1.0] {
            let mut go = true;
            while go {
                go = false;
                for (ds, dx, dy) in [(0.0, 1.0, 0.0), (0.0, -1.0, 0.0), (0.0, 0.0, 1.0), (0.0, 0.0, -1.0), (1.0, 0.0, 0.0), (-1.0, 0.0, 0.0)] {
                    let (s2, c2) = (s * (1.0 + ds * step * 0.001), (c.0 + dx * step / s, c.1 + dy * step / s));
                    let n = score(s2, c2);
                    if n > now {
                        (now, s, c, go) = (n, s2, c2, true);
                    }
                }
            }
        }
        Some(Where { scale: s, dx: mx - c.0 * s, dy: my - c.1 * s })
    }
}

/// How many counters the panel on the right has: the little zoom bar goes down one row for each of them.
/// A character without ascendancy has one; with ascendancy, two.
pub fn rows(gray: &Gray) -> Option<usize> {
    zoom_bar(gray).map(|z| z.0)
}

/// (rows of counters, zoom), as the little zoom bar tells.
pub fn zoom_bar(gray: &Gray) -> Option<(usize, f64)> {
    let k = gray.h as f64 / 1080.0;
    let at = |v: f64| (v * k) as i64;
    let n = 3.max(at(17.0) as usize);
    let mut best: Option<(f64, usize, usize)> = None;
    for rows in 1..=4 {
        for dy in (-6..=6).step_by(2) {
            let y = 121.0 + (rows - 1) as f64 * ROW + dy as f64;
            let a = gray.crop(gray.w as i64 - at(230.0), at(y - 7.0), gray.w as i64 - at(25.0), at(y + 7.0));
            if a.w == 0 || a.h == 0 {
                continue;
            }
            let mean: Vec<f64> = (0..a.w).map(|x| (0..a.h).map(|y| a.px[y * a.w + x] as f64).sum::<f64>() / a.h as f64).collect();
            let a: Vec<f64> = (0..mean.len())
                .map(|i| {
                    let first = i as i64 - (n / 2) as i64;
                    mean[first.max(0) as usize..((first + n as i64) as usize).min(mean.len())].iter().sum::<f64>() / n as f64
                })
                .collect();
            let (top, i) = a.iter().enumerate().fold((f64::MIN, 0), |t, (i, v)| if *v > t.0 { (*v, i) } else { t });
            let mut order = a.clone();
            order.sort_by(f64::total_cmp);
            let mid = (order[(order.len() - 1) / 2] + order[order.len() / 2]) / 2.0;
            // the bar: a dark even rail with a bright knob
            if top < 25.0 || top < 2.0 * mid || mid > 30.0 {
                continue;
            }
            let score = top / mid.max(1.0);
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, rows, i));
            }
        }
    }
    best.map(|(_, rows, i)| (rows, (0.107 + (i as f64 / k - 17.0) * 0.00266) * k))
}

// ---------------------------------------------------------------- finding one picture inside another

/// The smallest size from n on that is quick to transform.
fn fast_size(n: usize) -> usize {
    (n..).find(|n| [2, 3, 5].iter().fold(*n, |mut n, f| { while n % f == 0 { n /= f } n }) == 1).unwrap()
}

static PLANNER: LazyLock<Mutex<FftPlanner<f32>>> = LazyLock::new(|| Mutex::new(FftPlanner::new()));

struct Plan {
    rows: Arc<dyn Fft<f32>>,
    columns: Arc<dyn Fft<f32>>,
    back_rows: Arc<dyn Fft<f32>>,
    back_columns: Arc<dyn Fft<f32>>,
}

/// How well `v` fits at each place of `dots`. Sizes: w × h, going around the edges.
fn correlate(dots: &[f32], v: (usize, usize, &[f32]), w: usize, h: usize) -> Vec<f32> {
    let plan = {
        let mut p = PLANNER.lock().unwrap();
        Plan { rows: p.plan_fft_forward(w), columns: p.plan_fft_forward(h), back_rows: p.plan_fft_inverse(w), back_columns: p.plan_fft_inverse(h) }
    };
    let half = w / 2 + 1;
    let mut a = spectrum(&plan, w, h, half, |y| Some(&dots[y * w..][..w]));
    let b = spectrum(&plan, w, h, half, |y| (y < v.1).then(|| &v.2[y * v.0..][..v.0]));
    a.iter_mut().zip(&b).for_each(|(a, b)| *a *= b.conj());
    plan.back_columns.process(&mut a);
    let mut r = vec![0f32; w * h];
    let mut line = vec![Complex::default(); w];
    let mut scratch = vec![Complex::default(); plan.back_rows.get_inplace_scratch_len()];
    let i = Complex::new(0.0, 1.0);
    for y in (0..h).step_by(2) {
        // two rows of real numbers travel in one of complex ones
        for x in 0..half {
            let (p, q) = (a[x * h + y], if y + 1 < h { a[x * h + y + 1] } else { Complex::default() });
            line[x] = p + i * q;
            if x > 0 && x < w - x {
                line[w - x] = p.conj() + i * q.conj();
            }
        }
        plan.back_rows.process_with_scratch(&mut line, &mut scratch);
        for (x, c) in line.iter().enumerate() {
            r[y * w + x] = c.re;
            if y + 1 < h {
                r[(y + 1) * w + x] = c.im;
            }
        }
    }
    r
}

/// Column after column: the other half is its mirror.
fn spectrum<'a>(plan: &Plan, w: usize, h: usize, half: usize, row: impl Fn(usize) -> Option<&'a [f32]>) -> Vec<Complex<f32>> {
    let mut r = vec![Complex::default(); half * h];
    let mut line = vec![Complex::default(); w];
    let mut scratch = vec![Complex::default(); plan.rows.get_inplace_scratch_len()];
    for y in (0..h).step_by(2) {
        let (a, b) = (row(y), if y + 1 < h { row(y + 1) } else { None });
        if a.is_none() && b.is_none() {
            continue;
        }
        line.fill(Complex::default());
        a.into_iter().flatten().zip(&mut line).for_each(|(v, l)| l.re = *v);
        b.into_iter().flatten().zip(&mut line).for_each(|(v, l)| l.im = *v);
        plan.rows.process_with_scratch(&mut line, &mut scratch);
        for x in 0..half {
            let (z, m) = (line[x], line[(w - x) % w].conj());
            r[x * h + y] = (z + m) * 0.5;
            if y + 1 < h {
                r[x * h + y + 1] = (z - m) * Complex::new(0.0, -0.5);
            }
        }
    }
    plan.columns.process(&mut r);
    r
}
