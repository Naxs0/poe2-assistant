//! What is seen over the game: the card and the marks. Small windows without focus, that let the clicks through. All of it lives in one thread.
use crate::advice::{BAD, Card, GOOD};
use crate::app::App;
use crate::data;
use crate::marks::{Mark, Shape};
use crate::picture::{Area, game_window};
use crate::win::clipboard;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Instant, SystemTime};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush,
    DEFAULT_CHARSET, DIB_RGB_COLORS, DRAW_TEXT_FORMAT, DT_CALCRECT, DT_EDITCONTROL, DT_NOPREFIX, DT_SINGLELINE, DT_WORDBREAK, DeleteDC, DeleteObject, DrawTextW, FillRect, GdiFlush, HBITMAP, HDC,
    HFONT, HGDIOBJ, OUT_DEFAULT_PRECIS, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

const BACK: u32 = 0x0d2027;
const INK: u32 = 0xeaf4f3;
const SOFT: u32 = 0xa5c2c6;
const GOLD: u32 = 0xffcf4a;
const PALE_GOLD: u32 = 0xc9a24a;
const RIM: u32 = 0x2a1c00;
const LABEL: u32 = 0x0d1418;

/// There is something new to show.
pub const WAKE: u32 = WM_APP + 1;
pub const QUIT: u32 = WM_APP + 2;

mod timer {
    pub const FADE: usize = 1;
    pub const HIDE: usize = 2;
    pub const PULSE: usize = 3;
    pub const NEXT: usize = 4;
    pub const GUIDE: usize = 5;
    pub const CLIPBOARD: usize = 6;
}

/// 0xRRGGBB -> the order Windows uses.
fn ink(c: u32) -> COLORREF {
    COLORREF(c >> 16 | c & 0xFF00 | (c & 0xFF) << 16)
}

// ---------------------------------------------------------------- drawing

/// A picture that Windows can write on.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    px: *mut u32,
    w: i32,
    h: i32,
}

struct Font(HFONT);

impl Font {
    fn new(size: i32, bold: bool) -> Self {
        let weight = if bold { 700 } else { 400 };
        Font(unsafe { CreateFontW(-size, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI")) })
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}

impl Canvas {
    fn new(w: i32, h: i32) -> Self {
        let (w, h) = (w.max(1), h.max(1));
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut px = std::ptr::null_mut();
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bitmap = CreateDIBSection(Some(dc), &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut px, None, 0).unwrap_or_default();
            let before = SelectObject(dc, bitmap.into());
            SetBkMode(dc, TRANSPARENT);
            Canvas { dc, bitmap, before, px: px as *mut u32, w, h }
        }
    }

    fn rect(&self, r: RECT, color: u32) {
        unsafe {
            let b = CreateSolidBrush(ink(color));
            FillRect(self.dc, &r, b);
            let _ = DeleteObject(b.into());
        }
    }

    /// Writes the text in that rectangle and returns the one it takes.
    fn text(&self, text: &str, font: &Font, color: u32, mut r: RECT, how: DRAW_TEXT_FORMAT) -> RECT {
        if text.is_empty() {
            return RECT { right: r.left, bottom: r.top, ..r };
        }
        let mut t: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let before = SelectObject(self.dc, font.0.into());
            SetTextColor(self.dc, ink(color));
            DrawTextW(self.dc, &mut t, &mut r, how | DT_NOPREFIX);
            SelectObject(self.dc, before);
        }
        r
    }

    fn pixels(&mut self) -> &mut [u32] {
        unsafe {
            let _ = GdiFlush();
            if self.px.is_null() { &mut [] } else { std::slice::from_raw_parts_mut(self.px, (self.w * self.h) as usize) }
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// The card, with its size: (width, height)
fn draw_card(c: &Card, screen_height: i32) -> Canvas {
    let k = (screen_height as f64 / 1080.0).max(0.8);
    let at = |v: f64| (v * k) as i32;
    let (wide, strip, side, top) = (at(340.0), at(4.0), at(13.0), at(9.0));
    let (title, body, foot) = (Font::new(at(20.0), true), Font::new(at(14.0), false), Font::new(at(12.0), false));
    let mut rows = vec![(&c.title, &title, c.color, 0)];
    rows.extend(c.lines.iter().take(12).map(|(t, good)| (t, &body, good.map(|g| if g { GOOD } else { BAD }).unwrap_or(INK), 1)));
    if !c.foot.is_empty() {
        rows.push((&c.foot, &foot, SOFT, 4));
    }
    let how = DT_WORDBREAK | DT_EDITCONTROL;
    let (left, right) = (strip + side + 1, strip + side + 1 + wide - at(40.0));
    let ruler = Canvas::new(1, 1);
    let high = |r: &(&String, &Font, u32, i32)| ruler.text(r.0, r.1, 0, RECT { left, top: 0, right, bottom: 0 }, how | DT_CALCRECT).bottom + r.3;
    let highs: Vec<i32> = rows.iter().map(high).collect();
    let mut r = Canvas::new(wide, highs.iter().sum::<i32>() + 2 * top);
    r.rect(RECT { left: 0, top: 0, right: wide, bottom: r.h }, BACK);
    r.rect(RECT { left: 0, top: 0, right: strip, bottom: r.h }, c.color);
    let mut y = top;
    for (row, high) in rows.iter().zip(highs) {
        r.text(row.0, row.1, row.2, RECT { left, top: y + row.3, right, bottom: y + high }, how);
        y += high;
    }
    r.pixels().iter_mut().for_each(|p| *p |= 0xFF00_0000);
    r
}

/// A mark, and where its window goes counting from the game.
fn draw_mark(m: &Mark, k: f64) -> (Canvas, i32, i32) {
    let at = |v: f64| (v * k) as i32;
    let line = at(if m.strong { 4.0 } else { 2.0 }).max(2) as f64;
    let (gold, margin, below) = (if m.strong { GOLD } else { PALE_GOLD }, at(8.0), if m.text.is_empty() { 0 } else { at(26.0) });
    let arrow = matches!(m.shape, Shape::Arrow(..));
    let (x, y, w, h) = if arrow { (m.x - at(32.0), m.y - at(32.0), at(64.0), at(64.0)) } else { (m.x, m.y, m.w, m.h) };
    let font = Font::new(at(15.0), true);
    let size = Canvas::new(1, 1).text(&m.text, &font, 0, RECT::default(), DT_SINGLELINE | DT_CALCRECT);
    let wide = if m.text.is_empty() { w } else { w.max(size.right + 12) };
    let (x0, y0) = (margin + (wide - w) / 2, margin);
    let mut c = Canvas::new(wide + 2 * margin, h + 2 * margin + below);
    let mut label = RECT::default();
    if !m.text.is_empty() {
        let (cx, cy) = (margin + wide / 2, margin + h + (margin + below) / 2);
        let t = RECT { left: cx - size.right / 2, top: cy - size.bottom / 2, right: cx - size.right / 2 + size.right, bottom: cy - size.bottom / 2 + size.bottom };
        label = RECT { left: t.left - 5, top: t.top - 1, right: t.right + 5, bottom: t.bottom + 1 };
        c.rect(label, LABEL);
        c.text(&m.text, &font, gold, t, DT_SINGLELINE);
    }
    // how far each pixel is from the line: that way the edges come out smooth
    let (cx, cy, hx, hy) = (x0 as f64 + w as f64 / 2.0, y0 as f64 + h as f64 / 2.0, w as f64 / 2.0, h as f64 / 2.0);
    let tip: Vec<(f64, f64)> = match m.shape {
        Shape::Arrow(dx, dy) => [(1.0, 0.0), (-0.1, 0.75), (-0.1, 0.3), (-0.95, 0.3), (-0.95, -0.3), (-0.1, -0.3), (-0.1, -0.75)]
            .map(|(a, b)| (cx + (dx * a - dy * b) * hx, cy + (dy * a + dx * b) * hx))
            .to_vec(),
        _ => vec![],
    };
    let distance = |px: f64, py: f64| match m.shape {
        Shape::Circle => (px - cx).hypot(py - cy) - hx,
        Shape::Frame => {
            let (qx, qy) = ((px - cx).abs() - hx, (py - cy).abs() - hy);
            qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0)
        }
        Shape::Arrow(..) => from_polygon(&tip, px, py),
    };
    let full = |v: f64| (v + 0.5).clamp(0.0, 1.0);
    let wide = c.w;
    for (i, p) in c.pixels().iter_mut().enumerate() {
        let (px, py) = (i as i32 % wide, i as i32 / wide);
        if px >= label.left && px < label.right && py >= label.top && py < label.bottom {
            *p |= 0xFF00_0000;
            continue;
        }
        let d = distance(px as f64 + 0.5, py as f64 + 0.5);
        let (rim, inside) = if arrow { (full(1.0 - d), full(-1.0 - d)) } else { (full((line + 3.0) / 2.0 - d.abs()), full(line / 2.0 - d.abs())) };
        let part = |shift: u32| {
            let v = |c: u32| (c >> shift & 0xFF) as f64;
            ((v(RIM) * (1.0 - inside) + v(gold) * inside) * rim) as u32
        };
        *p = ((rim * 255.0) as u32) << 24 | part(16) << 16 | part(8) << 8 | part(0);
    }
    (c, x - x0, y - y0)
}

/// Distance to the edge of a polygon; negative inside.
fn from_polygon(v: &[(f64, f64)], x: f64, y: f64) -> f64 {
    let (mut near, mut inside) = (f64::MAX, false);
    for (i, a) in v.iter().enumerate() {
        let b = v[(i + v.len() - 1) % v.len()];
        let (e, w) = ((b.0 - a.0, b.1 - a.1), (x - a.0, y - a.1));
        let t = ((w.0 * e.0 + w.1 * e.1) / (e.0 * e.0 + e.1 * e.1)).clamp(0.0, 1.0);
        near = near.min((w.0 - e.0 * t).hypot(w.1 - e.1 * t));
        if (a.1 > y) != (b.1 > y) && x < e.0 * w.1 / e.1 + a.0 {
            inside = !inside;
        }
    }
    if inside { -near } else { near }
}

// ---------------------------------------------------------------- windows

/// A window whose picture Windows keeps: to fade it, only its opacity changes.
struct Layer(HWND);

impl Layer {
    /// `private`: left out of the captures, so that the assistant does not get confused by its own marks.
    fn new(private: bool) -> Self {
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        unsafe {
            let h = CreateWindowExW(style, CLASS, w!(""), WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap_or_default();
            if private {
                let _ = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
            }
            Layer(h)
        }
    }

    fn update(&self, picture: Option<(&Canvas, i32, i32)>, opacity: f64) {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (opacity.clamp(0.0, 1.0) * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8 };
        unsafe {
            let _ = match picture {
                Some((c, x, y)) => {
                    let (at, size, from) = (POINT { x, y }, SIZE { cx: c.w, cy: c.h }, POINT::default());
                    UpdateLayeredWindow(self.0, None, Some(&at), Some(&size), Some(c.dc), Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA)
                }
                None => UpdateLayeredWindow(self.0, None, None, None, None, None, COLORREF(0), Some(&blend), ULW_ALPHA),
            };
        }
    }

    /// Above everything, without taking the keyboard away from the game.
    fn raise(&self) {
        unsafe {
            let _ = SetWindowPos(self.0, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }

    fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.0, SW_HIDE);
        }
    }
}

const CLASS: windows::core::PCWSTR = w!("AsistentePoE2");

unsafe extern "system" fn quiet(h: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, a, b) }
}

struct Fade {
    from: f64,
    to: f64,
    step: u32,
    steps: u32,
}

struct Ui {
    app: Arc<App>,
    main: HWND,
    card: Layer,
    fade: Option<Fade>,
    marks: Vec<Mark>,
    lit: Vec<Layer>,
    spare: Vec<Layer>,
    phase: i32,
    guide: Option<SystemTime>,
}

fn guide_date() -> Option<SystemTime> {
    std::fs::metadata(data::path("datos/guia.json")).and_then(|m| m.modified()).ok()
}

fn opacity() -> f64 {
    data::setting_num("opacidad", 0.75).clamp(0.3, 1.0)
}

/// Runs until the application is closed.
pub fn run(app: Arc<App>) {
    unsafe {
        let class = WNDCLASSW { lpfnWndProc: Some(quiet), hInstance: GetModuleHandleW(None).unwrap_or_default().into(), lpszClassName: CLASS, ..Default::default() };
        RegisterClassW(&class);
        let Ok(main) = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, w!(""), WS_POPUP, 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) else { return };
        let _ = AddClipboardFormatListener(main);
        SetTimer(Some(main), timer::GUIDE, 500, None);
        app.window.store(main.0 as isize, Ordering::Release);
        let mut ui = Ui { app, main, card: Layer::new(false), fade: None, marks: vec![], lit: vec![], spare: vec![], phase: 0, guide: guide_date() };
        ui.wake();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            match (m.hwnd == main, m.message) {
                (true, QUIT) => break,
                (true, WAKE) => ui.wake(),
                (true, WM_CLIPBOARDUPDATE) => ui.clipboard_changed(),
                (true, WM_TIMER) => ui.tick(m.wParam.0),
                _ => {
                    DispatchMessageW(&m);
                }
            }
        }
    }
}

impl Ui {
    fn timer(&self, id: usize, ms: u128) {
        unsafe {
            SetTimer(Some(self.main), id, ms.clamp(1, 1_000_000) as u32, None);
        }
    }

    fn stop(&self, id: usize) {
        unsafe {
            let _ = KillTimer(Some(self.main), id);
        }
    }

    fn wake(&mut self) {
        self.draw_marks();
        self.next();
    }

    fn tick(&mut self, id: usize) {
        match id {
            timer::FADE => self.fading(),
            timer::HIDE => {
                self.stop(timer::HIDE);
                self.fade(opacity(), 0.0, 8, 25);
            }
            timer::PULSE => {
                self.draw_marks();
                self.phase = (self.phase + 1) % 16;
                let light = 0.3 + 0.7 * (self.phase - 8).abs() as f64 / 8.0; // a soft glow, to find it at a glance
                self.lit.iter().for_each(|l| l.update(None, light));
            }
            timer::NEXT => {
                self.stop(timer::NEXT);
                self.next();
            }
            timer::GUIDE => {
                let now = guide_date();
                if now.is_some() && now != self.guide {
                    self.guide = now; // you changed the guide in the application
                    self.app.guide_changed();
                }
            }
            timer::CLIPBOARD => {
                self.stop(timer::CLIPBOARD);
                self.copied();
            }
            _ => {}
        }
    }

    /// The game leaves its text all at once. Another program can still be writing its own, and reading it at that moment would make it fail.
    fn clipboard_changed(&mut self) {
        match crate::picture::game_in_front() {
            Some(_) => self.copied(),
            None => self.timer(timer::CLIPBOARD, 150),
        }
    }

    /// You copied something: if it is an item, that comes first.
    fn copied(&mut self) {
        match clipboard(self.main) {
            Some(t) => self.app.copied(t),
            None => self.timer(timer::CLIPBOARD, 30), // another program has it: again in a moment
        }
    }

    fn next(&mut self) {
        match self.app.next() {
            Ok(Some((card, seconds))) => {
                self.show(&card, seconds);
                self.next(); // what you asked for goes out now, even if another one is waiting
            }
            Ok(None) => {}
            Err(wait) => self.timer(timer::NEXT, wait.as_millis() + 1),
        }
    }

    fn show(&mut self, c: &Card, seconds: u64) {
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }; // the main screen
        let k = (h as f64 / 1080.0).max(0.8);
        let p = draw_card(c, h);
        let place = data::setting_text("posicion", "izquierda");
        let x = match place.as_str() {
            "derecha" => w - p.w - (18.0 * k) as i32,
            "centro" => (w - p.w) / 2,
            _ => (18.0 * k) as i32,
        };
        let y = (h as f64 * if place == "centro" { 0.11 } else { 0.30 }) as i32;
        self.app.set_card_area(Some(Area { x, y, w: p.w, h: p.h }));
        let to = opacity();
        self.card.update(Some((&p, x, y)), to * 0.5);
        self.card.raise();
        self.lit.iter().for_each(Layer::raise); // the new card cannot cover the marks
        self.fade(to * 0.5, to, 4, 15);
        self.timer(timer::HIDE, seconds as u128 * 1000);
    }

    fn fade(&mut self, from: f64, to: f64, steps: u32, ms: u128) {
        self.fade = Some(Fade { from, to, step: 0, steps });
        self.timer(timer::FADE, ms);
    }

    fn fading(&mut self) {
        let Some(f) = &mut self.fade else { return self.stop(timer::FADE) };
        f.step += 1;
        self.card.update(None, f.from + (f.to - f.from) * f.step as f64 / f.steps as f64);
        if f.step >= f.steps {
            if f.to == 0.0 {
                self.card.hide();
                self.app.set_card_area(None);
            }
            self.fade = None;
            self.stop(timer::FADE);
        }
    }

    /// Draws what the last shortcut left. The screen is not looked at here: only which window is in front.
    fn draw_marks(&mut self) {
        let (list, area) = {
            let mut m = self.app.marks.lock().unwrap_or_else(|e| e.into_inner());
            let in_front = m.list.is_empty() || game_window().is_some();
            (m.current(in_front).to_vec(), m.area)
        };
        if list == self.marks {
            return;
        }
        for l in self.lit.drain(..) {
            l.hide();
            self.spare.push(l);
        }
        let k = area.h as f64 / 1080.0;
        for m in &list {
            let l = self.spare.pop().unwrap_or_else(|| Layer::new(true));
            let (c, x, y) = draw_mark(m, k);
            l.update(Some((&c, area.x + x, area.y + y)), 1.0);
            l.raise();
            self.lit.push(l);
        }
        (self.marks, self.phase) = (list, 0);
        if self.marks.is_empty() { self.stop(timer::PULSE) } else { self.timer(timer::PULSE, 70) }
    }
}

/// How long until then, or None if it already passed.
pub fn until(t: Instant) -> Option<std::time::Duration> {
    t.checked_duration_since(Instant::now()).filter(|d| !d.is_zero())
}

/// For the tests: the card as a picture (width, height, BGRA).
pub fn card_picture(c: &Card, screen_height: i32) -> (i32, i32, Vec<u32>) {
    let mut p = draw_card(c, screen_height);
    (p.w, p.h, p.pixels().to_vec())
}

/// The mark and where its window goes.
pub fn mark_picture(m: &Mark, k: f64) -> ((i32, i32, Vec<u32>), i32, i32) {
    let (mut p, x, y) = draw_mark(m, k);
    ((p.w, p.h, p.pixels().to_vec()), x, y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};

    /// A mark in a real window (out of the screen, so that nobody sees it): in its place, over everything, without taking the focus or the clicks.
    #[test]
    fn windows_let_you_play() {
        unsafe {
            let class = WNDCLASSW { lpfnWndProc: Some(quiet), hInstance: GetModuleHandleW(None).unwrap().into(), lpszClassName: CLASS, ..Default::default() };
            RegisterClassW(&class);
            let front = GetForegroundWindow();
            let m = Mark { text: "Elige: Brutality I".into(), ..Mark::frame(300.0, 200.0, 280.0, 52.0, true) };
            let (mut c, x, y) = draw_mark(&m, 1.0);
            let l = Layer::new(false);
            l.update(Some((&c, x - 9000, y)), 1.0);
            l.raise();
            let mut r = RECT::default();
            GetWindowRect(l.0, &mut r).unwrap();
            assert_eq!((r.left, r.top, r.right, r.bottom), (x - 9000, y, x - 9000 + c.w, y + c.h));
            assert!(IsWindowVisible(l.0).as_bool() && GetForegroundWindow() == front);
            let style = WINDOW_EX_STYLE(GetWindowLongPtrW(l.0, GWL_EXSTYLE) as u32);
            assert!(style.contains(WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOOLWINDOW));
            assert_ne!(WindowFromPoint(POINT { x: r.left + c.w / 2, y: r.top + c.h - 10 }), l.0);
            let mut seen = Canvas::new(c.w, c.h);
            assert!(PrintWindow(l.0, seen.dc, PRINT_WINDOW_FLAGS(2)).as_bool());
            let (drawn, seen) = (c.pixels().to_vec(), seen.pixels().to_vec());
            let solid: Vec<usize> = (0..drawn.len()).filter(|i| drawn[*i] >> 24 == 255).collect();
            let same = solid.iter().filter(|i| (0..3).all(|s| (drawn[**i] >> (8 * s) & 0xFF).abs_diff(seen[**i] >> (8 * s) & 0xFF) <= 3)).count();
            println!("{} solid pixels, {same} seen as they were drawn", solid.len());
            assert!(solid.len() > 3000 && same * 100 >= solid.len() * 99);
            l.update(None, 0.3);
            l.hide();
            assert!(!IsWindowVisible(l.0).as_bool());
        }
    }
}
