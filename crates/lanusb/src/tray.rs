//! Icona di LanUSB vicino all'orologio: clic = apre la finestra di LanUSB; il
//! suo menu (Apri, dispositivi con il loro stato, Scollega tutto, Appunti
//! condivisi, Diagnostica, Impostazioni, Chiudi, Ferma il server) ha le stesse
//! voci su ogni sistema:
//! - **Windows**: area di notifica, menu disegnato da `traymenu` (tasto
//!   destro). «Scollega tutto» anche con una combinazione di tasti, da
//!   qualunque programma, se scelta nelle Impostazioni;
//! - **Debian**: area di notifica del desktop (StatusNotifierItem). KDE, XFCE,
//!   Cinnamon, MATE e LXQt la mostrano; GNOME solo con l'estensione
//!   «AppIndicator»: senza, non succede niente e LanUSB si apre dal menu;
//! - **Mac**: barra dei menu, in alto.
//!
//! Su Debian e Mac il menu lo disegna il sistema, con il suo aspetto.

use std::path::PathBuf;

use crate::traymenu::{Icon, Kind, Row, Tone};

/// Righe del menu con i dispositivi del server: nome, come sta, colore.
pub type Devices = std::sync::Arc<dyn Fn() -> Vec<(String, String, Tone)> + Send + Sync>;

/// Oltre, il menu diventa più alto dello schermo: il resto è nella finestra.
const MOST: usize = 8;

/// I dispositivi condivisi e il loro stato, per il menu dell'icona.
pub fn lines(devices: &[lanusb_core::api::DeviceView], me: &str) -> Vec<(String, String, Tone)> {
    use lanusb_core::tr;
    devices
        .iter()
        .filter(|d| d.online && d.mode != lanusb_core::model::Mode::Disabled)
        .map(|d| {
            let place = d.state.queue.iter().position(|w| w.client.to_string().eq_ignore_ascii_case(me));
            let (how, tone) = match (&d.state.holder, place) {
                (Some(h), _) if h.client.to_string().eq_ignore_ascii_case(me) => (tr!("in uso qui", "in use here").to_string(), Tone::Here),
                (Some(_), Some(n)) => (tr!(format!("sei {}° in coda", n + 1), format!("you are #{} in the queue", n + 1)), Tone::Busy),
                (Some(h), None) => (tr!(format!("in uso da {}", h.client), format!("in use by {}", h.client)), Tone::Busy),
                (None, _) if d.state.shared_busy => (tr!("al lavoro", "working").to_string(), Tone::Here),
                (None, _) => (tr!("libero", "free").to_string(), Tone::Free),
            };
            // Windows a volte attacca il nome del driver: «Lettore X, Microsoft Usbccid…».
            let name = d.name.split(", ").next().unwrap_or(&d.name);
            (name.to_string(), how, tone)
        })
        .collect()
}

const CMD_OPEN: usize = 1;
const CMD_DOCTOR: usize = 2;
const CMD_SETTINGS: usize = 3;
const CMD_DISCONNECT_ALL: usize = 4;
const CMD_CLOSE: usize = 5;
const CMD_STOP_ALL: usize = 6;
const CMD_CLIP: usize = 90;
/// Voci dei dispositivi: da qui in su.
const CMD_DEVICE: usize = 100;

static LAUNCHER: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
static DEVICES: std::sync::OnceLock<Devices> = std::sync::OnceLock::new();

/// Avvia l'icona (resta finché il processo vive).
pub fn spawn(launcher: PathBuf, devices: Devices) {
    let _ = DEVICES.set(devices);
    let _ = LAUNCHER.set(launcher);
    #[cfg(windows)]
    std::thread::Builder::new().name("tray".into()).spawn(imp::run).ok();
    #[cfg(target_os = "linux")]
    tokio::spawn(imp::run());
    // Mac: l'icona vuole il thread principale, la mette `main` (vedi `mac::run`).
}

/// Le voci del menu, adesso. `hotkey`: la combinazione di «Scollega tutto».
fn rows(list: Vec<(String, String, Tone)>, hotkey: String) -> Vec<Row> {
    use lanusb_core::tr;
    let mut rows = vec![Row::new(CMD_OPEN, Kind::Head, tr!("Apri LanUSB", "Open LanUSB"), env!("CARGO_PKG_VERSION")), Row::line()];
    let more = list.len().saturating_sub(MOST);
    for (i, (name, how, tone)) in list.into_iter().take(MOST).enumerate() {
        rows.push(Row::new(CMD_DEVICE + i, Kind::Device(tone), name, how));
    }
    if more > 0 {
        rows.push(Row::new(CMD_OPEN, Kind::Device(Tone::Free), tr!(format!("Altri {more}…"), format!("{more} more…")), ""));
    }
    if rows.len() > 2 {
        rows.push(Row::line());
    }
    rows.push(Row::new(CMD_DISCONNECT_ALL, Kind::Action(Icon::Unplug), tr!("Scollega tutto", "Disconnect all"), hotkey));
    rows.push(Row::new(CMD_CLIP, Kind::Switch(Icon::Clipboard, crate::clip::load().on), tr!("Appunti condivisi", "Shared clipboard"), ""));
    rows.push(Row::new(CMD_DOCTOR, Kind::Action(Icon::Pulse), tr!("Diagnostica", "Diagnostics"), ""));
    rows.push(Row::new(CMD_SETTINGS, Kind::Action(Icon::Gear), tr!("Impostazioni", "Settings"), ""));
    rows.push(Row::line());
    let server = runs_server();
    rows.push(Row::new(CMD_CLOSE, Kind::Action(Icon::Close), tr!("Chiudi LanUSB", "Close LanUSB"), if server { tr!("il server resta acceso", "the server stays on") } else { "" }));
    if server {
        rows.push(Row::new(CMD_STOP_ALL, Kind::Action(Icon::Power), tr!("Chiudi e ferma il server", "Close and stop the server"), ""));
    }
    rows
}

/// Fa quello che dice la voce scelta. `gone`: toglie l'icona prima di uscire.
fn act(cmd: usize, gone: impl FnOnce() + Send + 'static) {
    match cmd {
        CMD_OPEN => open("dispositivi"),
        c if c >= CMD_DEVICE => open("dispositivi"),
        CMD_DOCTOR => open("diagnostica"),
        CMD_SETTINGS => open("impostazioni"),
        CMD_DISCONNECT_ALL => disconnect_all(),
        CMD_CLOSE => close(gone, false),
        CMD_STOP_ALL => close(gone, true),
        _ => {}
    }
}

fn share_clipboard(on: bool) {
    let mut s = crate::clip::load();
    s.on = on;
    if let Err(e) = crate::clip::save(&s) {
        tracing::warn!("appunti condivisi: {e}");
    }
}

/// Avvia LanUSB con questi argomenti, senza aspettarlo.
fn start(args: &[&str]) {
    let Some(l) = LAUNCHER.get() else { return };
    let mut c = std::process::Command::new(l);
    c.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    match c.spawn() {
        // Si aspetta a parte: se no su Debian e Mac restano processi finiti.
        Ok(mut ch) => drop(std::thread::spawn(move || ch.wait())),
        Err(e) => tracing::warn!("{}: {e}", args.join(" ")),
    }
}

fn open(page: &str) {
    start(&["gui", "--page", page]);
}

/// «Scollega tutto» in un processo a sé (il menu non aspetta).
fn disconnect_all() {
    start(&["disconnect-all"]);
}

/// Questo PC è un server con il servizio che parte da solo?
fn runs_server() -> bool {
    let c = crate::config::InstallConfig::load();
    c.role.as_ref().is_some_and(|r| r.server()) && c.starts_server()
}

/// Chiude finestre e icona (e, con `server`, anche il servizio).
fn close(gone: impl FnOnce() + Send + 'static, server: bool) {
    std::thread::spawn(move || {
        use lanusb_core::tr;
        if server {
            let text = tr!(
                "Chiudere LanUSB e fermare il server?\n\nI client non potranno più usare i dispositivi di questo PC. Riparte aprendo LanUSB o alla prossima accensione.",
                "Close LanUSB and stop the server?\n\nClients will no longer be able to use the devices of this PC. It starts again when you open LanUSB or at the next power on."
            );
            if crate::shortcuts_sync::ask("LanUSB", text, tr!("Chiudi e ferma", "Close and stop"), tr!("Annulla", "Cancel")) != Some(true) {
                return;
            }
        }
        tracing::info!("chiusura chiesta dall'icona (server: {server})");
        // Prima il segno: il sistema rilancia l'agente da solo.
        if let Err(e) = crate::closed::leave() {
            tracing::warn!("chiusura: {e}");
        }
        let stopped = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string()).and_then(|rt| {
            rt.block_on(async {
                crate::favorites::disconnect_all().await;
                crate::gui::close_running_instance().await;
                if server { crate::closed::stop_server().await } else { Ok(()) }
            })
        });
        if let Err(e) = stopped {
            tracing::warn!("server non fermato: {e}");
            crate::shortcuts_sync::tell("LanUSB", &tr!(format!("Il server non si è fermato: {e}"), format!("The server did not stop: {e}")));
        }
        gone();
        // Dove l'agente lo tiene acceso il sistema, è lui che lo deve fermare.
        #[cfg(target_os = "linux")]
        let _ = std::process::Command::new("systemctl").args(["--user", "stop", "lanusb-agent.service"]).status();
        #[cfg(target_os = "macos")]
        // SAFETY: legge solo il numero dell'utente.
        let _ = std::process::Command::new("launchctl").args(["bootout", &format!("gui/{}/local.lanusb.agent", unsafe { libc::getuid() })]).status();
        std::process::exit(0);
    });
}

#[cfg(windows)]
mod imp {
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    use super::{act, disconnect_all, open, CMD_CLIP, LAUNCHER};

    const WM_TRAY: u32 = WM_APP + 1;
    const HOTKEY_DISCONNECT_ALL: i32 = 1;

    /// Combinazione registrata adesso (None = nessuna).
    static HOTKEY: std::sync::Mutex<Option<crate::client_shortcuts::Hotkey>> = std::sync::Mutex::new(None);
    const HOTKEY_TIMER: usize = 2;

    /// Registra la combinazione scelta nelle Impostazioni (se è cambiata).
    unsafe fn update_hotkey(hwnd: HWND) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT};
        let wanted = crate::client_shortcuts::disconnect_all_hotkey(&crate::client_shortcuts::load());
        let mut cur = HOTKEY.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if *cur == wanted {
            return;
        }
        if cur.is_some() {
            UnregisterHotKey(hwnd, HOTKEY_DISCONNECT_ALL);
        }
        *cur = None;
        if let Some(h) = wanted {
            let (mods, vk) = h.windows_codes();
            // Se un altro programma usa già la combinazione, resta la voce del menu.
            if RegisterHotKey(hwnd, HOTKEY_DISCONNECT_ALL, mods | MOD_NOREPEAT, vk) != 0 {
                *cur = Some(h);
                tracing::info!("«Scollega tutto» con {}", h.canonical());
            } else {
                tracing::warn!("combinazione {} già usata da un altro programma", h.canonical());
            }
        }
    }
    static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();
    static ICON: OnceLock<isize> = OnceLock::new();

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn data(hwnd: HWND) -> NOTIFYICONDATAW {
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid
    }

    /// Vero se l'icona è stata messa (all'accesso la barra delle applicazioni
    /// può non essere ancora pronta: si riprova ogni 2 secondi).
    fn add(hwnd: HWND) -> bool {
        let mut nid = data(hwnd);
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = *ICON.get().unwrap_or(&0) as HICON;
        let tip = w(lanusb_core::tr!("LanUSB · dispositivi USB in rete", "LanUSB · USB devices over the network"));
        let n = tip.len().min(nid.szTip.len());
        nid.szTip[..n].copy_from_slice(&tip[..n]);
        nid.szTip[nid.szTip.len() - 1] = 0;
        // Già presente (Esplora risorse non riavviato): va bene lo stesso.
        unsafe { Shell_NotifyIconW(NIM_ADD, &nid) != 0 || Shell_NotifyIconW(windows_sys::Win32::UI::Shell::NIM_MODIFY, &nid) != 0 }
    }

    const RETRY_TIMER: usize = 1;

    unsafe fn menu(hwnd: HWND) {
        crate::language::refresh();
        let hotkey = HOTKEY.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().map(|h| h.label(lanusb_core::i18n::italian())).unwrap_or_default();
        // I dispositivi del server, chiesti ora (mezzo secondo al massimo).
        let rows = super::rows(super::DEVICES.get().map(|f| f()).unwrap_or_default(), hotkey);
        let ico = LAUNCHER.get().map(|l| l.with_file_name("lanusb.ico")).unwrap_or_default();
        let clip = |id: usize, on: bool| {
            if id == CMD_CLIP {
                super::share_clipboard(on);
            }
        };
        let hwnd = hwnd as isize;
        // SAFETY: la finestra dell'icona è di questo processo.
        act(crate::traymenu::show(rows, &ico, &clip).unwrap_or(0), move || unsafe {
            Shell_NotifyIconW(NIM_DELETE, &data(hwnd as HWND));
        });
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if msg == WM_TRAY {
            match (lp & 0xffff) as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => open("dispositivi"),
                WM_RBUTTONUP | WM_CONTEXTMENU => menu(hwnd),
                _ => {}
            }
            return 0;
        }
        if msg == WM_HOTKEY && wp as i32 == HOTKEY_DISCONNECT_ALL {
            disconnect_all();
            return 0;
        }
        if Some(&msg) == TASKBAR_CREATED.get() {
            // Esplora risorse riavviato: l'icona va rimessa.
            if !add(hwnd) {
                SetTimer(hwnd, RETRY_TIMER, 2000, None);
            }
            return 0;
        }
        if msg == WM_TIMER && wp == HOTKEY_TIMER {
            update_hotkey(hwnd);
            return 0;
        }
        if msg == WM_TIMER && wp == RETRY_TIMER {
            if add(hwnd) {
                KillTimer(hwnd, RETRY_TIMER);
                tracing::info!("icona nell'area di notifica aggiunta");
            }
            return 0;
        }
        if msg == WM_DESTROY {
            Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
            PostQuitMessage(0);
            return 0;
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }

    pub fn run() {
        let ico = LAUNCHER.get().map(|l| l.with_file_name("lanusb.ico")).unwrap_or_default();
        unsafe {
            let inst = GetModuleHandleW(std::ptr::null());
            // Alla scala vera dello schermo: se no Windows ingrandisce quella da 16 punti.
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let mut icon = crate::winicon::win::load(&ico, 16 * (GetDpiForSystem() as i32).clamp(96, 480) / 96);
            if icon.is_null() {
                icon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) as _;
            }
            let _ = ICON.set(icon as isize);
            let _ = TASKBAR_CREATED.set(RegisterWindowMessageW(w("TaskbarCreated").as_ptr()));
            let class = w("LanUSBTray");
            let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
            RegisterClassW(&wc);
            let title = w("LanUSB");
            let hwnd = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), 0, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
            if hwnd.is_null() {
                tracing::warn!("icona nell'area di notifica: finestra non creata");
                return;
            }
            if add(hwnd) {
                tracing::info!("icona nell'area di notifica aggiunta");
            } else {
                tracing::info!("area di notifica non ancora pronta: riprovo");
                SetTimer(hwnd, RETRY_TIMER, 2000, None);
            }
            // Combinazione scelta nelle Impostazioni: si ricontrolla ogni 3 s.
            update_hotkey(hwnd);
            SetTimer(hwnd, HOTKEY_TIMER, 3000, None);
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::{act, Kind, Row, Tone, CMD_CLIP};
    use ksni::menu::{CheckmarkItem, StandardItem};
    use ksni::{MenuItem, Tray, TrayMethods};

    struct Item {
        rows: Vec<Row>,
    }

    /// L'icona nel formato del protocollo: ARGB, il primo byte è l'alfa.
    fn argb(png: &[u8]) -> Option<ksni::Icon> {
        let mut r = png::Decoder::new(std::io::Cursor::new(png)).read_info().ok()?;
        let mut data = vec![0; r.output_buffer_size()?];
        let f = r.next_frame(&mut data).ok()?;
        data.truncate(f.buffer_size());
        if f.color_type != png::ColorType::Rgba {
            return None;
        }
        data.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.rotate_right(1));
        Some(ksni::Icon { width: f.width as i32, height: f.height as i32, data })
    }

    /// Un menu del sistema ha una colonna sola: lo stato va dopo il nome. Il
    /// trattino basso segnerebbe il tasto da premere, raddoppiato si legge.
    fn label(r: &Row) -> String {
        let t = if r.right.is_empty() { r.text.clone() } else { format!("{}  ·  {}", r.text, r.right) };
        t.replace('_', "__")
    }

    impl Tray for Item {
        fn id(&self) -> String {
            "lanusb".into()
        }
        fn title(&self) -> String {
            "LanUSB".into()
        }
        fn category(&self) -> ksni::Category {
            ksni::Category::Hardware
        }
        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            [&include_bytes!("../../../assets/icon/png/lanusb-24.png")[..], &include_bytes!("../../../assets/icon/png/lanusb-48.png")[..], &include_bytes!("../../../assets/icon/png/lanusb-64.png")[..]].into_iter().filter_map(argb).collect()
        }
        fn tool_tip(&self) -> ksni::ToolTip {
            ksni::ToolTip { title: "LanUSB".into(), description: lanusb_core::tr!("dispositivi USB in rete", "USB devices over the network").into(), ..Default::default() }
        }
        fn activate(&mut self, _x: i32, _y: i32) {
            super::open("dispositivi");
        }
        fn menu(&self) -> Vec<MenuItem<Self>> {
            let item = |r: &Row| -> MenuItem<Self> {
                let id = r.id;
                match r.kind {
                    Kind::Line => MenuItem::Separator,
                    Kind::Switch(_, on) => CheckmarkItem {
                        label: label(r),
                        checked: on,
                        activate: Box::new(move |t: &mut Self| {
                            if id == CMD_CLIP {
                                super::share_clipboard(!on);
                                t.refresh_switch(!on);
                            }
                        }),
                        ..Default::default()
                    }
                    .into(),
                    Kind::Device(tone) => StandardItem { label: format!("{} {}", dot(tone), label(r)), activate: Box::new(move |_| act(id, || {})), ..Default::default() }.into(),
                    _ => StandardItem { label: label(r), activate: Box::new(move |_| act(id, || {})), ..Default::default() }.into(),
                }
            };
            self.rows.iter().map(item).collect()
        }
        /// Il menu si sta aprendo: i dispositivi si chiedono adesso, così a
        /// menu chiuso non si chiede niente a nessuno.
        fn menu_about_to_show(&mut self) {
            self.rows = tokio::task::block_in_place(now);
        }
    }

    impl Item {
        fn refresh_switch(&mut self, on: bool) {
            for r in &mut self.rows {
                if let (CMD_CLIP, Kind::Switch(i, _)) = (r.id, &r.kind) {
                    r.kind = Kind::Switch(*i, on);
                }
            }
        }
    }

    /// Il colore del pallino, senza disegni: pieno se è occupato.
    fn dot(t: Tone) -> &'static str {
        match t {
            Tone::Free => "○",
            Tone::Here => "◉",
            Tone::Busy => "●",
        }
    }

    fn now() -> Vec<Row> {
        crate::language::refresh();
        // `DEVICES` aspetta la sua risposta: su un thread suo, fuori da tokio.
        let list = std::thread::spawn(|| super::DEVICES.get().map(|f| f()).unwrap_or_default()).join().unwrap_or_default();
        super::rows(list, String::new())
    }

    pub async fn run() {
        // Senza desktop (server senza schermo) non c'è dove mettere l'icona.
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
            return;
        }
        // L'area di notifica può arrivare dopo di noi, o mai (GNOME): si resta
        // pronti senza dire niente.
        let first = Item { rows: super::rows(Vec::new(), String::new()) };
        match first.assume_sni_available(true).spawn().await {
            Ok(h) => {
                tracing::info!("icona nell'area di notifica pronta");
                // L'icona vive quanto l'agente.
                std::mem::forget(h);
            }
            Err(e) => tracing::info!("icona nell'area di notifica: non disponibile ({e})"),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn icon_and_labels() {
            let i = argb(include_bytes!("../../../assets/icon/png/lanusb-24.png")).unwrap();
            assert_eq!((i.width, i.height, i.data.len()), (24, 24, 24 * 24 * 4));
            assert_eq!(i.data[(12 * 24 + 2) * 4], 255, "l'alfa è il primo");
            assert_eq!(label(&Row::new(1, Kind::Head, "Lettore_1", "libero")), "Lettore__1  ·  libero");
        }
    }
}

/// Barra dei menu del Mac. AppKit vuole il thread principale: lì `main` chiama
/// [`mac::run`] quando l'agente è partito, e il resto gira sugli altri.
#[cfg(target_os = "macos")]
pub mod mac {
    use super::{act, share_clipboard, Kind, Row, Tone};
    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2::{define_class, msg_send, sel, AnyThread, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSControlStateValueOff, NSControlStateValueOn, NSImage, NSMenu, NSMenuDelegate, NSMenuItem, NSStatusBar, NSVariableStatusItemLength};
    use objc2_foundation::{NSActivityOptions, NSData, NSObject, NSObjectProtocol, NSProcessInfo, NSSize, NSString};

    /// L'agente ha chiesto l'icona?
    pub fn wanted() -> bool {
        super::DEVICES.get().is_some()
    }

    define_class!(
        // SAFETY: NSObject non chiede niente a chi lo estende, e la classe non
        // ha campi da liberare.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "LanUSBMenu"]
        struct Target;

        unsafe impl NSObjectProtocol for Target {}

        unsafe impl NSMenuDelegate for Target {
            /// Il menu si sta aprendo: le voci si rifanno adesso.
            #[unsafe(method(menuNeedsUpdate:))]
            fn menu_needs_update(&self, menu: &NSMenu) {
                crate::language::refresh();
                menu.removeAllItems();
                for r in super::rows(super::DEVICES.get().map(|f| f()).unwrap_or_default(), String::new()) {
                    menu.addItem(&self.item(&r));
                }
            }
        }

        impl Target {
            #[unsafe(method(chosen:))]
            fn chosen(&self, item: &NSMenuItem) {
                let id = item.tag() as usize;
                if id == super::CMD_CLIP {
                    share_clipboard(item.state() != NSControlStateValueOn);
                } else {
                    act(id, || {});
                }
            }
        }
    );

    impl Target {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(());
            // SAFETY: `init` di NSObject.
            unsafe { msg_send![super(this), init] }
        }

        fn item(&self, r: &Row) -> Retained<NSMenuItem> {
            let mtm = self.mtm();
            if r.kind == Kind::Line {
                return NSMenuItem::separatorItem(mtm);
            }
            let dot = match r.kind {
                Kind::Device(Tone::Free) => "○ ",
                Kind::Device(Tone::Here) => "◉ ",
                Kind::Device(Tone::Busy) => "● ",
                _ => "",
            };
            let text = if r.right.is_empty() { format!("{dot}{}", r.text) } else { format!("{dot}{}  ·  {}", r.text, r.right) };
            // SAFETY: `chosen:` esiste qui sopra e prende la voce; chi la
            // riceve vive quanto il programma (vedi `run`).
            unsafe {
                let i = NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(&text), Some(sel!(chosen:)), &NSString::new());
                i.setTarget(Some(self));
                i.setTag(r.id as isize);
                if let Kind::Switch(_, on) = r.kind {
                    i.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
                }
                i
            }
        }
    }

    /// Mette l'icona e resta qui finché il programma vive.
    pub fn run() {
        let Some(mtm) = MainThreadMarker::new() else { return };
        // Un'app senza finestre il Mac la rallenta: qui girano appunti e notifiche.
        let _awake = NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep, &NSString::from_str("LanUSB"));
        let app = NSApplication::sharedApplication(mtm);
        // Né nel Dock né tra le app aperte: solo l'icona in alto.
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        let status = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        let png = NSData::with_bytes(include_bytes!("../../../assets/icon/png/macos-template-32.png"));
        if let (Some(b), Some(i)) = (status.button(mtm), NSImage::initWithData(NSImage::alloc(), &png)) {
            i.setSize(NSSize::new(18.0, 18.0));
            // Solo la forma: il colore lo mette il Mac, chiaro o scuro.
            i.setTemplate(true);
            b.setImage(Some(&i));
        }
        let target = Target::new(mtm);
        let menu = NSMenu::new(mtm);
        menu.setDelegate(Some(ProtocolObject::from_ref(&*target)));
        status.setMenu(Some(&menu));
        tracing::info!("icona nella barra dei menu pronta");
        app.run();
    }
}

#[cfg(test)]
mod tests {
    use lanusb_core::api::DeviceView;

    fn view(name: &str, state: serde_json::Value) -> DeviceView {
        serde_json::from_value(serde_json::json!({ "key": name, "busid": "1-1", "name": name, "description": name, "kind": "printer", "kind_reason": "", "mode": "auto_share", "online": true,
            "attached_client": null, "printer_queue": null, "state": state, "vid": 1, "pid": 1, "serial": null, "services": [], "functions": [], "special": null, "usage": "standard", "image": null }))
        .unwrap()
    }

    #[test]
    fn menu_says_how_devices_are() {
        let free = serde_json::json!({ "mode": "auto_share", "holder": null, "queue": [], "shared_busy": false, "shared_paused": false });
        let mut held = free.clone();
        held["holder"] = serde_json::json!({ "client": "RITOCCO", "held_for": 5, "busy": null, "idle_for": 0, "handoff": null });
        let l = super::lines(&[view("A", free), view("B", held.clone())], "RECEPTION");
        assert_eq!(l[0].0, "A");
        assert!(l[1].1.contains("RITOCCO"), "{l:?}");
        assert!(!super::lines(&[view("B", held)], "ritocco")[0].1.contains("RITOCCO"));
    }
}
