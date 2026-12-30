//! **Menu dell'icona** vicino all'orologio, disegnato da LanUSB: tema chiaro o
//! scuro del PC, le icone del programma, un pallino per come sta ogni
//! dispositivo. Quello di Windows era sempre bianco e largo quanto il nome più
//! lungo. Mouse, frecce, Invio ed Esc; si chiude cliccando altrove.
#![cfg_attr(not(windows), allow(dead_code))]

/// Come sta un dispositivo: il colore del pallino.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Free,
    Here,
    Busy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Unplug,
    Clipboard,
    Pulse,
    Gear,
    Close,
    Power,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// La prima riga: icona di LanUSB, più alta e in grassetto.
    Head,
    Device(Tone),
    Action(Icon),
    /// Acceso o spento; il clic lo cambia e il menu resta aperto.
    Switch(Icon, bool),
    Line,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: usize,
    pub text: String,
    /// A destra, in grigio: stato, scorciatoia, versione.
    pub right: String,
    pub kind: Kind,
}

impl Row {
    pub fn new(id: usize, kind: Kind, text: impl Into<String>, right: impl Into<String>) -> Self {
        Row { id, kind, text: text.into(), right: right.into() }
    }
    pub fn line() -> Self {
        Row::new(0, Kind::Line, "", "")
    }
    fn height(&self) -> i32 {
        match self.kind {
            Kind::Head => 40,
            Kind::Line => 9,
            _ => 32,
        }
    }
}

/// Larghezza e margine del menu, in punti a 96 dpi.
const WIDTH: i32 = 336;
const PAD: i32 = 8;

/// Dove comincia ogni riga (in punti) e quanto è alto tutto.
fn tops(rows: &[Row]) -> (Vec<i32>, i32) {
    let mut y = PAD;
    let v = rows
        .iter()
        .map(|r| {
            let t = y;
            y += r.height();
            t
        })
        .collect();
    (v, y + PAD)
}

/// La riga sotto il puntatore (in punti): le linee non si scelgono.
fn hit(rows: &[Row], x: i32, y: i32) -> Option<usize> {
    if !(PAD..WIDTH - PAD).contains(&x) {
        return None;
    }
    let (t, _) = tops(rows);
    rows.iter().zip(t).position(|(r, t)| r.kind != Kind::Line && (t..t + r.height()).contains(&y))
}

/// La riga dopo con le frecce, saltando le linee e ricominciando dal fondo.
fn step(rows: &[Row], from: Option<usize>, by: isize) -> Option<usize> {
    let n = rows.len() as isize;
    let mut i = from.map_or(if by > 0 { -1 } else { n }, |i| i as isize);
    for _ in 0..n {
        i = (i + by).rem_euclid(n);
        if rows[i as usize].kind != Kind::Line {
            return Some(i as usize);
        }
    }
    None
}

/// Angolo in alto a sinistra: sopra il puntatore, dentro l'area di lavoro
/// (`left, top, right, bottom`), qualunque sia il lato della barra.
fn place(at: (i32, i32), size: (i32, i32), area: (i32, i32, i32, i32), gap: i32) -> (i32, i32) {
    let x = (at.0 - size.0 / 2).min(area.2 - size.0 - gap).max(area.0 + gap);
    let y = if at.1 - size.1 - gap >= area.1 { (at.1 - size.1).min(area.3 - size.1 - gap) } else { at.1.max(area.1 + gap).min(area.3 - size.1 - gap).max(area.1) };
    (x, y)
}

/// Un tratto delle icone, su una griglia di 24 come quelle del programma.
enum Mark {
    Path(&'static [(f32, f32)]),
    /// Centro, raggio, da e a (gradi, in senso orario da destra).
    Arc(f32, f32, f32, f32, f32),
}

fn marks(i: Icon) -> Vec<Mark> {
    use Mark::*;
    match i {
        Icon::Unplug => vec![Path(&[(9.0, 3.0), (9.0, 8.0)]), Path(&[(15.0, 3.0), (15.0, 8.0)]), Path(&[(6.0, 8.0), (18.0, 8.0), (18.0, 11.0)]), Path(&[(6.0, 8.0), (6.0, 11.0)]), Arc(12.0, 11.0, 6.0, 0.0, 180.0), Path(&[(12.0, 17.0), (12.0, 21.0)])],
        Icon::Clipboard => vec![Path(&[(9.0, 5.0), (6.0, 5.0), (6.0, 21.0), (18.0, 21.0), (18.0, 5.0), (15.0, 5.0)]), Path(&[(9.0, 3.0), (15.0, 3.0), (15.0, 7.0), (9.0, 7.0), (9.0, 3.0)]), Path(&[(9.0, 12.0), (15.0, 12.0)]), Path(&[(9.0, 16.0), (13.0, 16.0)])],
        Icon::Pulse => vec![Path(&[(3.0, 12.0), (7.0, 12.0), (9.0, 6.0), (13.0, 18.0), (15.0, 12.0), (21.0, 12.0)])],
        Icon::Gear => {
            let mut v = vec![Arc(12.0, 12.0, 3.0, 0.0, 360.0)];
            const RAYS: [&[(f32, f32)]; 8] = [&[(12.0, 2.5), (12.0, 5.5)], &[(12.0, 18.5), (12.0, 21.5)], &[(2.5, 12.0), (5.5, 12.0)], &[(18.5, 12.0), (21.5, 12.0)], &[(5.3, 5.3), (7.4, 7.4)], &[(16.6, 16.6), (18.7, 18.7)], &[(18.7, 5.3), (16.6, 7.4)], &[(7.4, 16.6), (5.3, 18.7)]];
            v.extend(RAYS.iter().map(|r| Path(r)));
            v
        }
        Icon::Close => vec![Path(&[(6.0, 6.0), (18.0, 18.0)]), Path(&[(18.0, 6.0), (6.0, 18.0)])],
        Icon::Power => vec![Path(&[(12.0, 3.0), (12.0, 12.0)]), Arc(12.0, 13.0, 8.0, -50.0, 230.0)],
    }
}

/// Quanto è coperto un punto della griglia (0 = niente, 1 = pieno).
/// `half`: mezzo spessore del tratto; `px`: quanto misura un pixel.
fn cover(m: &[Mark], x: f32, y: f32, half: f32, px: f32) -> f32 {
    let mut d = f32::MAX;
    for k in m {
        match k {
            Mark::Path(p) => {
                for s in p.windows(2) {
                    let ((ax, ay), (bx, by)) = (s[0], s[1]);
                    let (vx, vy) = (bx - ax, by - ay);
                    let t = (((x - ax) * vx + (y - ay) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
                    d = d.min((x - ax - vx * t).hypot(y - ay - vy * t));
                }
            }
            Mark::Arc(cx, cy, r, a, b) => {
                let ang = (y - cy).atan2(x - cx).to_degrees();
                let inside = b - a >= 360.0 || (ang - a).rem_euclid(360.0) <= b - a;
                d = d.min(if inside {
                    ((x - cx).hypot(y - cy) - r).abs()
                } else {
                    [a, b].iter().map(|e| (x - cx - r * e.to_radians().cos()).hypot(y - cy - r * e.to_radians().sin())).fold(f32::MAX, f32::min)
                });
            }
        }
    }
    ((half - d) / px + 0.5).clamp(0.0, 1.0)
}

/// Mostra il menu e aspetta la scelta (`None`: chiuso senza scegliere).
/// `switch`: chiamata quando si cambia un interruttore.
#[cfg(windows)]
pub fn show(rows: Vec<Row>, ico: &std::path::Path, switch: &dyn Fn(usize, bool)) -> Option<usize> {
    // SAFETY: finestra, caratteri e icona nascono e finiscono lì, nello stesso thread.
    unsafe { win::run(rows, ico, switch) }
}

#[cfg(windows)]
mod win {
    use super::{cover, hit, marks, place, step, tops, Icon, Kind, Row, Tone, PAD, WIDTH};
    use crate::popup::win::{mix, rgb, round, theme, w, write, Theme};
    use std::cell::Cell;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_RETURN, VK_SPACE, VK_TAB, VK_UP};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    struct Menu<'a> {
        rows: Vec<Row>,
        theme: Theme,
        dpi: i32,
        hot: Option<usize>,
        /// Normale, grassetto, piccolo.
        fonts: [HFONT; 3],
        icon: HICON,
        answer: Option<usize>,
        switch: &'a dyn Fn(usize, bool),
    }

    impl Menu<'_> {
        fn px(&self, v: i32) -> i32 {
            v * self.dpi / 96
        }
        fn rect(&self, l: i32, t: i32, r: i32, b: i32) -> RECT {
            RECT { left: self.px(l), top: self.px(t), right: self.px(r), bottom: self.px(b) }
        }
    }

    thread_local! {
        static OPEN: Cell<isize> = const { Cell::new(0) };
    }

    unsafe fn stroke(dc: HDC, r: RECT, icon: Icon, color: u32, behind: u32) {
        let n = r.right - r.left;
        let (m, k) = (marks(icon), 24.0 / n as f32);
        let mut px = vec![0u32; (n * n) as usize];
        for y in 0..n {
            for x in 0..n {
                px[(y * n + x) as usize] = mix(behind, color, cover(&m, (x as f32 + 0.5) * k, (y as f32 + 0.5) * k, 0.9, k));
            }
        }
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: n, biHeight: -n, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        SetDIBitsToDevice(dc, r.left, r.top, n as u32, n as u32, 0, 0, 0, n as u32, px.as_ptr().cast(), &bi, DIB_RGB_COLORS);
    }

    unsafe fn draw(m: &Menu, dc: HDC) {
        let t = &m.theme;
        let (tops, high) = tops(&m.rows);
        let all = m.rect(0, 0, WIDTH, high);
        let fill = |r: &RECT, c: u32| {
            let b = CreateSolidBrush(rgb(c));
            FillRect(dc, r, b);
            DeleteObject(b);
        };
        fill(&all, t.panel);
        let line = CreateSolidBrush(rgb(t.line));
        FrameRect(dc, &all, line);
        DeleteObject(line);
        for (i, (row, y)) in m.rows.iter().zip(tops).enumerate() {
            let h = row.height();
            if row.kind == Kind::Line {
                let mut r = m.rect(PAD + 4, y + 4, WIDTH - PAD - 4, y + 5);
                r.bottom = r.top + 1;
                fill(&r, t.line);
                continue;
            }
            let behind = if m.hot == Some(i) { mix(t.panel, t.text, 0.08) } else { t.panel };
            if m.hot == Some(i) {
                round(dc, m.rect(PAD, y, WIDTH - PAD, y + h), m.px(6), behind, behind, t.panel);
            }
            let square = |s: i32| {
                let mut r = m.rect(PAD + 20 - s / 2, y + (h - s) / 2, 0, 0);
                (r.right, r.bottom) = (r.left + m.px(s), r.top + m.px(s));
                r
            };
            let mut end = WIDTH - PAD - 12;
            match &row.kind {
                Kind::Head if m.icon.is_null() => round(dc, square(22), m.px(5), 0x005FB8, 0x005FB8, behind),
                Kind::Head => {
                    let r = square(22);
                    DrawIconEx(dc, r.left, r.top, m.icon, r.right - r.left, r.bottom - r.top, 0, null_mut(), DI_NORMAL);
                }
                Kind::Device(how) => {
                    let c = match how {
                        Tone::Free => 0x2EA043,
                        Tone::Here => t.accent,
                        Tone::Busy => 0xE08A00,
                    };
                    let r = square(8);
                    round(dc, r, (r.right - r.left) / 2, c, c, behind);
                }
                Kind::Action(icon) => stroke(dc, square(18), *icon, t.text, behind),
                Kind::Switch(icon, on) => {
                    stroke(dc, square(18), *icon, t.text, behind);
                    let (r, k) = (m.rect(end - 34, y + (h - 18) / 2, end, y + (h + 18) / 2), if *on { end - 15 } else { end - 31 });
                    let (inside, edge) = if *on { (t.accent, t.accent) } else { (behind, t.muted) };
                    round(dc, r, (r.bottom - r.top) / 2, inside, edge, behind);
                    let d = m.rect(k, y + (h - 12) / 2, k + 12, y + (h + 12) / 2);
                    let c = if *on { t.on_accent } else { t.muted };
                    round(dc, d, (d.right - d.left) / 2, c, c, inside);
                    end -= 44;
                }
                Kind::Line => {}
            }
            if !row.right.is_empty() {
                let s = w(&row.right);
                let mut r: RECT = std::mem::zeroed();
                let was = SelectObject(dc, m.fonts[2]);
                DrawTextW(dc, s.as_ptr(), s.len() as i32 - 1, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
                SelectObject(dc, was);
                // Mai più di metà: il nome del dispositivo viene prima.
                let wide = (r.right * 96 / m.dpi + 6).min(150);
                write(dc, &s, m.rect(end - wide, y, end, y + h), m.fonts[2], t.muted, DT_SINGLELINE | DT_VCENTER | DT_RIGHT | DT_END_ELLIPSIS);
                end -= wide + 12;
            }
            write(dc, &w(&row.text), m.rect(PAD + 40, y, end, y + h), m.fonts[usize::from(row.kind == Kind::Head)], t.text, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        }
    }

    unsafe fn choose(h: HWND, m: *mut Menu, i: usize) {
        let row = &mut (&mut (*m).rows)[i];
        if let Kind::Switch(_, on) = &mut row.kind {
            *on = !*on;
            let (id, on) = (row.id, *on);
            ((*m).switch)(id, on);
            InvalidateRect(h, null(), 0);
            return;
        }
        (*m).answer = Some(row.id);
        DestroyWindow(h);
    }

    unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        // SAFETY: il puntatore lo mette `run` e vive quanto la finestra.
        let m = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Menu;
        if m.is_null() {
            return DefWindowProcW(h, msg, wp, lp);
        }
        let under = || hit(&(*m).rows, (lp & 0xFFFF) as i16 as i32 * 96 / (*m).dpi, (lp >> 16 & 0xFFFF) as i16 as i32 * 96 / (*m).dpi);
        let light = |i: Option<usize>| {
            if (*m).hot != i {
                (*m).hot = i;
                InvalidateRect(h, null(), 0);
            }
        };
        match msg {
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(h, &mut ps);
                let mut r: RECT = std::mem::zeroed();
                GetClientRect(h, &mut r);
                // Prima in memoria: passando sulle voci non sfarfalla.
                let mem = CreateCompatibleDC(dc);
                let bmp = CreateCompatibleBitmap(dc, r.right, r.bottom);
                let was = SelectObject(mem, bmp);
                draw(&*m, mem);
                BitBlt(dc, 0, 0, r.right, r.bottom, mem, 0, 0, SRCCOPY);
                SelectObject(mem, was);
                DeleteObject(bmp);
                DeleteDC(mem);
                EndPaint(h, &ps);
                0
            }
            WM_MOUSEMOVE => {
                light(under());
                TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                0
            }
            WM_MOUSELEAVE => {
                light(None);
                0
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                if let Some(i) = under() {
                    choose(h, m, i);
                }
                0
            }
            WM_KEYDOWN => {
                let now = (*m).hot;
                match wp as u16 {
                    VK_DOWN | VK_TAB => light(step(&(*m).rows, now, 1)),
                    VK_UP => light(step(&(*m).rows, now, -1)),
                    VK_HOME => light(step(&(*m).rows, None, 1)),
                    VK_END => light(step(&(*m).rows, None, -1)),
                    VK_RETURN | VK_SPACE => {
                        if let Some(i) = now {
                            choose(h, m, i);
                        }
                    }
                    VK_ESCAPE => {
                        DestroyWindow(h);
                    }
                    _ => {}
                }
                0
            }
            // Un clic da un'altra parte lo chiude, come ogni menu.
            WM_ACTIVATE if wp & 0xFFFF == WA_INACTIVE as usize => {
                PostMessageW(h, WM_CLOSE, 0, 0);
                0
            }
            WM_CLOSE => {
                DestroyWindow(h);
                0
            }
            WM_DESTROY => {
                SetWindowLongPtrW(h, GWLP_USERDATA, 0);
                OPEN.set(0);
                0
            }
            _ => DefWindowProcW(h, msg, wp, lp),
        }
    }

    pub unsafe fn run(rows: Vec<Row>, ico: &std::path::Path, switch: &dyn Fn(usize, bool)) -> Option<usize> {
        // Un altro clic sull'icona chiude quello aperto.
        if OPEN.get() != 0 {
            DestroyWindow(OPEN.get() as HWND);
            return None;
        }
        let mut at = POINT { x: 0, y: 0 };
        GetCursorPos(&mut at);
        let screen = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(screen, &mut info);
        let (mut dx, mut dy) = (96u32, 96u32);
        if GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) < 0 {
            dx = 96;
        }
        let dpi = (dx as i32).clamp(96, 480);
        let face = w("Segoe UI");
        let font = |size: i32, weight: u32| CreateFontW(-(size * dpi / 96), 0, 0, 0, weight as i32, 0, 0, 0, u32::from(DEFAULT_CHARSET), u32::from(OUT_DEFAULT_PRECIS), u32::from(CLIP_DEFAULT_PRECIS), u32::from(CLEARTYPE_QUALITY), 0, face.as_ptr());
        let mut m = Box::new(Menu { rows, theme: theme(), dpi, hot: None, fonts: [font(14, FW_NORMAL), font(14, FW_SEMIBOLD), font(12, FW_NORMAL)], icon: crate::winicon::win::load(ico, 22 * dpi / 96), answer: None, switch });
        let size = (m.px(WIDTH), m.px(tops(&m.rows).1));
        let a = info.rcWork;
        let (x, y) = place((at.x, at.y), size, (a.left, a.top, a.right, a.bottom), m.px(8));
        let (inst, class) = (GetModuleHandleW(null()), w("LanUSBMenu"));
        // Già registrata dalla seconda volta: va bene lo stesso.
        RegisterClassW(&WNDCLASSW { style: CS_DROPSHADOW, lpfnWndProc: Some(proc), hInstance: inst, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: class.as_ptr(), ..std::mem::zeroed() });
        let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, class.as_ptr(), w("LanUSB").as_ptr(), WS_POPUP, x, y, size.0, size.1, null_mut(), null_mut(), inst, null());
        if !h.is_null() {
            let (round_, line) = (DWMWCP_ROUND, rgb(m.theme.line));
            DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE as u32, std::ptr::from_ref(&round_).cast(), 4);
            DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR as u32, std::ptr::from_ref(&line).cast(), 4);
            SetWindowLongPtrW(h, GWLP_USERDATA, std::ptr::from_mut(&mut *m) as isize);
            OPEN.set(h as isize);
            ShowWindow(h, SW_SHOW);
            SetForegroundWindow(h);
            let mut msg: MSG = std::mem::zeroed();
            while OPEN.get() == h as isize {
                if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                    // Uscita del programma: la richiesta resta per chi ci ha chiamato.
                    PostQuitMessage(msg.wParam as i32);
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if OPEN.get() == h as isize {
                DestroyWindow(h);
            }
        }
        for f in m.fonts {
            DeleteObject(f);
        }
        if !m.icon.is_null() {
            DestroyIcon(m.icon);
        }
        m.answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<Row> {
        vec![Row::new(1, Kind::Head, "LanUSB", ""), Row::line(), Row::new(2, Kind::Device(Tone::Free), "A", "libero"), Row::line(), Row::new(3, Kind::Action(Icon::Gear), "B", "")]
    }

    #[test]
    fn arrows_skip_the_lines_and_wrap() {
        let r = rows();
        assert_eq!(step(&r, None, 1), Some(0));
        assert_eq!(step(&r, Some(0), 1), Some(2));
        assert_eq!(step(&r, Some(4), 1), Some(0));
        assert_eq!(step(&r, None, -1), Some(4));
        assert_eq!(step(&r, Some(4), -1), Some(2));
        assert_eq!(step(&[Row::line()], None, 1), None);
    }

    #[test]
    fn the_pointer_finds_its_row() {
        let r = rows();
        let (t, high) = tops(&r);
        for (i, y) in t.iter().enumerate() {
            assert_eq!(hit(&r, 100, y + 2), (r[i].kind != Kind::Line).then_some(i));
        }
        assert_eq!(hit(&r, 2, t[0] + 2), None);
        assert_eq!(hit(&r, 100, high - 1), None);
    }

    #[test]
    fn it_always_fits_the_screen() {
        let area = (0, 0, 1920, 1040);
        // Barra in basso: sopra il puntatore, staccato dai bordi.
        assert_eq!(place((1800, 1060), (336, 400), area, 8), (1920 - 336 - 8, 1040 - 400 - 8));
        // Barra in alto o a sinistra.
        assert_eq!(place((900, 10), (336, 400), (0, 40, 1920, 1080), 8), (900 - 168, 48));
        assert_eq!(place((20, 1000), (336, 400), (60, 0, 1920, 1080), 8), (68, 600));
        // Schermo più basso del menu: si vede dall'inizio.
        assert_eq!(place((100, 300), (336, 900), (0, 0, 800, 600), 8).1, 0);
    }

    #[test]
    fn icons_are_drawn_inside_their_square() {
        for i in [Icon::Unplug, Icon::Clipboard, Icon::Pulse, Icon::Gear, Icon::Close, Icon::Power] {
            let m = marks(i);
            let dark = (0..24).flat_map(|y| (0..24).map(move |x| (x, y))).filter(|(x, y)| cover(&m, *x as f32 + 0.5, *y as f32 + 0.5, 0.9, 1.0) > 0.5).count();
            assert!((20..220).contains(&dark), "{i:?}: {dark}");
            assert_eq!(cover(&m, 0.3, 0.3, 0.9, 1.0), 0.0, "{i:?}");
        }
    }
}
