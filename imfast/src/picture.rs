//! Pictures: the one taken from the screen when you press a shortcut, and the little arithmetic done on it. Nothing is saved nor leaves the PC.
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, BitBlt, ClientToScreen, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetForegroundWindow, GetWindowTextW};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// RGB, three bytes per pixel.
#[derive(Clone, Default)]
pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

#[derive(Clone, Default)]
pub struct Gray {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

/// The picture of the key you just pressed, and where the game was on the screen.
pub struct Shot {
    pub picture: Picture,
    pub area: Area,
}

/// The window of the game, if it is in front.
pub fn game_in_front() -> Option<HWND> {
    unsafe {
        let h = GetForegroundWindow();
        let mut t = [0u16; 64];
        let n = GetWindowTextW(h, &mut t) as usize;
        (String::from_utf16_lossy(&t[..n]) == "Path of Exile 2").then_some(h)
    }
}

/// Where the game is, if it is in front.
pub fn game_window() -> Option<Area> {
    let h = game_in_front()?;
    unsafe {
        let (mut r, mut p) = (RECT::default(), POINT::default());
        GetClientRect(h, &mut r).ok()?;
        let _ = ClientToScreen(h, &mut p);
        (r.bottom >= 600 && r.right >= r.bottom).then_some(Area { x: p.x, y: p.y, w: r.right, h: r.bottom })
    }
}

/// ONE PICTURE PER KEY. This is the only place that reads the screen, and it is called once each time you press a shortcut: never from a
/// timer or a loop. It has to stay that way: it is the rule of the game for applications (pathofexile.com/developer/docs#policy).
pub fn take() -> Option<Shot> {
    let area = game_window()?;
    Some(Shot { picture: screen(area)?, area })
}

fn screen(a: Area) -> Option<Picture> {
    let (w, h) = (a.w as usize, a.h as usize);
    unsafe {
        let dc = GetDC(Some(HWND::default()));
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: a.w, biHeight: -a.h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let mem = CreateCompatibleDC(Some(dc));
        let bmp = CreateDIBSection(Some(dc), &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0);
        let mut picture = None;
        if let Ok(b) = bmp {
            let before = SelectObject(mem, b.into());
            if BitBlt(mem, 0, 0, a.w, a.h, Some(dc), a.x, a.y, SRCCOPY).is_ok() && !bits.is_null() {
                let raw = std::slice::from_raw_parts(bits as *const u8, w * h * 4);
                let mut px = vec![0u8; w * h * 3];
                for (o, i) in px.chunks_exact_mut(3).zip(raw.chunks_exact(4)) {
                    (o[0], o[1], o[2]) = (i[2], i[1], i[0]);
                }
                picture = Some(Picture { w, h, px });
            }
            SelectObject(mem, before);
            let _ = DeleteObject(b.into());
        }
        let _ = DeleteDC(mem);
        ReleaseDC(Some(HWND::default()), dc);
        picture
    }
}

impl Picture {
    /// The pixels of that rectangle that are inside the picture.
    pub fn crop(&self, x0: i64, y0: i64, x1: i64, y1: i64) -> impl Iterator<Item = [u8; 3]> + '_ {
        let (x0, x1) = (x0.clamp(0, self.w as i64) as usize, x1.clamp(0, self.w as i64) as usize);
        let (y0, y1) = (y0.clamp(0, self.h as i64) as usize, y1.clamp(0, self.h as i64) as usize);
        (y0..y1).flat_map(move |y| self.px[(y * self.w + x0.min(x1)) * 3..(y * self.w + x1) * 3].chunks_exact(3).map(|p| [p[0], p[1], p[2]]))
    }

    pub fn gray(&self) -> Gray {
        let px = self.px.chunks_exact(3).map(|p| ((p[0] as u32 * 19595 + p[1] as u32 * 38470 + p[2] as u32 * 7471 + 0x8000) >> 16) as u8).collect();
        Gray { w: self.w, h: self.h, px }
    }
}

pub fn bicubic(x: f64) -> f64 {
    let x = x.abs();
    if x < 1.0 {
        (1.5 * x - 2.5) * x * x + 1.0
    } else if x < 2.0 {
        (((x - 5.0) * x + 8.0) * x - 4.0) * -0.5
    } else {
        0.0
    }
}

pub fn lanczos(x: f64) -> f64 {
    let sinc = |x: f64| if x == 0.0 { 1.0 } else { (x * std::f64::consts::PI).sin() / (x * std::f64::consts::PI) };
    if (-3.0..3.0).contains(&x) { sinc(x) * sinc(x / 3.0) } else { 0.0 }
}

const PRECISION: u32 = 22;

/// For each pixel of the result: from which one it starts and how much each one counts.
fn weights(from: usize, to: usize, filter: fn(f64) -> f64, reach: f64) -> Vec<(usize, Vec<i32>)> {
    let scale = from as f64 / to as f64;
    let wide = scale.max(1.0);
    let support = reach * wide;
    (0..to)
        .map(|x| {
            let center = (x as f64 + 0.5) * scale;
            let first = ((center - support + 0.5) as i64).max(0) as usize;
            let last = ((center + support + 0.5) as usize).min(from);
            let k: Vec<f64> = (first..last).map(|i| filter((i as f64 - center + 0.5) * (1.0 / wide))).collect();
            let sum: f64 = k.iter().sum();
            let fixed = |v: f64| {
                let v = if sum != 0.0 { v / sum } else { v } * (1u32 << PRECISION) as f64;
                (if v < 0.0 { v - 0.5 } else { v + 0.5 }) as i32
            };
            (first, k.into_iter().map(fixed).collect())
        })
        .collect()
}

fn clip(v: i32) -> u8 {
    (v >> PRECISION).clamp(0, 255) as u8
}

impl Gray {
    pub fn new(w: usize, h: usize) -> Self {
        Gray { w, h, px: vec![0; w * h] }
    }

    pub fn crop(&self, x0: i64, y0: i64, x1: i64, y1: i64) -> Gray {
        let (x0, x1) = (x0.clamp(0, self.w as i64) as usize, x1.clamp(0, self.w as i64) as usize);
        let (y0, y1) = (y0.clamp(0, self.h as i64) as usize, y1.clamp(0, self.h as i64) as usize);
        let w = x1.saturating_sub(x0);
        Gray { w, h: y1.saturating_sub(y0), px: (y0..y1).flat_map(|y| &self.px[y * self.w + x0..y * self.w + x0 + w]).copied().collect() }
    }

    pub fn resize(&self, w: usize, h: usize, filter: fn(f64) -> f64, reach: f64) -> Gray {
        const HALF: i32 = 1 << (PRECISION - 1);
        let mut wide = Gray::new(w, self.h);
        if w == self.w {
            wide.px.copy_from_slice(&self.px);
        } else {
            let k = weights(self.w, w, filter, reach);
            for (out, row) in wide.px.chunks_exact_mut(w).zip(self.px.chunks_exact(self.w)) {
                for (o, (first, k)) in out.iter_mut().zip(&k) {
                    *o = clip(row[*first..].iter().zip(k).fold(HALF, |a, (p, k)| a + *p as i32 * k));
                }
            }
        }
        if h == self.h {
            return wide;
        }
        let mut r = Gray::new(w, h);
        let mut sum = vec![0i32; w];
        for (out, (first, k)) in r.px.chunks_exact_mut(w).zip(weights(self.h, h, filter, reach)) {
            sum.fill(HALF);
            for (row, k) in wide.px[first * w..].chunks_exact(w).zip(&k) {
                for (s, p) in sum.iter_mut().zip(row) {
                    *s += *p as i32 * k;
                }
            }
            for (o, s) in out.iter_mut().zip(&sum) {
                *o = clip(*s);
            }
        }
        r
    }

    /// The darkest becomes black and the brightest, white.
    pub fn stretch(mut self) -> Gray {
        let (lo, hi) = self.px.iter().fold((255u8, 0u8), |(a, b), p| (a.min(*p), b.max(*p)));
        if hi > lo {
            let scale = 255.0 / (hi - lo) as f64;
            let offset = -(lo as f64) * scale;
            self.px.iter_mut().for_each(|p| *p = (*p as f64 * scale + offset).clamp(0.0, 255.0) as u8);
        }
        self
    }

    pub fn paste(&mut self, g: &Gray, x: usize, y: usize) {
        for (i, row) in g.px.chunks_exact(g.w).enumerate() {
            let at = (y + i) * self.w + x;
            self.px[at..at + g.w].copy_from_slice(row);
        }
    }
}

/// How many threads share the work of one look: it is over in an instant.
pub const THREADS: usize = 4;

/// Fills the rows of a picture among a few threads. `f` gets the number of the first row and the piece to fill.
pub fn in_bands(out: &mut [f32], w: usize, f: impl Fn(usize, &mut [f32]) + Sync) {
    let each = (out.len() / w).div_ceil(THREADS).max(1);
    std::thread::scope(|t| {
        for (i, part) in out.chunks_mut(each * w).enumerate() {
            let f = &f;
            t.spawn(move || f(i * each, part));
        }
    });
}

/// The average of the size×size square around each pixel. Past the edge, the picture is mirrored.
pub fn blur(src: &[f32], w: usize, h: usize, size: usize) -> Vec<f32> {
    let (before, n) = (size / 2, size as f64);
    let after = size - before - 1;
    let mirror = |i: i64, n: i64| {
        let m = i.rem_euclid(2 * n);
        (if m < n { m } else { 2 * n - 1 - m }) as usize
    };
    let row_at = |y: i64| &src[mirror(y, h as i64) * w..][..w];
    let mut mid = vec![0f32; w * h];
    in_bands(&mut mid, w, |first, part| {
        let mut acc = vec![0f64; w];
        for y in first as i64 - before as i64..=(first + after) as i64 {
            acc.iter_mut().zip(row_at(y)).for_each(|(a, v)| *a += *v as f64);
        }
        acc.iter_mut().for_each(|a| *a /= n);
        for (i, out) in part.chunks_exact_mut(w).enumerate() {
            if i > 0 {
                let y = (first + i) as i64;
                for ((a, i), o) in acc.iter_mut().zip(row_at(y + after as i64)).zip(row_at(y - 1 - before as i64)) {
                    *a += (*i as f64 - *o as f64) / n;
                }
            }
            out.iter_mut().zip(&acc).for_each(|(m, a)| *m = *a as f32);
        }
    });
    let mut r = vec![0f32; w * h];
    in_bands(&mut r, w, |first, part| {
        let mut line = vec![0f64; w + size];
        for (row, out) in mid[first * w..].chunks_exact(w).zip(part.chunks_exact_mut(w)) {
            for (i, l) in line.iter_mut().enumerate() {
                let x = i as i64 - before as i64;
                *l = row[if (0..w as i64).contains(&x) { x as usize } else { mirror(x, w as i64) }] as f64;
            }
            let mut a = line[..size].iter().sum::<f64>() / n;
            out[0] = a as f32;
            for ((o, i), l) in out[1..].iter_mut().zip(&line[size..]).zip(&line) {
                a += (i - l) / n;
                *o = a as f32;
            }
        }
    });
    r
}

/// One pixel of every `q` in each direction: the average of the square of q+1 around it.
pub fn shrink(src: &[f32], w: usize, h: usize, q: usize) -> (usize, usize, Vec<f32>) {
    let (sw, sh, n, before) = (w.div_ceil(q), h.div_ceil(q), q + 1, (q + 1) / 2);
    let mirror = |i: i64, n: i64| if i < 0 { (-1 - i) as usize } else if i >= n { (2 * n - 1 - i) as usize } else { i as usize };
    let mut r = vec![0f32; sw * sh];
    let mut sum = vec![0f32; w];
    for (y, out) in r.chunks_exact_mut(sw).enumerate() {
        sum.fill(0.0);
        for i in 0..n {
            let row = mirror((y * q + i) as i64 - before as i64, h as i64);
            sum.iter_mut().zip(&src[row * w..][..w]).for_each(|(s, v)| *s += v);
        }
        for (x, o) in out.iter_mut().enumerate() {
            let first = (x * q) as i64 - before as i64;
            let all: f32 = if first >= 0 && first as usize + n <= w { sum[first as usize..][..n].iter().sum() } else { (0..n as i64).map(|i| sum[mirror(first + i, w as i64)]).sum() };
            *o = all / (n * n) as f32;
        }
    }
    (sw, sh, r)
}

/// The same as `percentile`, for a whole picture of numbers from 0 to 16: it only sorts the few that are near.
pub fn percentile_of_many(v: &[f32], share: f64) -> f32 {
    const BINS: usize = 4096;
    let bin = |x: f32| ((x * (BINS / 16) as f32) as usize).min(BINS - 1);
    let bands = || v.chunks(v.len().div_ceil(THREADS).max(1));
    let mut count = vec![0usize; BINS];
    std::thread::scope(|t| {
        let work: Vec<_> = bands()
            .map(|part| {
                t.spawn(move || {
                    let mut c = vec![0u32; BINS];
                    part.iter().for_each(|x| c[bin(*x)] += 1);
                    c
                })
            })
            .collect();
        for c in work.into_iter().filter_map(|w| w.join().ok()) {
            count.iter_mut().zip(c).for_each(|(a, b)| *a += b as usize);
        }
    });
    let at = share * (v.len() - 1) as f64;
    let (i, part) = (at as usize, at.fract() as f32);
    let (mut below, mut first) = (0, 0);
    while below + count[first] <= i {
        below += count[first];
        first += 1;
    }
    let (mut last, mut inside) = (first, count[first]);
    while below + inside <= i + 1 && last + 1 < BINS {
        last += 1;
        inside += count[last];
    }
    let mut near: Vec<f32> = std::thread::scope(|t| {
        let work: Vec<_> = bands().map(|part| t.spawn(move || part.iter().copied().filter(|x| (first..=last).contains(&bin(*x))).collect::<Vec<f32>>())).collect();
        work.into_iter().filter_map(|w| w.join().ok()).flatten().collect()
    });
    near.sort_unstable_by(f32::total_cmp);
    let (a, z) = (near[i - below], near.get(i + 1 - below).copied().unwrap_or(near[i - below]));
    if part >= 0.5 { z - (z - a) * (1.0 - part) } else { a + (z - a) * part }
}

/// The value that leaves that share of the others below.
pub fn percentile(v: &mut [f32], share: f64) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let at = share * (v.len() - 1) as f64;
    let (i, part) = (at as usize, at.fract() as f32);
    let (_, a, rest) = v.select_nth_unstable_by(i, f32::total_cmp);
    let a = *a;
    let b = rest.iter().copied().min_by(f32::total_cmp).unwrap_or(a);
    if part >= 0.5 { b - (b - a) * (1.0 - part) } else { a + (b - a) * part }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Gdi::{CreateSolidBrush, FillRect, MONITOR_DEFAULTTONULL, MonitorFromPoint};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;

    /// The screen is read from the right place and with its colours in order: a tiny window with four colours tells, also in a second monitor.
    #[test]
    fn reads_the_screen() {
        const N: i32 = 24;
        unsafe {
            let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwareness(windows::Win32::UI::HiDpi::PROCESS_PER_MONITOR_DPI_AWARE);
            for (x, y) in [(2, 2), (GetSystemMetrics(SM_CXSCREEN) + 4, GetSystemMetrics(SM_YVIRTUALSCREEN) + 4)] {
                if MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL).is_invalid() {
                    continue;
                }
                let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("STATIC"), w!(""), WS_POPUP, x, y, 2 * N, 2 * N, None, None, None, None).unwrap();
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                let dc = GetDC(Some(h));
                let colours = [[200u8, 30, 10], [20, 180, 40], [15, 25, 220], [240, 200, 90]];
                for (i, c) in colours.iter().enumerate() {
                    let (l, t) = (i as i32 % 2 * N, i as i32 / 2 * N);
                    let b = CreateSolidBrush(COLORREF(c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16));
                    FillRect(dc, &RECT { left: l, top: t, right: l + N, bottom: t + N }, b);
                    let _ = DeleteObject(b.into());
                }
                ReleaseDC(Some(h), dc);
                std::thread::sleep(std::time::Duration::from_millis(90));
                let p = screen(Area { x, y, w: 2 * N, h: 2 * N }).unwrap();
                let _ = DestroyWindow(h);
                for (i, c) in colours.iter().enumerate() {
                    let (cx, cy) = (i % 2 * N as usize + 12, i / 2 * N as usize + 12);
                    let q = &p.px[(cy * p.w + cx) * 3..][..3];
                    assert!(q.iter().zip(c).all(|(a, b)| a.abs_diff(*b) <= 6), "at {x},{y}: {q:?} instead of {c:?}");
                }
                println!("read at {x},{y}");
            }
        }
    }
}
