// The macOS style: one slim bar of Liquid Glass (liquid.rs) as wide as what is on it. Left to right: Start, a search
// pill, the apps (a soft tile behind the one in front, a short line under each running one), the tray and status
// icons, and the time and date on one line. No rim, no shadow, nothing that moves under the pointer: hovering only
// lights a tile, so a frame is cheap. App icons are scaled smoothly from hi-res sources by GDI+.
use super::*;
use windows_sys::Win32::Graphics::GdiPlus::{
    ColorAdjustTypeDefault, ColorMatrix, ColorMatrixFlagsDefault, GdipAddPathArc, GdipClosePathFigure, GdipCreateBitmapFromScan0, GdipCreateImageAttributes, GdipCreatePath, GdipDeletePath, GdipDisposeImage,
    GdipDisposeImageAttributes, GdipDrawImageRectRect, GdipDrawLine, GdipFillPath, GdipSetImageAttributesColorMatrix, GdipSetInterpolationMode, GdipSetPixelOffsetMode, GdipSetSmoothingMode, GpBitmap, GpImage,
    GpImageAttributes, InterpolationModeHighQualityBicubic, PixelOffsetModeHighQuality,
};

const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;

thread_local! {
    static BMPS: RefCell<HashMap<isize, (usize, Vec<u8>)>> = RefCell::new(HashMap::new()); // HICON -> GDI+ bitmap and its pixels
    static BOUNCE: RefCell<HashMap<isize, (u64, bool)>> = RefCell::new(HashMap::new()); // button key -> (since, attention)
    static NAMES: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new()); // exe -> product name
    static UNDER: Cell<(bool, [i32; 4])> = const { Cell::new((false, [0; 4])) }; // a window lies under the dock, and where
}

fn size_step() -> i32 {
    [-4, 0, 6][i18n::style::bar_size() as usize % 3]
}

/// An app icon; the icon size setting takes it from 30 to 38 px (before scaling).
pub(crate) fn icon_rest() -> f32 {
    sc(22 + size_step()) as f32 + sc(16) as f32 * i18n::style::icon_size() as f32 / 100.0
}

/// The bar's height: the icon and a little air, room for the line under a running app.
pub(crate) fn bar_height() -> i32 {
    icon_rest().round() as i32 + sc(9)
}

/// One app's cell.
pub(crate) fn cell() -> i32 {
    icon_rest().round() as i32 + sc(18)
}

/// The size app icons are loaded at.
pub(crate) fn icon_load_px() -> i32 {
    icon_rest().round() as i32 // drawn at this size: no scaling
}

/// The air a divider stands in.
pub(crate) fn divider_room() -> i32 {
    sc(29)
}

/// The air between the pieces of the right group (tray, status, clock).
pub(crate) fn group_gap() -> i32 {
    sc(10)
}

pub(crate) fn pad() -> i32 {
    sc(12)
}

/// A small button of the bar (search as an icon, Task View).
fn small() -> i32 {
    sc(40)
}

/// Search: its left edge and width (width 0 when it is switched off), and whether it is the pill (else an icon).
pub(crate) fn search() -> (i32, i32, bool) {
    let x = pad() + cell();
    match i18n::style::glass_cfg().search {
        1 => (x + sc(8), sc(190), true),
        2 => (x, small(), false),
        _ => (x, 0, false),
    }
}

/// The Task View button: its left edge and width (0 when it is switched off). It follows search.
pub(crate) fn taskview() -> (i32, i32) {
    let (sx, sw, pill) = search();
    (sx + sw + if pill { sc(6) } else { 0 }, if i18n::style::glass_cfg().taskview { small() } else { 0 })
}

/// Where the first app's cell starts: after Start, search, Task View and a divider.
pub(crate) fn apps_x0() -> i32 {
    let (tx, tw) = taskview();
    tx + tw + divider_room()
}

/// The middle of search or Task View, along the bar (for their labels).
pub(crate) fn lead_cx(h: i32) -> i32 {
    let (x, w) = if h == SEARCH { let s = search(); (s.0, s.1) } else { taskview() };
    x + w / 2
}

thread_local! {
    static NOTES: Cell<usize> = const { Cell::new(0) }; // notifications that wait, as last counted
}

/// The notification bell's width: wider when it shows a number (0 when it is switched off).
pub(crate) fn bell_w() -> i32 {
    if !i18n::style::glass_cfg().bell { 0 } else if NOTES.get() > 0 { sc(50) } else { sc(34) }
}

/// The bell's left edge: it stands left of the clock.
pub(crate) fn bell_x(l: &Layout) -> i32 {
    l.clock.0 - group_gap() - bell_w()
}

/// Where the apps end (`n`: buttons on the bar, Start included).
fn apps_end(n: i32) -> i32 {
    if n > 1 { apps_x0() + (n - 1) * cell() } else { apps_x0() - divider_room() }
}

/// The width the bar wants: everything on it, and no more.
pub(crate) unsafe fn target_w() -> i32 {
    let big = 100_000;
    let l = layout(big);
    let w = apps_end(primary_n() as i32) + divider_room() + (big - l.apps.0);
    w.min(GetSystemMetrics(SM_CXSCREEN) - sc(16))
}

pub(crate) unsafe fn width() -> i32 {
    target_w()
}

/// The bar takes its new width when what is on it changed (asked for after the frame, not inside it).
pub(crate) unsafe fn follow_width(hwnd: HWND) {
    let mut cr: RECT = zeroed();
    GetClientRect(hwnd, &mut cr);
    if cr.right != target_w() {
        SetTimer(hwnd, 41, 1, None);
    }
}

pub(crate) unsafe fn width_step(hwnd: HWND) {
    KillTimer(hwnd, 41);
    let (x, w) = bar_x_w();
    SetWindowPos(hwnd, null_mut(), x, bar_y(), w, bar_h(), SWP_NOZORDER | SWP_NOACTIVATE);
    InvalidateRect(hwnd, null(), 0);
    corner_place(hwnd);
}

// ---------- the corner ----------
//
// The bottom right corner of the screen shows the desktop, as the end of the Windows taskbar does. Nothing is drawn
// there: a window of 1/255 opacity (a fully clear one would not be clicked) in the bar's own strip, right of the bar.

static CORNER: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

unsafe extern "system" fn corner_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONUP => {
            let (down, up) = winrust_common::desktop::toggle_report();
            liquid::note(&format!("corner click: minimized {down}, restored {up}"));
            0
        }
        WM_MOUSEACTIVATE => 3, // MA_NOACTIVATE: the click takes the focus from nobody
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

pub(crate) unsafe fn corner_hide() {
    let c = CORNER.load(Relaxed) as HWND;
    if !c.is_null() {
        ShowWindow(c, SW_HIDE);
    }
}

/// Puts the corner where it belongs (made on first use): right of the bar, in the strip the bar keeps free. Hidden
/// while something fills the whole screen (a film, a game): its corner is its own.
pub(crate) unsafe fn corner_place(bar: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, RegisterClassW, SetLayeredWindowAttributes, LWA_ALPHA, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP};
    let mut c = CORNER.load(Relaxed) as HWND;
    if c.is_null() {
        let class = wide("topbar-corner");
        let inst = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null());
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(corner_proc);
        wc.hInstance = inst;
        wc.lpszClassName = class.as_ptr();
        wc.hbrBackground = GetStockObject(BLACK_BRUSH) as _;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        RegisterClassW(&wc);
        c = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, class.as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), inst, null());
        if c.is_null() {
            return;
        }
        SetLayeredWindowAttributes(c, 0, 1, LWA_ALPHA);
        CORNER.store(c as isize, Relaxed);
    }
    let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    let full = crate::FULLSCREEN.load(Relaxed); // the bar's own test: it is out of the way then too
    let mut b: RECT = zeroed();
    GetWindowRect(bar, &mut b);
    if full || IsWindowVisible(bar) == 0 || !crate::mac_dock() {
        ShowWindow(c, SW_HIDE);
        return;
    }
    let w = sc(72).min(sw - b.right - sc(2)).max(sc(5));
    let h = (sh - b.top + sc(2)).clamp(sc(20), sc(90));
    SetWindowPos(c, HWND_TOPMOST, sw - w, sh - h, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
}

/// Apps may reach under the dock: "fill the screen" is chosen, or some apps are set to. The dock keeps no strip of
/// the screen then, because Windows lets a maximized window be made smaller than the work area but never larger:
/// everything fills, and fit_app shortens the windows that are to stop above the dock.
pub(crate) fn floats() -> bool {
    i18n::style::glass_cfg().fill || !i18n::style::dock_apps().is_empty()
}

/// This window's app takes the whole screen when maximized (the setting, turned around for the apps in dock-apps.txt).
unsafe fn fills(w: HWND) -> bool {
    let exe = exe_of(w);
    let name = exe.rsplit('\\').next().unwrap_or("").to_lowercase();
    i18n::style::glass_cfg().fill != (!name.is_empty() && i18n::style::dock_apps().contains(&name))
}

/// The frame a maximized window of this bar's screen hangs over the edges by, None for any other window.
unsafe fn zoomed_here(w: HWND) -> Option<(RECT, i32)> {
    if IsWindowVisible(w) == 0 || IsIconic(w) != 0 || IsZoomed(w) == 0 {
        return None;
    }
    let mut r: RECT = zeroed();
    GetWindowRect(w, &mut r);
    let frame = -r.left;
    ((0..=sc(16)).contains(&frame) && r.right == GetSystemMetrics(SM_CXSCREEN) + frame && r.top == -frame).then_some((r, frame))
}

/// A maximized window gets the height its app is set to: the whole screen, or down to the dock. Only the size
/// changes, as when the work area changes: the window stays maximized.
pub(crate) unsafe fn fit_app(w: HWND) {
    if !crate::mac_dock() || i18n::style::autohide() || !floats() || IsHungAppWindow(w) != 0 {
        return;
    }
    let Some((r, frame)) = zoomed_here(w) else { return };
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let want = if fills(w) { sh } else { sh - bar_h() - dock_gap() } + frame;
    if (r.bottom - want).abs() > 1 {
        SetWindowPos(w, null_mut(), 0, 0, r.right - r.left, want - r.top, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// The dock lies over an app that fills the screen and is set to get out of its way: the topmost window that
/// reaches under the dock is such a maximized one.
pub(crate) unsafe fn covered(bar: HWND) -> bool {
    use windows_sys::Win32::Graphics::Dwm::DwmGetWindowAttribute;
    if !floats() || i18n::style::glass_cfg().float || i18n::style::autohide() {
        return false;
    }
    let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    let top = sh - bar_h() - dock_gap();
    let (x, bw) = bar_x_w();
    let mut w = GetTopWindow(null_mut());
    let mut left = 400; // never the whole list: the answer is near the top
    while !w.is_null() && left > 0 {
        left -= 1;
        let ex = GetWindowLongW(w, GWL_EXSTYLE) as u32;
        let mut r: RECT = zeroed();
        let mut cloak = 0u32;
        if w != bar && IsWindowVisible(w) != 0 && IsIconic(w) == 0 && ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT) == 0 && GetWindowRect(w, &mut r) != 0 && r.bottom > top + sc(4) && r.right > x && r.left < x + bw && r.top < sh && r.left < sw {
            DwmGetWindowAttribute(w, 14, &mut cloak as *mut u32 as _, 4); // DWMWA_CLOAKED: another desktop's, or a sleeping store app's
            if cloak == 0 {
                let mut cls = [0u16; 32];
                let n = GetClassNameW(w, cls.as_mut_ptr(), 32).max(0) as usize;
                if matches!(String::from_utf16_lossy(&cls[..n]).as_str(), "Progman" | "WorkerW" | "RustExplorer") {
                    return false; // the desktop
                }
                // a maximized app that fills the screen, or a window snapped to a side (it runs the screen's whole height)
                return match zoomed_here(w) {
                    Some(_) => fills(w),
                    None => IsZoomed(w) == 0 && r.top <= sc(2) && r.bottom >= sh && r.bottom <= sh + sc(16),
                };
            }
        }
        w = GetWindow(w, GW_HWNDNEXT);
    }
    false
}

/// The apps on the dock, written down for Oxid's settings app when they change (it lists them for the exceptions).
unsafe fn seen_apps() {
    thread_local! { static LAST: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) }; }
    let n = BTNS.with_borrow(|b| b.len());
    let mut v: Vec<(String, String)> = vec![];
    for i in 1..n {
        let Some((p, w, pin_id, stem)) = button_app(i) else { continue };
        let file = p.rsplit('\\').next().unwrap_or("").to_lowercase();
        if file.ends_with(".exe") && !is_host(&p) && !v.iter().any(|x| x.0 == file) {
            let name = real_name(&p, w, &pin_id);
            v.push((file, if name.is_empty() { stem } else { name }));
        }
    }
    if LAST.with_borrow(|l| *l != v) {
        i18n::style::set_dock_seen(&v);
        LAST.set(v);
    }
}

/// Once a second: when the window in front lies under the bar (or just left), the glass copies the screen again.
/// A maximized window never does: the bar keeps its own strip.
pub(crate) unsafe fn tick(hwnd: HWND) {
    let fg = GetForegroundWindow();
    let (mut over, mut at) = (false, [0; 4]);
    if !fg.is_null() && fg != hwnd && IsIconic(fg) == 0 && IsWindowVisible(fg) != 0 && IsWindowVisible(hwnd) != 0 {
        let (mut r, mut b): (RECT, RECT) = (zeroed(), zeroed());
        GetWindowRect(fg, &mut r);
        GetWindowRect(hwnd, &mut b);
        // a maximized window hangs over its edges by its (invisible) frame: that part does not count
        let frame = if IsZoomed(fg) != 0 { (-r.left).clamp(0, sc(16)) } else { 0 };
        over = r.bottom - frame > b.top && r.top < b.bottom && r.right > b.left && r.left < b.right;
        at = [r.left, r.top, r.right, r.bottom];
    }
    // "fill the screen" switched, or the list of exceptions changed: the strip comes or goes, the windows follow
    thread_local! { static FIT: RefCell<Option<(bool, Vec<String>)>> = const { RefCell::new(None) }; }
    fit_app(fg);
    let now = (i18n::style::glass_cfg().fill, i18n::style::dock_apps());
    if FIT.with_borrow(|f| f.as_ref() != Some(&now)) {
        let first = FIT.replace(Some(now)).is_none();
        if !first {
            place(hwnd);
        }
        BTNS.with_borrow(|b| b.iter().flat_map(|b| &b.wins).for_each(|&w| fit_app(w)));
    }
    seen_apps();
    // what lies under the glass moves (a page scrolls): looked at again every other second, never while the bar is in use
    thread_local! { static AGE: Cell<u32> = const { Cell::new(0) }; }
    let age = AGE.get() + 1;
    AGE.set(age);
    if over && age % 2 == 0 && HOT.get() == NONE && !fly::any_open() {
        liquid::refresh(hwnd);
        InvalidateRect(hwnd, null(), 0);
    }
    corner_place(hwnd);
    // the bell's number: Windows is asked every few seconds (in a thread), the answer is counted here
    if i18n::style::glass_cfg().bell {
        thread_local! { static N: Cell<u32> = const { Cell::new(0) }; }
        let n = N.get();
        N.set(n + 1);
        if n % 5 == 1 {
            notif::refresh();
        }
        let count = notif::LIST.lock().map(|l| l.as_ref().map_or(0, |v| v.len())).unwrap_or(0);
        if NOTES.replace(count) != count {
            InvalidateRect(hwnd, null(), 0);
        }
    }
    let (was, was_at) = UNDER.replace((over, at));
    if over != was || (over && at != was_at) {
        liquid::refresh(hwnd);
        InvalidateRect(hwnd, null(), 0);
    }
}

/// An app starts (or asks for attention): its icon bounces until a window shows up (at most a few seconds).
pub(crate) unsafe fn bounce(key: isize, attention: bool) {
    BOUNCE.with_borrow_mut(|m| {
        m.entry(key).or_insert((now_ms(), attention));
    });
    let bar = BAR.load(Relaxed) as HWND;
    InvalidateRect(bar, null(), 0);
}

/// How high the icon of `key` is in its bounce now (0 = resting). `running`: its window is up, the launch bounce ends
/// with the hop it is in.
unsafe fn hop(key: isize, running: bool, attention: bool) -> f32 {
    const PERIOD: f32 = 420.0;
    let now = now_ms();
    if attention {
        BOUNCE.with_borrow_mut(|m| {
            m.entry(key).or_insert((now, true));
        });
    }
    let Some((t0, att)) = BOUNCE.with_borrow(|m| m.get(&key).copied()) else { return 0.0 };
    let t = now.saturating_sub(t0) as f32;
    let n = (t / PERIOD).floor();
    // a launch hops until the window shows (12 s at most); attention hops three times and rests, again while it flashes
    let over = if att { !attention && n >= 1.0 || n >= 3.0 } else { running && n >= 1.0 || t > 12_000.0 };
    if over {
        BOUNCE.with_borrow_mut(|m| m.remove(&key));
        if att && attention {
            // still flashing: a pause, then three more hops
            BOUNCE.with_borrow_mut(|m| m.insert(key, (now + 1600, true)));
        }
        return 0.0;
    }
    if t < 0.0 || now < t0 {
        return 0.0;
    }
    BUSY.set(true);
    let p = (t % PERIOD) / PERIOD;
    (std::f32::consts::PI * p).sin() * if att { 0.7 } else { 1.0 }
}

/// GDI+ bitmap of an icon with its alpha (GdipCreateBitmapFromHICON drops it), cached by handle.
unsafe fn bitmap_of(ic: HICON) -> *mut GpBitmap {
    if ic.is_null() {
        return null_mut();
    }
    if let Some(b) = BMPS.with_borrow(|m| m.get(&(ic as isize)).map(|b| b.0)) {
        return b as *mut GpBitmap;
    }
    let mut ii: ICONINFO = zeroed();
    if GetIconInfo(ic, &mut ii) == 0 {
        return null_mut();
    }
    let mut bm: BITMAP = zeroed();
    let src = if ii.hbmColor.is_null() { ii.hbmMask } else { ii.hbmColor };
    GetObjectW(src, size_of::<BITMAP>() as i32, &mut bm as *mut _ as _);
    let (w, h) = (bm.bmWidth, if ii.hbmColor.is_null() { bm.bmHeight / 2 } else { bm.bmHeight });
    let mut out = null_mut();
    if w > 0 && h > 0 && !ii.hbmColor.is_null() {
        let mut bi: BITMAPINFO = zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: 0, ..zeroed() };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(null_mut());
        GetDIBits(dc, ii.hbmColor, 0, h as u32, px.as_mut_ptr() as _, &mut bi, DIB_RGB_COLORS);
        if !px.chunks(4).any(|p| p[3] != 0) {
            // an old icon without alpha: the mask says what is transparent
            let mut m = vec![0u8; (w * h * 4) as usize];
            GetDIBits(dc, ii.hbmMask, 0, h as u32, m.as_mut_ptr() as _, &mut bi, DIB_RGB_COLORS);
            for (p, q) in px.chunks_mut(4).zip(m.chunks(4)) {
                p[3] = if q[0] == 0 { 255 } else { 0 };
            }
        }
        ReleaseDC(null_mut(), dc);
        let mut b: *mut GpBitmap = null_mut();
        if GdipCreateBitmapFromScan0(w, h, w * 4, PIXEL_FORMAT_32BPP_ARGB, px.as_mut_ptr(), &mut b) == 0 && !b.is_null() {
            BMPS.with_borrow_mut(|m| {
                if m.len() > 400 {
                    forget_icons_in(m);
                }
                m.insert(ic as isize, (b as usize, px));
            });
            out = b;
        }
    }
    if !ii.hbmColor.is_null() {
        DeleteObject(ii.hbmColor);
    }
    if !ii.hbmMask.is_null() {
        DeleteObject(ii.hbmMask);
    }
    out
}

unsafe fn forget_icons_in(m: &mut HashMap<isize, (usize, Vec<u8>)>) {
    for (b, _) in m.values() {
        GdipDisposeImage(*b as *mut GpImage);
    }
    m.clear();
}

/// Drops the cached bitmaps (the icons were loaded again: their handles may be reused).
pub(crate) unsafe fn forget_icons() {
    BMPS.with_borrow_mut(|m| forget_icons_in(m));
}

/// A GDI+ canvas over `dc`, smoothing on.
unsafe fn canvas(dc: HDC) -> *mut GpGraphics {
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 {
        return null_mut();
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
    g
}

/// Draws `ic` at (x, y) `s` px wide, smoothly scaled; `dark` 0..1 dims it (pressed). Falls back to DrawIconEx.
pub(crate) unsafe fn draw_icon(dc: HDC, ic: HICON, x: f32, y: f32, s: f32, dark: f32) {
    let b = bitmap_of(ic);
    let g = if b.is_null() { null_mut() } else { canvas(dc) };
    if g.is_null() {
        DrawIconEx(dc, x as i32, y as i32, ic, s as i32, s as i32, 0, null_mut(), DI_NORMAL);
        return;
    }
    let (mut bw, mut bh) = (0u32, 0u32);
    windows_sys::Win32::Graphics::GdiPlus::GdipGetImageWidth(b as *mut GpImage, &mut bw);
    windows_sys::Win32::Graphics::GdiPlus::GdipGetImageHeight(b as *mut GpImage, &mut bh);
    if (s - bw as f32).abs() < 0.5 {
        // drawn at its own size: nothing to resample
        GdipSetInterpolationMode(g, windows_sys::Win32::Graphics::GdiPlus::InterpolationModeNearestNeighbor);
    }
    let mut attrs: *mut GpImageAttributes = null_mut();
    if dark > 0.01 {
        let k = 1.0 - 0.45 * dark.min(1.0);
        let mut m: ColorMatrix = zeroed();
        m.m[0 * 5 + 0] = k;
        m.m[1 * 5 + 1] = k;
        m.m[2 * 5 + 2] = k;
        m.m[3 * 5 + 3] = 1.0;
        m.m[4 * 5 + 4] = 1.0;
        GdipCreateImageAttributes(&mut attrs);
        GdipSetImageAttributesColorMatrix(attrs, ColorAdjustTypeDefault, 1, &m, null(), ColorMatrixFlagsDefault);
    }
    GdipDrawImageRectRect(g, b as *mut GpImage, x, y, s, s, 0.0, 0.0, bw as f32, bh as f32, UnitPixel, attrs, 0, null_mut());
    if !attrs.is_null() {
        GdipDisposeImageAttributes(attrs);
    }
    GdipDeleteGraphics(g);
}

/// A rounded rectangle path (`rad` = corner radius) in `g`.
unsafe fn round_path(x: f32, y: f32, w: f32, h: f32, rad: f32) -> *mut GpPath {
    let d = (2.0 * rad).min(w).min(h).max(0.5);
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    path
}

fn argb(c: u32, a: f32) -> u32 {
    ((a.clamp(0.0, 1.0) * 255.0).round() as u32) << 24 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255)
}

/// A hairline on glass (dividers, separators in panels): solid, a step off the glass.
pub(crate) fn hair() -> u32 {
    if style().light() { rgb(198, 201, 208) } else { rgb(72, 72, 78) }
}

unsafe fn fill_round(dc: HDC, x: f32, y: f32, w: f32, h: f32, rad: f32, c: u32, a: f32) {
    if a <= 0.004 || w <= 0.0 || h <= 0.0 || liquid::fill(dc, x, y, w, h, rad, c, a) {
        return;
    }
    let g = canvas(dc);
    if g.is_null() {
        return;
    }
    let path = round_path(x, y, w, h, rad);
    let mut br: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(argb(c, a), &mut br);
    GdipFillPath(g, br as *mut GpBrush, path);
    GdipDeleteBrush(br as *mut GpBrush);
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

/// A soft rounded wash over the glass (hover, the app in front, the open panel's item) of strength `a`: a veil of
/// white on dark glass, of black on light glass.
pub(crate) unsafe fn wash(dc: HDC, r: RECT, a: f32, rad: i32) {
    let (c, a) = if style().light() { (rgb(20, 24, 34), a * 0.62) } else { (rgb(255, 255, 255), a) };
    fill_round(dc, r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, rad as f32, c, a);
}

/// A field on the glass (the search pill): lighter than the glass around it.
pub(crate) unsafe fn field(dc: HDC, r: RECT, lit: f32, rad: i32) {
    let a = if style().light() { 0.5 + 0.3 * lit } else { 0.09 + 0.08 * lit };
    fill_round(dc, r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, rad as f32, rgb(255, 255, 255), a);
}

/// Start: four rounded squares in the text colour.
unsafe fn start_mark(dc: HDC, cx: f32, cy: f32, s: f32, c: u32, a: f32) {
    let gap = (s * 0.1).round().max(1.0);
    let q = ((s - gap) / 2.0).round();
    let (x, y) = ((cx - q - gap / 2.0).round(), (cy - q - gap / 2.0).round());
    for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        fill_round(dc, x + i as f32 * (q + gap), y + j as f32 * (q + gap), q, q, q * 0.22, c, a);
    }
}

/// Task View: a window with another behind it, in outline.
unsafe fn windows_mark(dc: HDC, cx: f32, cy: f32, s: f32, c: u32, a: f32) {
    let g = canvas(dc);
    if g.is_null() {
        return;
    }
    let mut pen: *mut GpPen = null_mut();
    let t = (s * 0.1).max(1.0);
    GdipCreatePen1(argb(c, a), t, UnitPixel, &mut pen);
    let (w, h, off) = (s * 0.72, s * 0.6, s * 0.26);
    let (x, y) = (cx - s / 2.0, cy - (h + off) / 2.0);
    // the one behind: only what shows past the front one (its top and right edges)
    let back = round_path(x + off, y, w, h, s * 0.14);
    windows_sys::Win32::Graphics::GdiPlus::GdipSetClipRectI(g, (x + w + t).floor() as i32, (y - t) as i32, s as i32, (h + off) as i32, windows_sys::Win32::Graphics::GdiPlus::CombineModeReplace);
    windows_sys::Win32::Graphics::GdiPlus::GdipDrawPath(g, pen, back);
    windows_sys::Win32::Graphics::GdiPlus::GdipSetClipRectI(g, x as i32, (y - t) as i32, (s + t) as i32, (off - t * 0.5).ceil() as i32, windows_sys::Win32::Graphics::GdiPlus::CombineModeReplace);
    windows_sys::Win32::Graphics::GdiPlus::GdipDrawPath(g, pen, back);
    windows_sys::Win32::Graphics::GdiPlus::GdipResetClip(g);
    GdipDeletePath(back);
    let front = round_path(x, y + off, w, h, s * 0.14);
    windows_sys::Win32::Graphics::GdiPlus::GdipDrawPath(g, pen, front);
    GdipDeletePath(front);
    GdipDeletePen(pen);
    GdipDeleteGraphics(g);
}

/// A magnifier, drawn (the icon font is sized by the icon setting, a drawn one stays crisp at any size).
unsafe fn magnifier(dc: HDC, cx: f32, cy: f32, s: f32, c: u32, a: f32) {
    let g = canvas(dc);
    if g.is_null() {
        return;
    }
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(argb(c, a), (s * 0.13).max(1.0), UnitPixel, &mut pen);
    let d = s * 0.68;
    let (x, y) = (cx - s / 2.0, cy - s / 2.0);
    windows_sys::Win32::Graphics::GdiPlus::GdipDrawEllipse(g, pen, x, y, d, d);
    GdipDrawLine(g, pen, x + d * 0.86, y + d * 0.86, x + s, y + s);
    GdipDeletePen(pen);
    GdipDeleteGraphics(g);
}

/// An upright hairline (a divider).
unsafe fn divider(dc: HDC, x: i32, h: i32) {
    fill_round(dc, x as f32, sc(13) as f32, sc(1).max(1) as f32, (h - sc(26)) as f32, 0.0, pal().text, 0.2);
}

/// The product name of an exe ("Google Chrome"), else its file name; cached.
pub(crate) unsafe fn app_name(exe: &str) -> String {
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    if let Some(n) = NAMES.with_borrow(|m| m.get(exe).cloned()) {
        return n;
    }
    let stem = || std::path::Path::new(exe).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let w = wide(exe);
    let size = GetFileVersionInfoSizeW(w.as_ptr(), null_mut());
    let mut name = String::new();
    if size > 0 {
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(w.as_ptr(), 0, size, buf.as_mut_ptr() as _) != 0 {
            // the first language / code page the file lists
            let (mut p, mut n) = (null_mut(), 0u32);
            if VerQueryValueW(buf.as_ptr() as _, wide(r"\VarFileInfo\Translation").as_ptr(), &mut p, &mut n) != 0 && n >= 4 {
                let (lang, cp) = (*(p as *const u16), *(p as *const u16).add(1));
                for key in ["FileDescription", "ProductName"] {
                    let q = wide(&format!(r"\StringFileInfo\{lang:04x}{cp:04x}\{key}"));
                    let (mut v, mut vn) = (null_mut(), 0u32);
                    if VerQueryValueW(buf.as_ptr() as _, q.as_ptr(), &mut v, &mut vn) != 0 && vn > 1 {
                        let s = String::from_utf16_lossy(std::slice::from_raw_parts(v as *const u16, vn as usize - 1)).trim().to_string();
                        if !s.is_empty() && s.len() < 48 {
                            name = s;
                            break;
                        }
                    }
                }
            }
        }
    }
    if name.is_empty() {
        name = stem();
    }
    NAMES.with_borrow_mut(|m| m.insert(exe.to_string(), name.clone()));
    name
}

/// What people call the app: its name in the Start menu (a store app's by its app id, any other by the exe its
/// shortcut starts), else what the exe says of itself. "" when nothing is known. `w` is a window of it, if one is open;
/// `pin_id` the app id its pin carries, if it is pinned.
pub(crate) unsafe fn real_name(exe: &str, w: HWND, pin_id: &str) -> String {
    thread_local! { static IDS: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new()); } // store app ids, by exe
    let low = exe.to_lowercase();
    let mut id = pin_id.to_lowercase();
    if id.is_empty() && !w.is_null() {
        if is_host(exe) {
            id = win_aumid(w); // a store app in Windows' frame window: the window carries the id
        } else if low.contains("\\windowsapps\\") {
            id = IDS.with_borrow(|m| m.get(&low).cloned()).unwrap_or_else(|| {
                let mut pid = 0;
                GetWindowThreadProcessId(w, &mut pid);
                let id = proc_aumid(pid).to_lowercase();
                IDS.with_borrow_mut(|m| m.insert(low.clone(), id.clone()));
                id
            });
        }
    }
    let found = fly::APP_NAMES.lock().unwrap().as_ref().and_then(|(exes, ids)| ids.get(&id).filter(|_| !id.is_empty()).or_else(|| exes.get(&low)).cloned());
    match found {
        Some(n) => n,
        None if low.is_empty() || is_host(exe) => String::new(),
        None if low.ends_with("\\explorer.exe") => t!("Проводник", "File Explorer", ja: "エクスプローラー", pt: "Explorador de Arquivos", zh: "文件资源管理器").into(),
        None => app_name(exe),
    }
}

/// Dock button `i`'s app: (exe path, a window of it or null, its pin's app id, its pin's file name).
unsafe fn button_app(i: usize) -> Option<(String, HWND, String, String)> {
    BTNS.with_borrow(|b| {
        let b = b.get(i)?;
        PINS.with_borrow(|pins| {
            let pin = b.pin.and_then(|p| pins.get(p));
            let w = b.wins.first().copied().unwrap_or(null_mut());
            let exe = if w.is_null() { pin.map(|p| p.target.clone()).unwrap_or_default() } else { exe_of(w) };
            let stem = pin.map(|p| std::path::Path::new(&wstr_of(&p.lnk)).file_stem().unwrap_or_default().to_string_lossy().into_owned()).unwrap_or_default();
            Some((exe, w, pin.map(|p| p.aumid.clone()).unwrap_or_default(), stem))
        })
    })
}

/// The name label of dock button `i`: the app's name (not a window title, as on a Mac).
pub(crate) unsafe fn label(i: i32) -> String {
    if i == 0 {
        return t!("Пуск", "Start", ja: "スタート", pt: "Iniciar", zh: "开始").into();
    }
    let Some((exe, w, pin_id, stem)) = button_app(i as usize) else { return String::new() };
    let name = real_name(&exe, w, &pin_id);
    if !name.is_empty() {
        name
    } else if !stem.is_empty() {
        stem
    } else if !w.is_null() {
        win_title(w)
    } else {
        String::new()
    }
}

/// The time and the date on one line.
pub(crate) unsafe fn clock_line() -> String {
    let mut t: SYSTEMTIME = zeroed();
    GetLocalTime(&mut t);
    let mut b = [0u16; 40];
    let n = GetDateFormatW(0x0400, 0, &t, wide("ddd d").as_ptr(), b.as_mut_ptr(), 40).max(1) as usize - 1;
    format!("{}  \u{2022}  {}", clock_texts().0, String::from_utf16_lossy(&b[..n]))
}

/// Paints the bar over its glass.
pub(crate) unsafe fn paint(dc: HDC, cr: RECT, fonts: [HFONT; 4]) {
    let [f_txt, f_small, f_glyph, _] = fonts;
    let h = cr.bottom;
    let _l = liquid::Span::new("    layout");
    let l = layout(cr.right);
    drop(_l);
    let fg = GetForegroundWindow();
    let hot = HOT.get();
    let ink = pal().text;
    let rest = icon_rest();
    let mid = h / 2;
    let n = primary_n() as i32;
    let tile = |x: i32, w: i32| RECT { left: x + sc(4), top: sc(3), right: x + w - sc(4), bottom: h - sc(3) };
    let lit = |k: i32, on: bool| hv(k, on) * 0.1 + press_t(k) * 0.07;

    // Start
    wash(dc, tile(l.start_x, l.bw), lit(0, hot == 0 || fly::is_open(fly::Kind::Start)), sc(9));
    start_mark(dc, l.start_x as f32 + l.bw as f32 / 2.0, mid as f32, (rest * 0.56).round(), ink, 0.9 - 0.3 * press_t(0));

    // search: a pill, or just the magnifier
    let (sx, sw, pill) = search();
    if sw > 0 && !pill {
        wash(dc, tile(sx - sc(2), sw + sc(4)), lit(SEARCH, hot == SEARCH), sc(9));
        magnifier(dc, (sx + sw / 2) as f32, mid as f32, sc(16) as f32, ink, 0.9 - 0.3 * press_t(SEARCH));
    }
    // Task View: two windows, one behind the other
    let (tx, tw) = taskview();
    if tw > 0 {
        wash(dc, tile(tx - sc(2), tw + sc(4)), lit(TASKVIEW, hot == TASKVIEW || IsWindowVisible(SWWND.get()) != 0), sc(9));
        windows_mark(dc, (tx + tw / 2) as f32, mid as f32, sc(18) as f32, ink, 0.9 - 0.3 * press_t(TASKVIEW));
    }
    if sw > 0 && pill {
        let r = RECT { left: sx, top: sc(6), right: sx + sw, bottom: h - sc(6) };
        field(dc, r, hv(SEARCH, hot == SEARCH) + press_t(SEARCH), (r.bottom - r.top) / 2);
        magnifier(dc, (r.left + sc(19)) as f32, mid as f32, sc(13) as f32, ink, 0.6);
        SelectObject(dc, f_txt);
        text(dc, t!("Поиск", "Search", ja: "検索", pt: "Pesquisar", zh: "搜索"), RECT { left: r.left + sc(34), right: r.right - sc(10), ..r }, pal().dim, DT_LEFT);
    }
    if n > 1 {
        divider(dc, apps_x0() - divider_room() / 2, h);
    }
    let _a = liquid::Span::new("    apps");

    // the apps: a tile behind the one in front, a short line under each running one
    BTNS.with_borrow(|btns| {
        for (i, b) in btns.iter().take(PRIMARY_N.get()).enumerate().skip(1) {
            let k = i as i32;
            let x = l.btn_pos(k);
            let cx = x as f32 + l.bw as f32 / 2.0;
            let act = b.wins.contains(&fg);
            let tp = press_t(k);
            let key = b.pin.map(|p| -(p as isize) - 1).or_else(|| b.wins.first().map(|&w| w as isize)).unwrap_or(0);
            let att = !act && FLASH.with_borrow(|f| b.wins.iter().any(|w| f.contains(w)));
            wash(dc, tile(x, l.bw), if act { 0.13 } else { 0.0 } + lit(k, hot == k), sc(9));
            let s = (rest * (0.7 + 0.3 * appear(key))).round();
            let lift = hop(key, !b.wins.is_empty(), att) * sc(4) as f32;
            let ic = match b.pin {
                Some(p) => PINS.with_borrow(|pins| pins.get(p).map_or(null_mut(), |p| p.icon)),
                None => b.icon,
            };
            let ic = if ic.is_null() { b.wins.first().map_or(ic, |&w| icon_of(w)) } else { ic };
            if !ic.is_null() {
                draw_icon(dc, ic, (cx - s / 2.0).round(), ((h as f32 - s) / 2.0 - sc(1) as f32 - lift).round(), s, tp);
            }
            if !b.wins.is_empty() && i18n::style::glass_cfg().dots {
                let min = b.wins.iter().all(|&w| IsIconic(w) != 0);
                let w = if act { sc(14) } else { sc(5) } as f32;
                let t = (sc(4) as f32 * 0.5).max(2.0);
                let (c, a) = if att { (pal().accent, 1.0) } else { (ink, if act { 0.78 } else if min { 0.3 } else { 0.46 }) };
                fill_round(dc, cx - w / 2.0, h as f32 - sc(5) as f32 * 0.5 - t, w, t, t / 2.0, c, a);
            }
        }
    });
    divider(dc, apps_end(n) + divider_room() / 2, h);

    drop(_a);
    let _r = liquid::Span::new("    right");
    // the right group: the same pieces as the other styles, soft washes for hover
    let (top, bot) = (sc(6), h - sc(6));
    let cell = |x: i32, w: i32| RECT { left: x, top, right: x + w, bottom: bot };
    let open_tf = IsWindowVisible(TRAYFLY.get()) != 0;
    wash(dc, cell(l.apps.0, sc(24)), lit(TAPP, hot == TAPP || open_tf), sc(8));
    let turn = ease(hv(TF_KEY, open_tf));
    let cc = cell(l.apps.0, sc(24));
    chevron(dc, (cc.left + cc.right) / 2, mid, icon_sc(5), 180.0 + 180.0 * turn, mix(ink, pal().accent, turn));
    let bar = bar_idx();
    TAPPS.with_borrow(|t| {
        for (k, &ix) in bar.iter().enumerate() {
            let (i, ti) = (k + 1, &t[ix]);
            let x = l.apps.0 + i as i32 * sc(24);
            wash(dc, cell(x, sc(24)), lit(TAPP + i as i32, hot == TAPP + i as i32), sc(8));
            if !ti.icon.is_null() {
                let size = icon_sc(16);
                DrawIconEx(dc, x + (sc(24) - size) / 2, mid - size / 2, ti.icon, size, size, 0, null_mut(), DI_NORMAL);
            }
        }
    });
    SelectObject(dc, f_txt);
    widgets::paint(dc, l.wid.0, top, bot);
    paint_power(dc, &l, hot, f_glyph, |s, len| RECT { left: s, top, right: s + len, bottom: bot });
    let tb = RECT { left: l.sys.0, top, right: l.sys.1, bottom: bot };
    wash(dc, cell(tb.left, sc(SYS_LANG)), lit(LANG, hot == LANG), sc(8));
    let grp = RECT { left: tb.left + sc(SYS_LANG + 2), top, right: tb.right, bottom: bot };
    let tg = hv(SYS_GRP, matches!(hot, WIFI_I | VOL_I | BAT_I) || fly::is_open(fly::Kind::Quick));
    wash(dc, grp, tg * 0.1 + press_t(WIFI_I).max(press_t(VOL_I)).max(press_t(BAT_I)) * 0.07, sc(8));
    let x = tb.left + sc(SYS_LANG);
    SelectObject(dc, f_small);
    text(dc, &lang_name(), cell(tb.left, sc(SYS_LANG)), mix(ink, pal().dim, 0.3), DT_CENTER);
    net_icon(dc, x + sc(SYS_WIFI) / 2, mid, icon_sc(16), f_glyph);
    SelectObject(dc, f_glyph);
    let (vol, muted) = VOL.get();
    let vg = if muted || vol == 0 { "\u{E74F}" } else if vol < 34 { "\u{E993}" } else if vol < 67 { "\u{E994}" } else { "\u{E995}" };
    let xv = x + sc(SYS_WIFI);
    text(dc, vg, cell(xv, sc(SYS_VOL)), if muted { BAD } else { ink }, DT_CENTER);
    let (pct, ac) = BAT.get();
    if pct >= 0 {
        // the battery: a rounded outline, the charge as a fill, the percentage beside it
        let x = xv + sc(SYS_VOL) + sc(2);
        let (bw, bh) = (icon_sc(SYS_BAT_W), icon_sc(11));
        let by = mid - bh / 2;
        let g = canvas(dc);
        if !g.is_null() {
            let mut pen: *mut GpPen = null_mut();
            GdipCreatePen1(argb(ink, 0.55), sc(1) as f32, UnitPixel, &mut pen);
            let o = round_path(x as f32 + 0.5, by as f32 + 0.5, bw as f32 - 1.0, bh as f32 - 1.0, sc(3) as f32);
            windows_sys::Win32::Graphics::GdiPlus::GdipDrawPath(g, pen, o);
            GdipDeletePen(pen);
            GdipDeletePath(o);
            let col = if ac { GOOD } else if pct <= 15 { BAD } else { ink };
            let fw = ((bw - sc(4)) as f32 * pct as f32 / 100.0).max(sc(2) as f32);
            let f = round_path(x as f32 + sc(2) as f32, by as f32 + sc(2) as f32, fw, (bh - sc(4)) as f32, sc(1) as f32 + 0.5);
            let mut br: *mut GpSolidFill = null_mut();
            GdipCreateSolidFill(argb(col, 1.0), &mut br);
            GdipFillPath(g, br as *mut GpBrush, f);
            GdipDeletePath(f);
            let nub = round_path((x + bw) as f32 + sc(1) as f32 * 0.5, (by + bh / 2) as f32 - sc(2) as f32, sc(2) as f32, sc(4) as f32, sc(1) as f32);
            windows_sys::Win32::Graphics::GdiPlus::GdipSetSolidFillColor(br, argb(ink, 0.55));
            GdipFillPath(g, br as *mut GpBrush, nub);
            GdipDeletePath(nub);
            GdipDeleteBrush(br as *mut GpBrush);
            GdipDeleteGraphics(g);
        }
        SelectObject(dc, f_small);
        text(dc, &format!("{pct}%"), cell(x + bw + sc(7), sc(SYS_BAT_PCT)), ink, DT_LEFT);
    }
    // the bell: lit in the accent with their number when notifications wait
    let bw = bell_w();
    if bw > 0 {
        let b = cell(bell_x(&l), bw);
        let count = NOTES.get();
        wash(dc, b, lit(BELL, hot == BELL), sc(8));
        SelectObject(dc, f_glyph);
        let gl = RECT { right: if count > 0 { b.left + sc(30) } else { b.right }, ..b };
        text(dc, if count > 0 { "\u{EA8F}" } else { "\u{EA8F}" }, gl, if count > 0 { ink } else { mix(ink, pal().dim, 0.5) }, DT_CENTER);
        if count > 0 {
            // the number in a small accent capsule
            let s = if count > 9 { "9+".to_string() } else { count.to_string() };
            let (pw, ph) = (sc(if count > 9 { 20 } else { 16 }) as f32, sc(16) as f32);
            let px = (b.left + sc(27)) as f32;
            fill_round(dc, px, mid as f32 - ph / 2.0, pw, ph, ph / 2.0, pal().accent, 1.0);
            SelectObject(dc, f_small);
            text(dc, &s, RECT { left: px as i32, top: b.top, right: (px + pw) as i32, bottom: b.bottom }, rgb(255, 255, 255), DT_CENTER);
        }
    }
    // the clock: the time and the date on one line
    let cb = cell(l.clock.0, l.clock.1 - l.clock.0);
    wash(dc, cb, lit(CLOCK, hot == CLOCK || fly::is_open(fly::Kind::Cal)), sc(8));
    SelectObject(dc, f_txt);
    text(dc, &clock_line(), cb, ink, DT_CENTER);
}

/// The bar's corner radius for a bar `h` px tall (the roundness setting: nearly square .. capsule).
pub(crate) fn radius(h: i32) -> i32 {
    if !crate::mac_dock() {
        return 0;
    }
    let k = i18n::style::glass_cfg().round as f32 / 100.0;
    ((h as f32 / 2.0) * (0.12 + 0.88 * k)) as i32
}

/// A 32-bit top-down DIB section (a glass window's back buffer), and its pixels.
pub(crate) unsafe fn dib(wdc: HDC, w: i32, h: i32) -> (HBITMAP, *mut u32) {
    let mut bi: BITMAPINFO = zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w.max(1), biHeight: -h.max(1), biPlanes: 1, biBitCount: 32, biCompression: 0, ..zeroed() };
    let mut bits = null_mut();
    let bmp = CreateDIBSection(wdc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    (bmp, bits as *mut u32)
}
