//! Windows avvisa quando si collega o si stacca un dispositivo USB: l'elenco
//! si rilegge allora, invece di lanciare `usbipd` ogni due secondi.

use std::sync::atomic::{AtomicU64, Ordering};

static CHANGES: AtomicU64 = AtomicU64::new(0);

/// Qualcosa è cambiato (anche per mano nostra): l'elenco va riletto.
pub fn poke() {
    CHANGES.fetch_add(1, Ordering::Relaxed);
}

/// Quante volte è cambiato qualcosa. `None`: qui il sistema non avvisa.
pub fn changes() -> Option<u64> {
    listening().then(|| CHANGES.load(Ordering::Relaxed))
}

#[cfg(windows)]
fn listening() -> bool {
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Register_Notification, CM_NOTIFY_ACTION, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER, CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, CR_SUCCESS, HCMNOTIFICATION,
    };
    unsafe extern "system" fn seen(_: HCMNOTIFICATION, _: *const core::ffi::c_void, _: CM_NOTIFY_ACTION, _: *const CM_NOTIFY_EVENT_DATA, _: u32) -> u32 {
        poke();
        0
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        // GUID_DEVINTERFACE_USB_DEVICE: ogni dispositivo USB, con qualunque driver.
        let usb = windows_sys::core::GUID::from_u128(0xA5DCBF10_6530_11D2_901F_00C04FB951ED);
        // SAFETY: struttura azzerata e poi riempita; la registrazione dura
        // quanto il processo e la funzione non tocca memoria nostra.
        let r = unsafe {
            let mut f: CM_NOTIFY_FILTER = std::mem::zeroed();
            f.cbSize = std::mem::size_of::<CM_NOTIFY_FILTER>() as u32;
            f.FilterType = CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE;
            f.u.DeviceInterface.ClassGuid = usb;
            let mut h: HCMNOTIFICATION = std::mem::zeroed();
            CM_Register_Notification(&f, std::ptr::null(), Some(seen), &mut h)
        };
        if r != CR_SUCCESS {
            tracing::warn!("Windows non avvisa dei dispositivi USB ({r}): l'elenco si rilegge ogni due secondi");
        }
        r == CR_SUCCESS
    })
}

#[cfg(not(windows))]
fn listening() -> bool {
    false
}
