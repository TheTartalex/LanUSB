//! L'icona della finestra sulla barra di Windows. Edge e Chrome alle finestre
//! dell'interfaccia danno quella piccola della pagina (16 punti per la scala
//! dello schermo) e Windows la ingrandisce: sgranata. Qui si mette quella vera,
//! nella misura giusta, e la si rimette se il browser la cambia.

/// Le finestre dell'interfaccia: titolo esatto (una scheda del browser ha in
/// coda il nome del browser) e classe di Chromium.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_ours(class: &str, title: &str) -> bool {
    class.starts_with("Chrome_WidgetWin_") && title == "LanUSB"
}

/// Le finestrelle delle stampanti: «LanUSB» più tanti segni che non si vedono
/// quanto è il loro numero (il nome della stampante sta già dentro la
/// finestra). Zero: non è una finestrella.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn mini_no(title: &str) -> usize {
    title.strip_prefix("LanUSB").filter(|r| r.chars().all(|c| c == '\u{2060}')).map_or(0, |r| r.chars().count())
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
fn first() -> usize {
    1
}

/// La pagina della finestrella come la vede il browser: la finestra intera, la
/// parte della pagina (misure della pagina) e quanti punti veri fa ognuna.
#[derive(serde::Deserialize, Clone, Copy)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub struct Page {
    outer: [f64; 2],
    inner: [f64; 2],
    scale: f64,
    /// Il numero della finestrella.
    #[serde(default = "first")]
    n: usize,
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
impl Page {
    /// Dove sta la pagina nella finestra (sinistra, sopra, destra, sotto): sotto
    /// la barra del browser, con i bordi uguali ai lati e in basso.
    fn rect(&self) -> Option<[i32; 4]> {
        let ([w, h], [iw, ih], k) = (self.outer, self.inner, self.scale);
        let side = (w - iw) / 2.0;
        let fits = iw >= 100.0 && ih >= 60.0 && (0.0..40.0).contains(&side) && (0.0..160.0).contains(&(h - ih - side)) && (0.25..=8.0).contains(&k);
        fits.then(|| [side * k, (h - ih - side) * k, (side + iw) * k, (h - side) * k].map(|x| x.round() as i32))
    }
}

/// Toglie alla finestrella la barra del browser, col suo menu: resta solo la
/// pagina, che ne disegna una sua. Falso se qui non si può.
pub fn bare_mini(page: Page) -> bool {
    #[cfg(windows)]
    return win::bare_mini(page);
    #[cfg(target_os = "linux")]
    return x11::bare_mini(page).unwrap_or(false);
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = page;
        false
    }
}

/// La finestrella segue il mouse finché il pulsante è premuto.
pub fn drag_mini(n: usize) {
    #[cfg(windows)]
    win::drag_mini(n);
    #[cfg(target_os = "linux")]
    let _ = x11::drag_mini(n);
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = n;
}

/// La finestrella, appena compare, resta sopra a tutte le altre finestre.
/// Il browser non lo permette a una pagina: lo si chiede al sistema.
pub fn keep_mini_above(n: usize) {
    #[cfg(any(windows, target_os = "linux"))]
    for _ in 0..100 {
        #[cfg(windows)]
        let done = win::mini_above(n);
        #[cfg(target_os = "linux")]
        let done = x11::mini_above(n).unwrap_or(false);
        if done {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = n;
}

/// La finestra grande davanti alle altre, anche se era ridotta a icona. Falso
/// se non si trova o se qui non si può (Wayland).
pub fn to_front() -> bool {
    #[cfg(windows)]
    return win::to_front();
    #[cfg(target_os = "linux")]
    return x11::to_front().unwrap_or(false);
    #[cfg(target_os = "macos")]
    return mac_front().unwrap_or(false);
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    false
}

/// La finestra grande ridotta a icona: il lavoro è in coda, non serve più.
/// Falso se non si trova o se qui non si può.
pub fn minimize() -> bool {
    #[cfg(windows)]
    return win::minimize();
    #[cfg(target_os = "linux")]
    return x11::minimize().unwrap_or(false);
    #[cfg(target_os = "macos")]
    return mac_app().is_some_and(|a| a.hide());
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    false
}

#[cfg(target_os = "macos")]
fn mac_front() -> Option<bool> {
    Some(mac_app()?.activateWithOptions(objc2_app_kit::NSApplicationActivationOptions::ActivateAllWindows))
}

/// Il browser delle finestre di LanUSB ha una cartella tutta sua: lo si
/// riconosce da quella, e il Mac lo porta davanti con le sue finestre.
#[cfg(target_os = "macos")]
fn mac_app() -> Option<objc2::rc::Retained<objc2_app_kit::NSRunningApplication>> {
    let o = std::process::Command::new("pgrep").args(["-o", "-f", &format!("user-data-dir={}", crate::gui::window_profile().display())]).output().ok()?;
    let pid = lanusb_core::text::decode(&o.stdout).trim().parse().ok()?;
    objc2_app_kit::NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
}

/// Desktop X11 (e finestre X11 dentro Wayland): lo si chiede al gestore delle
/// finestre, come fanno le barre delle applicazioni.
#[cfg(target_os = "linux")]
mod x11 {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt, EventMask};
    use x11rb::wrapper::ConnectionExt as _;

    pub fn to_front() -> Option<bool> {
        // «2»: lo chiede l'utente, non il programma di sua iniziativa.
        ask(|t| t == "LanUSB", "_NET_ACTIVE_WINDOW", |_| Some([2, 0, 0, 0, 0]))
    }

    pub fn minimize() -> Option<bool> {
        // «3»: ridotta a icona (ICCCM, IconicState).
        ask(|t| t == "LanUSB", "WM_CHANGE_STATE", |_| Some([3, 0, 0, 0, 0]))
    }

    pub fn mini_above(n: usize) -> Option<bool> {
        // «1»: aggiungi lo stato «sopra».
        ask(|t| super::mini_no(t) == n, "_NET_WM_STATE", |atom| Some([1, atom("_NET_WM_STATE_ABOVE")?, 0, 2, 0]))
    }

    /// L'ultima finestra aperta con quel titolo.
    fn find(c: &impl Connection, root: u32, is: impl Fn(&str) -> bool) -> Option<Option<u32>> {
        let atom = |n: &str| Some(c.intern_atom(false, n.as_bytes()).ok()?.reply().ok()?.atom);
        let (list, name) = (atom("_NET_CLIENT_LIST")?, atom("_NET_WM_NAME")?);
        let windows = c.get_property(false, root, list, AtomEnum::WINDOW, 0, 4096).ok()?.reply().ok()?;
        // L'ultima aperta è in fondo.
        let all: Vec<u32> = windows.value32()?.collect();
        Some(all.into_iter().rev().find(|w| {
            let title = c.get_property(false, *w, name, AtomEnum::ANY, 0, 256).ok().and_then(|x| x.reply().ok());
            title.is_some_and(|t| is(&String::from_utf8_lossy(&t.value)))
        }))
    }

    pub fn bare_mini(page: super::Page) -> Option<bool> {
        use x11rb::protocol::{shape::{self, ConnectionExt as _}, xproto::{ClipOrdering, PropMode, Rectangle}};
        let [l, t, r, b] = page.rect()?;
        let (c, screen) = x11rb::connect(None).ok()?;
        let Some(w) = find(&c, c.setup().roots.get(screen)?.root, |t| super::mini_no(t) == page.n)? else { return Some(false) };
        // Anche la cornice del gestore delle finestre («decorations» zero).
        let hints = c.intern_atom(false, b"_MOTIF_WM_HINTS").ok()?.reply().ok()?.atom;
        let now = c.get_property(false, w, hints, AtomEnum::ANY, 0, 5).ok()?.reply().ok()?.value32().map(|v| v.collect::<Vec<_>>()).unwrap_or_default();
        if now != [2, 0, 0, 0, 0] {
            c.change_property32(PropMode::REPLACE, w, hints, hints, &[2, 0, 0, 0, 0]).ok()?.check().ok()?;
        }
        let all = Rectangle { x: l as i16, y: t as i16, width: (r - l) as u16, height: (b - t) as u16 };
        for kind in [shape::SK::BOUNDING, shape::SK::INPUT] {
            c.shape_rectangles(shape::SO::SET, kind, ClipOrdering::UNSORTED, w, 0, 0, &[all]).ok()?.check().ok()?;
        }
        Some(true)
    }

    pub fn drag_mini(n: usize) -> Option<()> {
        use x11rb::protocol::xproto::{ConfigureWindowAux, KeyButMask};
        let (c, screen) = x11rb::connect(None).ok()?;
        let root = c.setup().roots.get(screen)?.root;
        let w = find(&c, root, |t| super::mini_no(t) == n)??;
        let at = c.translate_coordinates(w, root, 0, 0).ok()?.reply().ok()?;
        let from = c.query_pointer(root).ok()?.reply().ok()?;
        let (dx, dy) = (i32::from(at.dst_x) - i32::from(from.root_x), i32::from(at.dst_y) - i32::from(from.root_y));
        let mut was = (from.root_x, from.root_y);
        let end = std::time::Instant::now() + super::DRAG;
        while std::time::Instant::now() < end {
            let p = c.query_pointer(root).ok()?.reply().ok()?;
            if !p.mask.contains(KeyButMask::BUTTON1) {
                break;
            }
            if (p.root_x, p.root_y) != was {
                was = (p.root_x, p.root_y);
                c.configure_window(w, &ConfigureWindowAux::new().x(i32::from(p.root_x) + dx).y(i32::from(p.root_y) + dy)).ok()?.check().ok()?;
            }
            std::thread::sleep(super::STEP);
        }
        Some(())
    }

    type Atoms<'a> = &'a dyn Fn(&str) -> Option<u32>;

    /// Manda una richiesta al gestore delle finestre per l'ultima finestra
    /// aperta con quel titolo.
    fn ask(is: impl Fn(&str) -> bool, what: &str, data: fn(Atoms) -> Option<[u32; 5]>) -> Option<bool> {
        let (c, screen) = x11rb::connect(None).ok()?;
        let root = c.setup().roots.get(screen)?.root;
        let atom = |n: &str| Some(c.intern_atom(false, n.as_bytes()).ok()?.reply().ok()?.atom);
        let kind = atom(what)?;
        let Some(w) = find(&c, root, is)? else { return Some(false) };
        let ask = ClientMessageEvent::new(32, w, kind, data(&atom)?);
        c.send_event(false, root, EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT, ask).ok()?.check().ok()?;
        Some(true)
    }
}

/// Quanto può durare uno spostamento, e ogni quanto si guarda il mouse.
#[cfg(any(windows, target_os = "linux"))]
const DRAG: std::time::Duration = std::time::Duration::from_secs(60);
#[cfg(any(windows, target_os = "linux"))]
const STEP: std::time::Duration = std::time::Duration::from_millis(8);

/// Un'immagine quadrata del file `.ico` portata a `px` punti (BGRA). Parte
/// dalla misura uguale o dalla prima più grande; ogni punto è la media di
/// quelli che copre, pesata sulla trasparenza: i bordi restano puliti.
#[cfg_attr(not(windows), allow(dead_code))]
fn at(ico: &[u8], px: usize) -> Option<Vec<u8>> {
    let n = u16::from_le_bytes(ico.get(4..6)?.try_into().ok()?) as usize;
    let mut all = Vec::new();
    for i in 0..n {
        let e = ico.get(6 + 16 * i..22 + 16 * i)?;
        let four = |a: usize| u32::from_le_bytes([e[a], e[a + 1], e[a + 2], e[a + 3]]) as usize;
        all.push((if e[0] == 0 { 256 } else { e[0] as usize }, four(12), four(8)));
    }
    all.sort_unstable();
    let &(_, from, len) = all.iter().find(|x| x.0 >= px).or(all.last())?;
    let mut r = png::Decoder::new(std::io::Cursor::new(ico.get(from..from.checked_add(len)?)?)).read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()?];
    let f = r.next_frame(&mut buf).ok()?;
    if (f.color_type, f.bit_depth) != (png::ColorType::Rgba, png::BitDepth::Eight) || f.width != f.height || px == 0 {
        return None;
    }
    let (w, k) = (f.width as usize, f.width as f32 / px as f32);
    // Quanto di ogni punto di partenza sta sotto il punto `i`.
    let under = |i: usize| {
        let (a, b) = (i as f32 * k, (i + 1) as f32 * k);
        (a as usize..(b.ceil() as usize).min(w)).map(move |s| (s, (b.min(s as f32 + 1.0) - a.max(s as f32)).max(0.0)))
    };
    let mut out = Vec::with_capacity(px * px * 4);
    for y in 0..px {
        for x in 0..px {
            let (mut c, mut alpha, mut area) = ([0f32; 3], 0f32, 0f32);
            for (sy, hy) in under(y) {
                for (sx, hx) in under(x) {
                    let p = &buf[(sy * w + sx) * 4..][..4];
                    let q = hx * hy;
                    let a = f32::from(p[3]) * q;
                    (0..3).for_each(|i| c[i] += f32::from(p[i]) * a);
                    alpha += a;
                    area += q;
                }
            }
            let v = |i: usize| if alpha > 0.0 { (c[i] / alpha).round() as u8 } else { 0 };
            out.extend([v(2), v(1), v(0), (alpha / area).round() as u8]);
        }
    }
    Some(out)
}

/// Finché l'interfaccia è aperta. Fuori da Windows non serve.
pub fn keep() {
    #[cfg(windows)]
    std::thread::spawn(win::run);
}

#[cfg(windows)]
pub mod win {
    use std::collections::HashMap;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, CreateRectRgn, DeleteObject, GetWindowRgnBox, SetWindowRgn};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, EnumWindows, FindWindowExW, GetClassNameW, GetWindowRect, GetWindowTextW, IsWindowVisible, LoadImageW, SendMessageTimeoutW, HICON, ICONINFO, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_LOADFROMFILE, SMTO_ABORTIFHUNG, WM_GETICON, WM_SETICON};

    /// `lanusb.ico` a `px` punti: dalla misura uguale o più grande, rimpicciolita.
    ///
    /// Qui e non con `LoadIconWithScaleDown`: quella c'è solo nella comctl32
    /// versione 6, che va chiesta nel manifesto. Senza, Windows non trova la
    /// funzione e il programma **non parte** (0.4.25).
    pub fn load(ico: &Path, px: i32) -> HICON {
        let drawn = std::fs::read(ico).ok().and_then(|b| super::at(&b, px as usize));
        // SAFETY: `bgra` ha px·px punti e vive più delle chiamate; le due
        // immagini, copiate nell'icona, si liberano qui.
        unsafe {
            if let Some(bgra) = drawn {
                let mask = vec![0u8; ((px + 15) / 16 * 2 * px) as usize];
                let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: CreateBitmap(px, px, 1, 1, mask.as_ptr().cast()), hbmColor: CreateBitmap(px, px, 1, 32, bgra.as_ptr().cast()) };
                let h = CreateIconIndirect(&info);
                DeleteObject(info.hbmMask);
                DeleteObject(info.hbmColor);
                if !h.is_null() {
                    return h;
                }
            }
            let w: Vec<u16> = ico.as_os_str().encode_wide().chain([0]).collect();
            LoadImageW(std::ptr::null_mut(), w.as_ptr(), IMAGE_ICON, px, px, LR_LOADFROMFILE)
        }
    }

    unsafe extern "system" fn each(hwnd: HWND, l: LPARAM) -> BOOL {
        let mut b = [0u16; 128];
        let text = |n: i32, b: &[u16]| String::from_utf16_lossy(&b[..n.max(0) as usize]);
        if IsWindowVisible(hwnd) != 0 {
            let class = text(GetClassNameW(hwnd, b.as_mut_ptr(), 128), &b);
            if class.starts_with("Chrome_WidgetWin_") {
                let title = text(GetWindowTextW(hwnd, b.as_mut_ptr(), 128), &b);
                if super::is_ours(&class, &title) || super::mini_no(&title) > 0 {
                    (*(l as *mut Vec<(HWND, usize)>)).push((hwnd, super::mini_no(&title)));
                }
            }
        }
        1
    }

    /// Mette le icone a una finestra, se non ha già le nostre.
    pub(crate) fn dress(hwnd: HWND, ico: &Path, made: &mut HashMap<i32, isize>) {
        // SAFETY: messaggi a una finestra di un altro processo, con un tempo massimo.
        unsafe {
            let dpi = (GetDpiForWindow(hwnd) as i32).clamp(96, 480);
            for (which, px) in [(ICON_BIG, 32 * dpi / 96), (ICON_SMALL, 16 * dpi / 96)] {
                let icon = *made.entry(px).or_insert_with(|| load(ico, px) as isize);
                let mut now = 0usize;
                if icon == 0 || SendMessageTimeoutW(hwnd, WM_GETICON, which as usize, 0, SMTO_ABORTIFHUNG, 300, &mut now) == 0 || now == icon as usize {
                    continue;
                }
                SendMessageTimeoutW(hwnd, WM_SETICON, which as usize, icon, SMTO_ABORTIFHUNG, 300, &mut now);
            }
        }
    }

    /// Le finestre di LanUSB aperte adesso, con il numero delle finestrelle
    /// (zero per quella grande).
    fn ours() -> Vec<(HWND, usize)> {
        let mut v: Vec<(HWND, usize)> = Vec::new();
        // SAFETY: `v` vive più della chiamata, che è sincrona.
        unsafe { EnumWindows(Some(each), &mut v as *mut Vec<(HWND, usize)> as LPARAM) };
        v
    }

    pub fn mini_above(n: usize) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsZoomed, SetWindowPos, ShowWindowAsync, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_RESTORE};
        let Some((h, _)) = ours().into_iter().find(|w| w.1 == n) else { return false };
        // SAFETY: richieste a una finestra di un altro processo, senza attesa.
        unsafe {
            // Né ridotta a icona né a tutto schermo: la misura giusta la dà la pagina.
            if IsIconic(h) != 0 || IsZoomed(h) != 0 {
                ShowWindowAsync(h, SW_RESTORE);
            }
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) != 0
        }
    }

    /// Le misure vere, non quelle adattate alla scala dello schermo, finché vive.
    struct Real(DPI_AWARENESS_CONTEXT);
    impl Real {
        fn new() -> Self {
            // SAFETY: vale per questo thread; `drop` rimette quella di prima.
            Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
        }
    }
    impl Drop for Real {
        fn drop(&mut self) {
            // SAFETY: il valore dato da Windows in `new`.
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }

    /// La parte della pagina, dentro la finestra. Il browser le fa una finestra
    /// interna: si prende da quella, e se non c'è dalle misure della pagina.
    fn page_rect(h: HWND, page: super::Page) -> Option<[i32; 4]> {
        let class: Vec<u16> = "Chrome_RenderWidgetHostHWND\0".encode_utf16().collect();
        let (mut all, mut inner) = (RECT { left: 0, top: 0, right: 0, bottom: 0 }, RECT { left: 0, top: 0, right: 0, bottom: 0 });
        let said = page.rect()?;
        // SAFETY: due rettangoli da riempire e un nome che finisce con zero.
        unsafe {
            if GetWindowRect(h, &mut all) == 0 {
                return None;
            }
            let c = FindWindowExW(h, std::ptr::null_mut(), class.as_ptr(), std::ptr::null());
            if !c.is_null() && GetWindowRect(c, &mut inner) != 0 {
                let r = [inner.left - all.left, inner.top - all.top, inner.right - all.left, inner.bottom - all.top];
                if r.iter().zip(said).all(|(a, b)| (a - b).abs() <= 12) {
                    return Some(r);
                }
            }
        }
        Some(said)
    }

    /// Windows disegna solo il pezzo di finestra che gli si dice: qui la pagina.
    /// Della barra del browser non resta niente, né da vedere né da premere.
    pub fn bare_mini(page: super::Page) -> bool {
        let _real = Real::new();
        let Some((h, _)) = ours().into_iter().find(|w| w.1 == page.n) else { return false };
        let Some([l, t, r, b]) = page_rect(h, page) else { return false };
        // SAFETY: riuscita la chiamata, la forma è di Windows; se no si libera qui.
        unsafe {
            // Già così: non la si ridisegna per niente.
            let mut now = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            if GetWindowRgnBox(h, &mut now) != 0 && [now.left, now.top, now.right, now.bottom] == [l, t, r, b] {
                return true;
            }
            let shape = CreateRectRgn(l, t, r, b);
            let done = SetWindowRgn(h, shape, 1) != 0;
            if !done {
                DeleteObject(shape);
            }
            done
        }
    }

    pub fn drag_mini(n: usize) {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetSystemMetrics, SetWindowPos, SM_SWAPBUTTON, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER};
        let _real = Real::new();
        let Some((h, _)) = ours().into_iter().find(|w| w.1 == n) else { return };
        // SAFETY: numeri da riempire e richieste a una finestra, senza attesa.
        unsafe {
            let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
            let (mut r, mut from) = (RECT { left: 0, top: 0, right: 0, bottom: 0 }, POINT { x: 0, y: 0 });
            if GetWindowRect(h, &mut r) == 0 || GetCursorPos(&mut from) == 0 {
                return;
            }
            let (dx, dy, mut was) = (r.left - from.x, r.top - from.y, (from.x, from.y));
            let end = std::time::Instant::now() + super::DRAG;
            while GetAsyncKeyState(i32::from(button)) < 0 && std::time::Instant::now() < end {
                let mut p = from;
                if GetCursorPos(&mut p) != 0 && (p.x, p.y) != was {
                    was = (p.x, p.y);
                    SetWindowPos(h, std::ptr::null_mut(), p.x + dx, p.y + dy, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
                }
                std::thread::sleep(super::STEP);
            }
        }
    }

    /// La finestra grande ridotta a icona. Con più finestre grandi è la più in
    /// alto: Windows le elenca da quella.
    pub fn minimize() -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindowAsync, SW_MINIMIZE};
        let Some((h, _)) = ours().into_iter().find(|w| w.1 == 0) else { return false };
        // SAFETY: richiesta a una finestra di un altro processo, senza attesa.
        unsafe { ShowWindowAsync(h, SW_MINIMIZE) };
        true
    }

    /// La finestra grande davanti alle altre, anche se era ridotta a icona.
    /// Windows non lascia prendere il fuoco a un programma in secondo piano:
    /// alzarla sì, quindi un attimo sopra a tutte e poi di nuovo normale.
    pub fn to_front() -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowLongW, IsIconic, SetForegroundWindow, SetWindowPos, ShowWindowAsync, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOMOVE, SWP_NOSIZE, SW_RESTORE, WS_EX_TOPMOST};
        let v = ours();
        // SAFETY: richieste a finestre di un altro processo, senza attesa.
        unsafe {
            // Una finestra del browser sempre sopra non è quella grande.
            let Some((h, _)) = v.into_iter().find(|(h, mini)| *mini == 0 && GetWindowLongW(*h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0) else { return false };
            if IsIconic(h) != 0 {
                ShowWindowAsync(h, SW_RESTORE);
            }
            for z in [HWND_TOPMOST, HWND_NOTOPMOST] {
                SetWindowPos(h, z, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_ASYNCWINDOWPOS);
            }
            SetForegroundWindow(h);
        }
        true
    }

    pub fn run() {
        let Some(ico) = std::env::current_exe().ok().map(|e| e.with_file_name("lanusb.ico")).filter(|p| p.is_file()) else { return };
        // SAFETY: vale per questo thread, che fa solo questo.
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let mut made = HashMap::new();
        // All'inizio spesso: la finestra appare e subito dopo arriva l'icona della pagina.
        let mut n = 0u32;
        loop {
            ours().into_iter().for_each(|(h, _)| dress(h, &ico, &mut made));
            std::thread::sleep(std::time::Duration::from_millis(if n < 60 { 250 } else { 2000 }));
            n = n.saturating_add(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{at, is_ours, mini_no};

    #[test]
    fn the_icon_comes_out_at_any_size() {
        let ico = include_bytes!("../../../assets/icon/lanusb.ico");
        for px in [16, 20, 22, 24, 28, 32, 33, 40, 44, 48, 56, 64, 80, 96, 128, 256, 300] {
            let b = at(ico, px).unwrap_or_else(|| panic!("{px}"));
            assert_eq!(b.len(), px * px * 4);
            // In mezzo piena; il fondo è blu (BGRA) e gli angoli sono tondi.
            assert_eq!(b[(px / 2 * px + px / 2) * 4 + 3], 255, "{px}");
            assert!(b[3] < 128, "{px}: angolo {}", b[3]);
            let side = &b[(px / 2 * px + px / 12 + 1) * 4..][..4];
            assert!(side[0] > 150 && side[2] < 60, "{px}: {side:?}");
        }
        assert!(at(&ico[..40], 16).is_none());
        assert!(at(b"", 16).is_none());
    }

    #[test]
    fn only_our_windows() {
        assert!(is_ours("Chrome_WidgetWin_1", "LanUSB"));
        assert!(!is_ours("Chrome_WidgetWin_1", "LanUSB - Microsoft Edge"), "una scheda del browser");
        assert!(!is_ours("Chrome_WidgetWin_1", "Paint · LanUSB"), "un programma remoto");
        assert!(!is_ours("Notepad", "LanUSB"));
        assert!(mini_no("LanUSB\u{2060}") == 1 && mini_no("LanUSB\u{2060}\u{2060}") == 2 && !is_ours("Chrome_WidgetWin_1", "LanUSB\u{2060}"));
        assert!(mini_no("LanUSB") == 0 && mini_no("Paint · LanUSB") == 0, "quella grande e i programmi non vanno sopra a tutto");
        assert!(mini_no("LanUSB · Webcam") == 0, "la finestra per OBS");
    }

    #[test]
    fn only_the_page_is_left() {
        let p = |outer, inner, scale| super::Page { outer, inner, scale, n: 1 }.rect();
        assert_eq!(p([356.0, 330.0], [340.0, 291.0], 1.0), Some([8, 31, 348, 322]));
        assert_eq!(p([356.0, 330.0], [340.0, 291.0], 1.5), Some([12, 47, 522, 483]));
        assert_eq!(p([356.0, 330.0], [356.0, 330.0], 1.0), Some([0, 0, 356, 330]), "senza barra");
        assert_eq!(p([356.0, 900.0], [340.0, 291.0], 1.0), None, "misure di un altro momento");
        assert_eq!(p([356.0, 330.0], [340.0, 291.0], f64::NAN), None);
    }
}
