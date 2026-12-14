//! Liquid Glass for the macOS style, drawn by rust-glass (vendor/rust-glass, MIT or Apache-2.0).
//!
//! rust-glass bends, blurs and lights whatever is drawn below its glass, inside its own frame. A shell's glass sits over
//! the desktop, so each surface (the dock, Start, menus, panels) is made like this:
//!
//! 1. The screen behind the window is copied, once: when the surface appears, and for the dock again only when what is
//!    behind it changed (the wallpaper, a window dragged under it). Never while painting a frame.
//! 2. A worker thread that owns the GPU draws that copy as the backdrop and a glass shape over it, off screen, and
//!    hands back the pixels. The GPU starts in the background: until it is ready, surfaces are a plain fill.
//! 3. The result is kept with its rounded corners cut in (soft edges, no rim, no shadow). A frame then costs one copy
//!    of that picture; the bar paints its icons and text over it with GDI as before.
//! 4. The frame is shown as a layered window with per-pixel alpha. Fills are solid: a highlight is exactly its colour.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Sender, SyncSender, channel, sync_channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use rust_glass::headless::Headless;
use rust_glass::prelude::*;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Which glass a surface is made of.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Mat {
    /// The dock: clear enough to see the wallpaper through.
    Bar,
    /// Start, menus and panels: thicker, so text over busy windows stays legible.
    Panel,
    /// Small labels over the dock: a plain fill, no glass (they come and go with the pointer).
    Label,
}

struct Job {
    w: u32,
    h: u32,
    ppp: f32,
    bg: Vec<u8>,
    /// The glass, in pixels of the frame: x, y, width, height, corner radius.
    shape: [f32; 5],
    mat: Mat,
    tint: f32,
    clarity: f32,
    light: bool,
}

static TX: OnceLock<Mutex<Sender<(Job, SyncSender<Vec<u8>>)>>> = OnceLock::new();
static READY: AtomicBool = AtomicBool::new(false);
/// 0 = not tried, 1 = starting, 2 = running, 3 = no GPU (or it stopped answering).
static STATE: AtomicU8 = AtomicU8::new(0);
static FAILS: AtomicU8 = AtomicU8::new(0);

/// Starts the GPU worker in the background (it takes seconds on a cold start). Safe to call often.
pub(crate) fn warm() {
    if STATE.compare_exchange(0, 1, Relaxed, Relaxed).is_err() {
        return;
    }
    let (tx, rx) = channel::<(Job, SyncSender<Vec<u8>>)>();
    let _ = TX.set(Mutex::new(tx));
    std::thread::spawn(move || {
        let Ok(mut hl) = Headless::new(64, 64, 1.0) else {
            STATE.store(3, Relaxed);
            return;
        };
        hl.set_full_redraw(true);
        let mut scene = Scene { img: None, next: None, shape: [0.0; 5], mat: Mat::Panel, tint: 0.3, clarity: 0.4, light: true };
        // one frame first: shaders and pipelines are built before the first surface needs them
        hl.step(&mut scene, 1.0 / 60.0, &[]);
        READY.store(true, Relaxed);
        STATE.store(2, Relaxed);
        // the dock was painted plain so far: now it can be glass
        unsafe { InvalidateRect(crate::BAR.load(Relaxed) as HWND, std::ptr::null(), 0) };
        while let Ok((job, reply)) = rx.recv() {
            hl.resize(job.w, job.h, job.ppp);
            scene.next = Some((job.w, job.h, job.bg));
            scene.shape = job.shape;
            scene.mat = job.mat;
            scene.tint = job.tint;
            scene.clarity = job.clarity;
            scene.light = job.light;
            hl.step(&mut scene, 1.0 / 60.0, &[]);
            let _ = reply.send(hl.pixels());
        }
    });
}

pub(crate) fn ready() -> bool {
    READY.load(Relaxed) && STATE.load(Relaxed) == 2
}

struct Scene {
    img: Option<ImageId>,
    next: Option<(u32, u32, Vec<u8>)>,
    shape: [f32; 5],
    mat: Mat,
    tint: f32,
    clarity: f32,
    light: bool,
}

impl App for Scene {
    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        if let Some((w, h, px)) = self.next.take() {
            if let Some(old) = self.img.take() {
                ctx.remove_image(old);
            }
            self.img = Some(ctx.add_image(w, h, px));
        }
        ctx.theme.dark = !self.light;
        ctx.theme.adaptive = false;
        ctx.theme.glass_tint = self.tint;
        let s = ctx.screen;
        let whole = rect(0.0, 0.0, 1.0, 1.0);
        if let Some(id) = self.img {
            // the copy covers the frame exactly; the stretched one under it fills what lies past the frame's edge
            ctx.background().image(s.expand(64.0), 0.0, id, whole, Color::WHITE);
            ctx.background().image(s, 0.0, id, whole, Color::WHITE);
        }
        let ppp = ctx.pixels_per_point;
        let [x, y, w, h, r] = self.shape;
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        // rust-glass's own materials, as its author tuned them: the bar is its REGULAR glass, moving towards its
        // CLEAR glass as the clarity setting rises; panels are its THICK glass. Only what would be drawn outside
        // the shape is switched off (the window is exactly the shape: a shadow or a spill would be cut off square).
        let k = self.clarity.clamp(0.0, 1.0);
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let mut m = if self.mat == Mat::Bar {
            let (r, c, t) = (Material::REGULAR, Material::CLEAR, k * 0.85);
            Material {
                refraction: mix(r.refraction, c.refraction, t),
                depth: mix(r.depth, c.depth, t),
                outer_refraction: mix(r.outer_refraction, c.outer_refraction, t),
                dispersion: mix(r.dispersion, c.dispersion, t),
                blur: mix(r.blur * 1.25, c.blur, t),
                light_range: (mix(r.light_range.0, c.light_range.0, t), 1.0),
                dark_range: (mix(r.dark_range.0, c.dark_range.0, t), mix(r.dark_range.1, c.dark_range.1, t * 0.6)),
                saturation: mix(r.saturation, c.saturation, t),
                rim: mix(r.rim, c.rim, t),
                inner_glow: mix(r.inner_glow, c.inner_glow, t),
                inner_shadow: mix(r.inner_shadow, c.inner_shadow, t),
                ..r
            }
        } else {
            let mut m = Material::THICK;
            m.blur *= 1.35 - 0.7 * k;
            m
        };
        m.shadow = 0.0;
        m.light_spill = 0.0;
        Panel::new("surface", rect(x / ppp, y / ppp, w / ppp, h / ppp)).corner(Corner::Radius(r / ppp)).material(m).padding(0.0).show(ctx, |_| {});
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Key {
    serial: u64,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    radius: i32,
    mat: u8,
    tint: u8,
    clarity: u8,
    light: bool,
    gpu: bool,
}

/// What a surface remembers between frames.
#[derive(Default)]
struct Cache {
    /// The screen copy: its rectangle on screen and its pixels (BGRA), and a number that changes with every copy.
    cap: Area,
    cap_px: Vec<u32>,
    serial: u64,
    /// The copy is out of date (the dock: something moved behind it).
    stale: bool,
    /// A frame of this window is on screen (so a new copy has to leave the window out).
    shown: bool,
    /// The finished surface: what it was made from, its pixels (premultiplied BGRA, corners cut) and, per row,
    /// where the fully solid pixels start and end.
    key: Key,
    baked: Vec<u32>,
    spans: Vec<(i32, i32)>,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Area {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

thread_local! {
    static CACHE: RefCell<HashMap<isize, Cache>> = RefCell::new(HashMap::new());
}
static SERIAL: AtomicU64 = AtomicU64::new(1);

/// The screen behind `hwnd` changed: its next frame copies it again.
pub(crate) fn refresh(hwnd: HWND) {
    CACHE.with_borrow_mut(|c| {
        if let Some(e) = c.get_mut(&(hwnd as isize)) {
            e.stale = true;
        }
    });
}

thread_local! { static HOME: std::cell::Cell<Option<(i32, i32)>> = const { std::cell::Cell::new(None) }; }

/// Where the window stands when it is not sliding in or out: the next `base` makes its glass for that place
/// instead of where the window is right now.
pub(crate) fn home(at: Option<(i32, i32)>) {
    HOME.set(at);
}

/// Forgets a window that closed.
pub(crate) fn forget(hwnd: HWND) {
    CACHE.with_borrow_mut(|c| c.remove(&(hwnd as isize)));
}

unsafe fn grab(r: Area) -> Vec<u32> {
    let (w, h) = ((r.right - r.left).max(1), (r.bottom - r.top).max(1));
    let sdc = GetDC(null_mut());
    let dc = CreateCompatibleDC(sdc);
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: 0, ..std::mem::zeroed() };
    let mut bits = null_mut();
    let bmp = CreateDIBSection(sdc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let old = SelectObject(dc, bmp);
    BitBlt(dc, 0, 0, w, h, sdc, r.left, r.top, SRCCOPY);
    GdiFlush();
    let px = if bits.is_null() { vec![0; (w * h) as usize] } else { std::slice::from_raw_parts(bits as *const u32, (w * h) as usize).to_vec() };
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    ReleaseDC(null_mut(), sdc);
    px
}

/// Copies the screen behind a window that is on screen: the window is left out of screen copies
/// (WDA_EXCLUDEFROMCAPTURE) for just this copy, so screenshots and screen sharing still show it.
unsafe fn grab_behind(hwnd: HWND, r: Area) -> Vec<u32> {
    SetWindowDisplayAffinity(hwnd, 0x11);
    windows_sys::Win32::Graphics::Dwm::DwmFlush();
    let px = grab(r);
    SetWindowDisplayAffinity(hwnd, 0);
    px
}

/// Timings for tuning: set WINRUST_GLASS_TRACE to a file name and every capture and render is written there.
fn trace(what: &str, t0: std::time::Instant, w: i32, h: i32) {
    static F: OnceLock<Option<String>> = OnceLock::new();
    if let Some(f) = F.get_or_init(|| std::env::var("WINRUST_GLASS_TRACE").ok()) {
        use std::io::Write;
        if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
            let _ = writeln!(o, "{what} {w}x{h} {:.1} ms", t0.elapsed().as_secs_f32() * 1000.0);
        }
    }
}

/// A line in the trace (see `trace`).
pub(crate) fn note(what: &str) {
    static F: OnceLock<Option<String>> = OnceLock::new();
    if let Some(f) = F.get_or_init(|| std::env::var("WINRUST_GLASS_TRACE").ok()) {
        use std::io::Write;
        if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
            let _ = writeln!(o, "{what}");
        }
    }
}

/// The plain colour of a surface without glass, 0x00RRGGBB.
fn flat(mat: Mat, light: bool) -> u32 {
    match (mat, light) {
        (Mat::Bar, true) => 0xECEEF2,
        (Mat::Bar, false) => 0x1E1E22,
        (Mat::Panel, true) => 0xF2F3F6,
        (Mat::Panel, false) => 0x1C1C1F,
        (Mat::Label, true) => 0xFBFBFC,
        (Mat::Label, false) => 0x2C2C30,
    }
}

/// Cuts the rounded corners into an opaque picture: soft edges, alpha premultiplied. Returns the solid span of each row.
fn cut(px: &mut [u32], w: i32, h: i32, radius: i32) -> Vec<(i32, i32)> {
    let r = radius.clamp(0, w.min(h) / 2);
    let mut spans = vec![(0, w); h as usize];
    if r == 0 {
        return spans;
    }
    let rf = r as f32;
    for y in 0..h {
        let cy = if y < r { rf } else if y >= h - r { h as f32 - rf } else { continue };
        let py = y as f32 + 0.5;
        let mut first = r;
        for x in 0..r {
            // the same on both sides: the left corner's pixel x mirrors to w - 1 - x
            let fx = x as f32 + 0.5;
            let d = ((fx - rf).powi(2) + (py - cy).powi(2)).sqrt() - rf;
            let a = (0.5 - d).clamp(0.0, 1.0);
            if a >= 1.0 {
                first = first.min(x);
                continue;
            }
            for i in [(y * w + x) as usize, (y * w + w - 1 - x) as usize] {
                let p = px[i];
                let k = |c: u32| ((c & 255) as f32 * a) as u32;
                px[i] = ((a * 255.0) as u32) << 24 | k(p >> 16) << 16 | k(p >> 8) << 8 | k(p);
            }
        }
        spans[y as usize] = (first, w - first);
    }
    spans
}

/// Fills the frame of a surface (`bits`: `w` x `h` BGRA pixels) with its glass: the whole client area is one shape
/// with corners of `radius` px. `live`: the surface stays on screen (the dock), so its screen copy spans the screen's
/// width (the dock's width changes) and is taken again after `refresh`.
pub(crate) unsafe fn base(hwnd: HWND, bits: *mut u32, w: i32, h: i32, radius: i32, mat: Mat, live: bool) {
    if bits.is_null() || w <= 0 || h <= 0 {
        return;
    }
    let frame = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
    let cfg = winrust_common::style::glass_cfg();
    let light = winrust_common::style::mac_light();
    let gpu = cfg.liquid && mat != Mat::Label;
    if gpu {
        warm();
    }
    let id = hwnd as isize;
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut wr);
    if let Some((x, y)) = HOME.get() {
        (wr.left, wr.top) = (x, y);
    }
    let m = crate::sc(28); // room around the glass: its blur and bend read the backdrop past its edge
    let (vx, vy) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
    let (vr, vb) = (vx + GetSystemMetrics(SM_CXVIRTUALSCREEN), vy + GetSystemMetrics(SM_CYVIRTUALSCREEN));
    let scene = Area { left: wr.left - m, top: wr.top - m, right: wr.left + w + m, bottom: wr.top + h + m };
    let need = Area { left: scene.left.max(vx), top: scene.top.max(vy), right: scene.right.min(vr), bottom: scene.bottom.min(vb) };
    let want = if live { Area { left: vx, right: vr, ..need } } else { need };
    let use_gpu = gpu && ready();
    if use_gpu {
        let (have, shown) = CACHE.with_borrow(|c| {
            c.get(&id).map_or((false, false), |e| {
                let covers = !e.cap_px.is_empty() && e.cap.left <= need.left && e.cap.right >= need.right && e.cap.top <= need.top && e.cap.bottom >= need.bottom;
                (covers && !(live && e.stale), e.shown)
            })
        });
        if !have {
            let t0 = std::time::Instant::now();
            let px = if shown { grab_behind(hwnd, want) } else { grab(want) };
            trace(if shown { "capture-behind" } else { "capture" }, t0, want.right - want.left, want.bottom - want.top);
            CACHE.with_borrow_mut(|c| {
                if c.len() > 12 {
                    c.retain(|&k, _| k == id || IsWindow(k as HWND) != 0);
                }
                let e = c.entry(id).or_default();
                // the same picture as before (nothing moved behind the glass): the glass made from it stands
                if e.cap != want || e.cap_px != px {
                    e.cap = want;
                    e.cap_px = px;
                    e.serial = SERIAL.fetch_add(1, Relaxed);
                }
                e.stale = false;
            });
        }
    }
    CACHE.with_borrow_mut(|c| {
        let e = c.entry(id).or_default();
        let key = Key { serial: if use_gpu { e.serial } else { 0 }, x: scene.left, y: scene.top, w, h, radius, mat: mat as u8, tint: cfg.tint, clarity: cfg.clarity, light, gpu: use_gpu };
        if e.key != key || e.baked.len() != frame.len() {
            let t0 = std::time::Instant::now();
            let (sw, sh) = (w + 2 * m, h + 2 * m);
            // The glass is rendered small and stretched: it is a blur, so nothing is lost, and a panel opens in a
            // fraction of the time (a third of the size is a ninth of the pixels to upload, render and read back).
            // The bar is rendered pixel for pixel: its bend and its rim are fine detail. A panel is a deep blur:
            // rendered at half size and stretched it looks the same and opens in a quarter of the time.
            let f = if mat == Mat::Panel && crate::SCALE.get() >= 2.0 { 2 } else { 1 };
            let (lw, lh) = ((sw + f - 1) / f, (sh + f - 1) / f);
            let mut glass = None;
            if use_gpu {
                // the backdrop of the scene, cut from the copy and averaged down (black where it runs off the screen)
                let (cw, ch) = (e.cap.right - e.cap.left, e.cap.bottom - e.cap.top);
                let (ox, oy) = (scene.left - e.cap.left, scene.top - e.cap.top);
                let mut bg = vec![0u8; (lw * lh * 4) as usize];
                for ly in 0..lh {
                    for lx in 0..lw {
                        let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
                        for dy in 0..f {
                            let sy = oy + ly * f + dy;
                            if sy < 0 || sy >= ch {
                                continue;
                            }
                            for dx in 0..f {
                                let sx = ox + lx * f + dx;
                                if sx < 0 || sx >= cw {
                                    continue;
                                }
                                let p = e.cap_px[(sy * cw + sx) as usize];
                                r += p >> 16 & 255;
                                g += p >> 8 & 255;
                                b += p & 255;
                                n += 1;
                            }
                        }
                        let o = ((ly * lw + lx) * 4) as usize;
                        if n > 0 {
                            bg[o] = (r / n) as u8;
                            bg[o + 1] = (g / n) as u8;
                            bg[o + 2] = (b / n) as u8;
                        }
                        bg[o + 3] = 255;
                    }
                }
                let k = 1.0 / f as f32;
                let (reply, got) = sync_channel(1);
                let job = Job { w: lw as u32, h: lh as u32, ppp: crate::SCALE.get() * k, bg, shape: [m as f32 * k, m as f32 * k, w as f32 * k, h as f32 * k, radius as f32 * k], mat, tint: cfg.tint as f32 / 100.0, clarity: cfg.clarity as f32 / 100.0, light };
                let sent = TX.get().and_then(|t| t.lock().ok()).is_some_and(|t| t.send((job, reply)).is_ok());
                glass = if sent { got.recv_timeout(Duration::from_millis(400)).ok().filter(|px| px.len() == (lw * lh * 4) as usize) } else { None };
                if glass.is_none() && FAILS.fetch_add(1, Relaxed) >= 2 {
                    STATE.store(3, Relaxed); // the GPU does not answer: plain surfaces from now on
                }
            }
            let mut baked = vec![0xFF00_0000 | flat(mat, light); frame.len()];
            if let Some(px) = &glass {
                // stretched back, between the four nearest: 8-bit fixed point
                let at = |v: i32, max: i32| {
                    let u = (((v + m) * 2 + 1) * 256 / (2 * f) - 128).clamp(0, (max - 1) * 256);
                    ((u >> 8) as usize, ((u >> 8) + 1).min(max - 1) as usize, (u & 255) as u32)
                };
                let xs: Vec<(usize, usize, u32)> = (0..w).map(|x| at(x, lw)).collect();
                for y in 0..h {
                    let (y0, y1, wy) = at(y, lh);
                    let (r0, r1) = (&px[y0 * lw as usize * 4..(y0 + 1) * lw as usize * 4], &px[y1 * lw as usize * 4..(y1 + 1) * lw as usize * 4]);
                    let dst = &mut baked[(y * w) as usize..((y + 1) * w) as usize];
                    for (d, &(x0, x1, wx)) in dst.iter_mut().zip(&xs) {
                        let ch = |c: usize| {
                            let top = r0[x0 * 4 + c] as u32 * (256 - wx) + r0[x1 * 4 + c] as u32 * wx;
                            let bot = r1[x0 * 4 + c] as u32 * (256 - wx) + r1[x1 * 4 + c] as u32 * wx;
                            (top * (256 - wy) + bot * wy) >> 16
                        };
                        *d = 0xFF00_0000 | ch(0) << 16 | ch(1) << 8 | ch(2);
                    }
                }
            }
            e.spans = cut(&mut baked, w, h, radius);
            e.baked = baked;
            // a failed render is tried again on the next frame (until the GPU is given up on)
            e.key = if use_gpu && glass.is_none() { Key::default() } else { key };
            trace(if glass.is_some() { "glass" } else { "plain" }, t0, w, h);
        }
        frame.copy_from_slice(&e.baked);
    });
}

/// Shows the frame painted over `base`: GDI leaves alpha at 0 where it drew, so the solid part of each row is made
/// opaque again and the soft corners are put back as they were cut.
pub(crate) unsafe fn present(hwnd: HWND, dc: HDC, bits: *mut u32, w: i32, h: i32) {
    if bits.is_null() || w <= 0 || h <= 0 {
        return;
    }
    GdiFlush();
    let t0 = std::time::Instant::now();
    let frame = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
    CACHE.with_borrow_mut(|c| {
        let e = c.entry(hwnd as isize).or_default();
        if e.baked.len() == frame.len() && e.spans.len() == h as usize {
            for y in 0..h as usize {
                let (a, b) = e.spans[y];
                let row = &mut frame[y * w as usize..(y + 1) * w as usize];
                let cut = &e.baked[y * w as usize..(y + 1) * w as usize];
                row[..a as usize].copy_from_slice(&cut[..a as usize]);
                row[b as usize..].copy_from_slice(&cut[b as usize..]);
                for p in &mut row[a as usize..b as usize] {
                    *p |= 0xFF00_0000;
                }
            }
        } else {
            frame.iter_mut().for_each(|p| *p |= 0xFF00_0000);
        }
        e.shown = true;
    });
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut wr);
    let size = SIZE { cx: w, cy: h };
    let src = POINT { x: 0, y: 0 };
    let dst = POINT { x: wr.left, y: wr.top };
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    UpdateLayeredWindow(hwnd, null_mut(), &dst, &size, dc, &src, 0, &blend, ULW_ALPHA);
    trace("present", t0, w, h);
}

/// Makes a window ready for `present`: layered (reset, so an earlier SetLayeredWindowAttributes does not block
/// UpdateLayeredWindow), without DWM's blur, border or rounding.
pub(crate) unsafe fn adopt(hwnd: HWND) {
    let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    let tagged = !GetPropW(hwnd, crate::wide("liquid").as_ptr()).is_null();
    if !tagged || ex & WS_EX_LAYERED as isize == 0 {
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize));
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
        SetPropW(hwnd, crate::wide("liquid").as_ptr(), 1 as _);
        CACHE.with_borrow_mut(|c| {
            if let Some(e) = c.get_mut(&(hwnd as isize)) {
                e.shown = false;
            }
        });
    }
}

/// Undoes `adopt` for the other styles.
pub(crate) unsafe fn release(hwnd: HWND) {
    if !GetPropW(hwnd, crate::wide("liquid").as_ptr()).is_null() {
        RemovePropW(hwnd, crate::wide("liquid").as_ptr());
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize));
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
        forget(hwnd);
    }
}

/// Times a whole frame for the trace (written when it is dropped).
pub(crate) struct Span(&'static str, std::time::Instant);

impl Span {
    pub(crate) fn new(what: &'static str) -> Span {
        Span(what, std::time::Instant::now())
    }
}

impl Drop for Span {
    fn drop(&mut self) {
        trace(self.0, self.1, 0, 0);
    }
}

// ---------- fast fills ----------
//
// GDI+ fills a rounded rectangle with its software rasteriser: a panel of twenty cards at 300 % scaling spent 50 ms a
// frame there. A glass surface paints into a DIB this program owns, so its rounded fills are written straight into
// the pixels: solid rows as runs, the four corners by distance to the arc.

thread_local! {
    static FRAME: std::cell::Cell<(isize, *mut u32, i32, i32)> = const { std::cell::Cell::new((0, null_mut(), 0, 0)) };
}

/// While it lives, fills on `dc` go straight into `bits` (`w` x `h` BGRA pixels, the DIB selected into `dc`).
pub(crate) struct Frame;

pub(crate) fn frame(dc: HDC, bits: *mut u32, w: i32, h: i32) -> Frame {
    FRAME.set((dc as isize, bits, w, h));
    Frame
}

impl Drop for Frame {
    fn drop(&mut self) {
        FRAME.set((0, null_mut(), 0, 0));
    }
}

#[inline]
fn blend(p: &mut u32, src: [f32; 3], a: f32) {
    if a >= 0.996 {
        *p = 0xFF00_0000 | (src[2] as u32) << 16 | (src[1] as u32) << 8 | src[0] as u32;
    } else if a > 0.003 {
        let d = *p;
        let m = |dc: u32, sc: f32| (dc as f32 + (sc - dc as f32) * a) as u32;
        *p = 0xFF00_0000 | m(d >> 16 & 255, src[2]) << 16 | m(d >> 8 & 255, src[1]) << 8 | m(d & 255, src[0]);
    }
}

/// Fills a rounded rectangle (corner radius `radius`) with COLORREF `c` at opacity `a`, if `dc` draws on a frame of
/// glass. Returns false when it does not: the caller then fills with GDI+.
pub(crate) unsafe fn fill(dc: HDC, x: f32, y: f32, w: f32, h: f32, radius: f32, c: u32, a: f32) -> bool {
    let (fdc, bits, fw, fh) = FRAME.get();
    if fdc != dc as isize || bits.is_null() {
        return false;
    }
    if w <= 0.0 || h <= 0.0 || a <= 0.003 {
        return true;
    }
    GdiFlush();
    let px = std::slice::from_raw_parts_mut(bits, (fw * fh) as usize);
    let (x0, y0, x1, y1) = (x, y, x + w, y + h);
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    let src = [(c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32]; // B, G, R
    let (ya, yb) = ((y0.floor() as i32).max(0), (y1.ceil() as i32).min(fh));
    let (xa, xb) = ((x0.floor() as i32).max(0), (x1.ceil() as i32).min(fw));
    if xa >= xb {
        return true;
    }
    for yy in ya..yb {
        let py = yy as f32 + 0.5;
        let cv = ((py + 0.5).min(y1) - (py - 0.5).max(y0)).clamp(0.0, 1.0) * a; // a straight edge through this row
        let dy = if py < y0 + r { y0 + r - py } else if py > y1 - r { py - (y1 - r) } else { 0.0 };
        let row = &mut px[(yy * fw) as usize..((yy + 1) * fw) as usize];
        if dy <= 0.0 || r < 0.5 {
            if cv >= 0.996 {
                row[xa as usize..xb as usize].fill(0xFF00_0000 | (src[2] as u32) << 16 | (src[1] as u32) << 8 | src[0] as u32);
            } else {
                row[xa as usize..xb as usize].iter_mut().for_each(|p| blend(p, src, cv));
            }
            continue;
        }
        // a row through the corners: by distance to the arc at both ends, a run in between
        let (la, rb) = (((x0 + r).ceil() as i32).clamp(xa, xb), ((x1 - r).floor() as i32).clamp(xa, xb));
        for xx in xa..la {
            let dx = x0 + r - (xx as f32 + 0.5);
            let cov = if dx <= 0.0 { 1.0 } else { (0.5 - ((dx * dx + dy * dy).sqrt() - r)).clamp(0.0, 1.0) };
            blend(&mut row[xx as usize], src, cov * a);
        }
        if la < rb {
            if a >= 0.996 {
                row[la as usize..rb as usize].fill(0xFF00_0000 | (src[2] as u32) << 16 | (src[1] as u32) << 8 | src[0] as u32);
            } else {
                row[la as usize..rb as usize].iter_mut().for_each(|p| blend(p, src, a));
            }
        }
        for xx in rb.max(la)..xb {
            let dx = xx as f32 + 0.5 - (x1 - r);
            let cov = if dx <= 0.0 { 1.0 } else { (0.5 - ((dx * dx + dy * dy).sqrt() - r)).clamp(0.0, 1.0) };
            blend(&mut row[xx as usize], src, cov * a);
        }
    }
    true
}
