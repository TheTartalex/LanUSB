//! I tipi precisi che si possono scegliere a mano per un dispositivo.
//!
//! [`DeviceKind`] decide che cosa sa fare LanUSB con lui (stampare, scansionare,
//! guardare…); il tipo preciso aggiunge nome, modellino e, dove serve, la
//! categoria speciale che ne regola l'uso (vedi [`crate::special`]). I nomi
//! mostrati sono in `gui/types.js`, con gli stessi identificativi.

use crate::model::DeviceKind;
use crate::special::Special;

pub struct DeviceType {
    pub id: &'static str,
    pub kind: DeviceKind,
    pub special: Option<Special>,
}

const fn t(id: &'static str, kind: DeviceKind, special: Option<Special>) -> DeviceType {
    DeviceType { id, kind, special }
}

#[rustfmt::skip]
pub const TYPES: &[DeviceType] = &[
    t("photo_printer", DeviceKind::Printer, None),
    t("mfp", DeviceKind::Printer, None),
    t("large_format", DeviceKind::Printer, None),
    t("label_printer", DeviceKind::Printer, None),
    t("receipt_printer", DeviceKind::Printer, None),
    t("card_printer", DeviceKind::Printer, None),
    t("printer3d", DeviceKind::Other, Some(Special::Printer3d)),
    t("laser", DeviceKind::Other, Some(Special::Laser)),
    t("cnc", DeviceKind::Other, Some(Special::Cnc)),
    t("serial", DeviceKind::Other, Some(Special::Serial)),
    t("document_scanner", DeviceKind::Scanner, None),
    t("film_scanner", DeviceKind::Scanner, None),
    t("overhead_scanner", DeviceKind::Scanner, None),
    t("barcode", DeviceKind::Input, Some(Special::Barcode)),
    t("mirrorless", DeviceKind::StillCamera, None),
    t("action_cam", DeviceKind::StillCamera, None),
    t("capture", DeviceKind::Webcam, None),
    t("meeting_bar", DeviceKind::Webcam, None),
    t("ptz_cam", DeviceKind::Webcam, None),
    t("microscope", DeviceKind::Webcam, None),
    t("medical_camera", DeviceKind::Webcam, None),
    t("stick", DeviceKind::Storage, None),
    t("ssd", DeviceKind::Storage, None),
    t("disk", DeviceKind::Storage, None),
    t("card_reader", DeviceKind::Storage, None),
    t("dvd_drive", DeviceKind::Storage, None),
    t("microphone", DeviceKind::Audio, None),
    t("headset", DeviceKind::Audio, None),
    t("speakers", DeviceKind::Audio, None),
    t("speakerphone", DeviceKind::Audio, None),
    t("sound_card", DeviceKind::Audio, None),
    t("mixer", DeviceKind::Audio, None),
    t("midi", DeviceKind::Other, Some(Special::Midi)),
    t("mouse", DeviceKind::Input, None),
    t("keyboard", DeviceKind::Input, None),
    t("tablet", DeviceKind::Input, Some(Special::Tablet)),
    t("deck", DeviceKind::Input, Some(Special::Deck)),
    t("presenter", DeviceKind::Input, None),
    t("controller", DeviceKind::Input, Some(Special::Controller)),
    t("sim_rig", DeviceKind::Input, Some(Special::SimRig)),
    t("vr", DeviceKind::Other, Some(Special::Vr)),
    t("ethernet", DeviceKind::Other, None),
    t("modem", DeviceKind::Other, None),
    t("radio", DeviceKind::Other, Some(Special::Radio)),
    t("license_key", DeviceKind::Other, Some(Special::LicenseKey)),
    t("smart_card", DeviceKind::Other, None),
    t("fingerprint", DeviceKind::Other, None),
    t("security_key", DeviceKind::Other, None),
    t("phone", DeviceKind::StillCamera, None),
    t("color_probe", DeviceKind::Other, None),
    t("ups", DeviceKind::Other, Some(Special::Ups)),
    t("dock", DeviceKind::Other, None),
    t("usb_hub", DeviceKind::Other, None),
];

/// Il tipo scelto, solo se va d'accordo con il comportamento scelto: chi cambia
/// il secondo (per esempio da terminale) lascia perdere il primo.
pub fn chosen(id: Option<&str>, kind: Option<DeviceKind>) -> Option<&'static DeviceType> {
    TYPES.iter().find(|t| Some(t.id) == id && Some(t.kind) == kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_type_needs_its_own_kind() {
        assert_eq!(chosen(Some("license_key"), Some(DeviceKind::Other)).and_then(|t| t.special), Some(Special::LicenseKey));
        assert!(chosen(Some("license_key"), Some(DeviceKind::Printer)).is_none());
        assert!(chosen(Some("license_key"), None).is_none());
        assert!(chosen(Some("di una versione futura"), Some(DeviceKind::Other)).is_none());
        let mut ids: Vec<_> = TYPES.iter().map(|t| t.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), TYPES.len());
    }
}
