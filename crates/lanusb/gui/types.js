// LanUSB · i tipi precisi di dispositivo da scegliere a mano, per gruppo.
// Ogni riga: identificativo (come in lanusb-core/src/types.rs), comportamento,
// modellino, nome. I tipi di base (KIND) stanno in cima al loro gruppo.
'use strict';

const TYPE_GROUPS = () => [
  [L('Stampa', 'Printing'), 'printer', [
    ['photo_printer', 'printer', 'photo_printer', L('Stampante fotografica', 'Photo printer')],
    ['mfp', 'printer', 'hp_mfp', L('Multifunzione', 'Multifunction printer')],
    ['large_format', 'printer', 'canon_large', L('Grande formato e plotter', 'Large format and plotter')],
    ['label_printer', 'printer', 'label_printer', L('Stampante di etichette', 'Label printer')],
    ['receipt_printer', 'printer', 'receipt_printer', L('Stampante di scontrini', 'Receipt printer')],
    ['card_printer', 'printer', 'card_printer', L('Stampante di tessere', 'Card printer')],
  ]],
  [L('Officina', 'Workshop'), '', [
    ['printer3d', 'other', 'printer3d', L('Stampante 3D', '3D printer')],
    ['laser', 'other', 'laser', L('Incisore laser', 'Laser engraver')],
    ['cnc', 'other', 'cnc', L('Fresa CNC', 'CNC mill')],
    ['serial', 'other', 'serial', L('Porta seriale, Arduino', 'Serial port, Arduino')],
  ]],
  [L('Scansione', 'Scanning'), 'scanner', [
    ['document_scanner', 'scanner', 'epson_doc', L('Scanner per documenti', 'Document scanner')],
    ['film_scanner', 'scanner', 'nikon_coolscan', L('Scanner per pellicole', 'Film scanner')],
    ['overhead_scanner', 'scanner', 'overhead_scan', L('Scanner dall’alto', 'Overhead scanner')],
    ['barcode', 'input', 'barcode_gun', L('Lettore di codici a barre', 'Barcode reader')],
  ]],
  [L('Foto e video', 'Photo and video'), 'webcam still_camera', [
    ['mirrorless', 'still_camera', 'mirrorless', L('Fotocamera mirrorless', 'Mirrorless camera')],
    ['action_cam', 'still_camera', 'action_cam', L('Action cam', 'Action camera')],
    ['capture', 'webcam', 'capture', L('Scheda di acquisizione', 'Capture card')],
    ['meeting_bar', 'webcam', 'meeting_bar', L('Barra per videoconferenze', 'Video conference bar')],
    ['ptz_cam', 'webcam', 'ptz_cam', L('Telecamera motorizzata', 'PTZ camera')],
    ['microscope', 'webcam', 'microscope', L('Microscopio USB', 'USB microscope')],
    ['medical_camera', 'webcam', 'medical_camera', L('Telecamera medica o dentale', 'Medical or dental camera')],
  ]],
  [L('Dischi e memorie', 'Disks and storage'), 'storage', [
    ['stick', 'storage', 'storage', L('Chiavetta USB', 'USB stick')],
    ['ssd', 'storage', 'samsung_t7', L('SSD portatile', 'Portable SSD')],
    ['disk', 'storage', 'disk', L('Disco esterno', 'External disk')],
    ['card_reader', 'storage', 'card_reader', L('Lettore di schede SD', 'SD card reader')],
    ['dvd_drive', 'storage', 'dvd_drive', L('Lettore CD, DVD o Blu‑ray', 'CD, DVD or Blu‑ray drive')],
  ]],
  [L('Suono', 'Sound'), 'audio', [
    ['microphone', 'audio', 'microphone', L('Microfono', 'Microphone')],
    ['headset', 'audio', 'headset', L('Cuffie', 'Headset')],
    ['speakers', 'audio', 'usb_speakers', L('Altoparlanti', 'Speakers')],
    ['speakerphone', 'audio', 'speakerphone', L('Vivavoce', 'Speakerphone')],
    ['sound_card', 'audio', 'audio', L('Scheda audio', 'Audio interface')],
    ['mixer', 'audio', 'usb_mixer', L('Mixer', 'Mixer')],
    ['midi', 'other', 'midi_keys', L('Tastiera o strumento MIDI', 'MIDI keyboard or instrument')],
  ]],
  [L('Mouse, tastiere e giochi', 'Mice, keyboards and gaming'), 'input', [
    ['mouse', 'input', 'mouse', L('Mouse', 'Mouse')],
    ['keyboard', 'input', 'keyboard', L('Tastiera', 'Keyboard')],
    ['tablet', 'input', 'pen_tablet', L('Tavoletta grafica', 'Drawing tablet')],
    ['deck', 'input', 'stream_deck', L('Tastierino programmabile', 'Macro keypad')],
    ['presenter', 'input', 'presenter', L('Telecomando per presentazioni', 'Presentation remote')],
    ['controller', 'input', 'controller', L('Controller', 'Game controller')],
    ['sim_rig', 'input', 'sim_rig', L('Volante, pedali o joystick', 'Wheel, pedals or joystick')],
    ['vr', 'other', 'vr', L('Visore VR', 'VR headset')],
  ]],
  [L('Rete e radio', 'Network and radio'), 'network bluetooth', [
    ['ethernet', 'other', 'ethernet_adapter', L('Scheda di rete via cavo', 'Wired network adapter')],
    ['modem', 'other', 'wifi_stick', L('Modem 4G o 5G', '4G or 5G modem')],
    ['radio', 'other', 'sdr_stick', L('Radio Zigbee, Z‑Wave o SDR', 'Zigbee, Z‑Wave or SDR radio')],
  ]],
  [L('Sicurezza', 'Security'), '', [
    ['license_key', 'other', 'license_key', L('Chiave di licenza', 'License key')],
    ['smart_card', 'other', 'smartcard_reader', L('Lettore di smart card', 'Smart card reader')],
    ['fingerprint', 'other', 'smartcard_reader', L('Lettore di impronte', 'Fingerprint reader')],
    ['security_key', 'other', 'security_key', L('Chiave di sicurezza (FIDO)', 'Security key (FIDO)')],
  ]],
  [L('Altro', 'Other'), 'other', [
    ['phone', 'still_camera', 'phone', L('Telefono o tablet', 'Phone or tablet')],
    ['color_probe', 'other', 'color_probe', L('Calibratore di colore', 'Colour calibrator')],
    ['ups', 'other', 'ups', L('Gruppo di continuità', 'UPS')],
    ['dock', 'other', 'dock', L('Docking station', 'Docking station')],
    ['usb_hub', 'other', 'usb_hub', L('Hub USB', 'USB hub')],
  ]],
];
let typeMemo = null;
/** Per identificativo: comportamento, modellino e nome. */
const devTypes = () => (typeMemo = typeMemo || Object.fromEntries(TYPE_GROUPS().flatMap(([, , l]) => l.map(([id, kind, model, name]) => [id, { kind, model, name }]))));
/** Il comportamento di una voce dell'elenco: «printer» oppure «printer:label_printer». */
const typeKind = (v) => v.split(':')[0];

/** L'elenco dei tipi: riconosciuto, poi i gruppi. */
function typeSelect(d, st) {
  const cur = st.kind_override ? ((devTypes()[st.device_type] || {}).kind === st.kind_override ? `${st.kind_override}:${st.device_type}` : st.kind_override) : '';
  const opt = (v, n) => `<option value="${v}" ${v === cur ? 'selected' : ''}>${esc(n)}</option>`;
  return `<select name="kind">${opt('', L('Riconosciuto', 'Detected') + (cur ? '' : ` (${kindText(d)})`))}${TYPE_GROUPS().map(([g, base, l]) => `<optgroup label="${esc(g)}">${base.split(' ').filter(Boolean).map((k) => opt(k, k === 'other' ? L('Altro dispositivo', 'Other device') : KIND[k])).join('')}${l.map(([id, k, , n]) => opt(`${k}:${id}`, n)).join('')}</optgroup>`).join('')}</select>`;
}
