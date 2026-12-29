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
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::Controls::LoadIconWithScaleDown;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetWindowTextW, IsWindowVisible, LoadImageW, SendMessageTimeoutW, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_LOADFROMFILE, SMTO_ABORTIFHUNG, WM_GETICON, WM_SETICON};

    /// `lanusb.ico` a `px` punti: dalla misura uguale o più grande, rimpicciolita.
    pub fn load(ico: &Path, px: i32) -> HICON {
        let w: Vec<u16> = ico.as_os_str().encode_wide().chain([0]).collect();
        let mut h: HICON = std::ptr::null_mut();
        // SAFETY: percorso terminato da zero, `h` valido per tutta la chiamata.
        unsafe {
            if LoadIconWithScaleDown(std::ptr::null_mut(), w.as_ptr(), px, px, &mut h) < 0 || h.is_null() {
                h = LoadImageW(std::ptr::null_mut(), w.as_ptr(), IMAGE_ICON, px, px, LR_LOADFROMFILE);
            }
        }
        h
    }

    unsafe extern "system" fn each(hwnd: HWND, l: LPARAM) -> BOOL {
        let mut b = [0u16; 128];
        let text = |n: i32, b: &[u16]| String::from_utf16_lossy(&b[..n.max(0) as usize]);
        if IsWindowVisible(hwnd) != 0 {
            let class = text(GetClassNameW(hwnd, b.as_mut_ptr(), 128), &b);
            if class.starts_with("Chrome") && super::is_ours(&class, &text(GetWindowTextW(hwnd, b.as_mut_ptr(), 128), &b)) {
                (*(l as *mut Vec<HWND>)).push(hwnd);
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

    pub fn run() {
        let Some(ico) = std::env::current_exe().ok().map(|e| e.with_file_name("lanusb.ico")).filter(|p| p.is_file()) else { return };
        // SAFETY: vale per questo thread, che fa solo questo.
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let mut made = HashMap::new();
        // All'inizio spesso: la finestra appare e subito dopo arriva l'icona della pagina.
        for n in 0u32.. {
            let mut v: Vec<HWND> = Vec::new();
            // SAFETY: `v` vive più della chiamata, che è sincrona.
            unsafe { EnumWindows(Some(each), &mut v as *mut Vec<HWND> as LPARAM) };
            v.into_iter().for_each(|h| dress(h, &ico, &mut made));
            std::thread::sleep(std::time::Duration::from_millis(if n < 60 { 250 } else { 2000 }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_ours;

    #[test]
    fn only_our_windows() {
        assert!(is_ours("Chrome_WidgetWin_1", "LanUSB"));
        assert!(!is_ours("Chrome_WidgetWin_1", "LanUSB - Microsoft Edge"), "una scheda del browser");
        assert!(!is_ours("Chrome_WidgetWin_1", "Paint · LanUSB"), "un programma remoto");
        assert!(!is_ours("Notepad", "LanUSB"));
    }
}
