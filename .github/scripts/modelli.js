// Modellini 3D: ogni modello di gui/models.js deve avere almeno un dispositivo
// che lo mostra, e i dispositivi noti devono mostrare quello giusto.
//   node .github/scripts/modelli.js
const fs = require('fs'), path = require('path');
const src = fs.readFileSync(path.join(__dirname, '../../crates/lanusb/gui/models.js'), 'utf8');
const no = () => {}, doc = { addEventListener: no, documentElement: { addEventListener: no } };
// I tipi da scegliere a mano: gli stessi nell'interfaccia e nel server, con un modello che esiste.
const TYPES = new Function('L', `${fs.readFileSync(path.join(__dirname, '../../crates/lanusb/gui/types.js'), 'utf8')}; return devTypes();`)((it) => it);
const M3 = new Function('document', 'devTypes', `${src}; return M3;`)(doc, () => TYPES);
const CASES = `
printer|DNP DS620|dnp
printer|DS-820|dnp
printer|EPSON SL-D800 Series|surelab
printer|SureLab D700|surelab
printer|Kodak 6850|kodak68
printer|Kodak 6900 Printer|kodak69
printer|DNP DS-RX1HS|photo_printer
printer|EPSON SL-D3000|lab_printer
printer|Stampante qualunque|printer
printer|Canon imagePROGRAF PRO-1000|canon_pro
printer|Canon PIXMA PRO-200|canon_pro
printer|Canon imagePROGRAF PRO-300|canon_pro
printer|Canon imagePROGRAF TM-300|canon_large
printer|Canon imagePROGRAF PRO-4100|canon_large
printer|Canon imagePROGRAF GP-2000|canon_large
printer|Canon SELPHY CP1500|canon_selphy
printer|SELPHY CP910@04a9-327a|canon_selphy
printer|Canon i-SENSYS MF643Cdw|canon_laser
printer|LBP6030@04a9-27d2|canon_laser
printer|HP DesignJet T650|hp_designjet
printer|HP LaserJet Pro M404dn|hp_laser
printer|HP Color LaserJet MFP M283fdw|hp_mfp
printer|HP OfficeJet Pro 9010|hp_inkjet
printer|HP Smart Tank 7300|hp_inkjet
printer|EPSON SC-P900 Series|epson_photo
printer|EPSON SureColor P700|epson_photo
printer|EPSON SC-P6000 Series|epson_large
printer|EPSON SureColor T3170|epson_large
printer|EPSON ET-8550 Series|epson_ecotank
printer|EPSON L805 Series|epson_ecotank
printer|Brother HL-L2350DW|brother_laser
printer|Brother QL-820NWB|label_printer
printer|ZTC ZD421|label_printer
printer|DYMO LabelWriter 450|label_printer
printer|EPSON TM-T20III|receipt_printer
printer|Star TSP143|receipt_printer
printer|Evolis Primacy 2|card_printer
printer|Zebra ZC300|card_printer
printer|Mitsubishi CP-D90DW|mitsubishi_photo
printer|Citizen CX-02|citizen_photo
printer|Citizen CY-02|citizen_photo
printer|HiTi P525L|hiti_photo
printer|FUJIFILM Frontier DE100|fuji_lab
printer|DX100|fuji_lab
printer|Sinfonia CHC-S6145|sinfonia_photo
printer|FUJIFILM ASK-300|sinfonia_photo
printer|RICOH IM C3000|office_copier
printer|KYOCERA TASKalfa 2553ci|office_copier
scanner|EPSON Perfection V600 Photo|epson_v600
scanner|EPSON Perfection V850|epson_v600
scanner|EPSON Expression 12000XL|epson_a3
scanner|EPSON DS-530|epson_doc
scanner|EPSON FastFoto FF-680W|epson_doc
scanner|LS-50 ED@04b0-4001|nikon_coolscan
scanner|Nikon SUPER COOLSCAN 9000|nikon_coolscan
scanner|CanoScan LiDE 300|canon_lide
scanner|CanoScan 9000F Mark II|canon_scan9000
scanner|Canon DR-C225|canon_dr
scanner|HP ScanJet Pro 2500 f1|hp_scanjet
scanner|ScanSnap iX1500|scansnap
scanner|fi-7160@04c5-132e|scansnap
scanner|ScanSnap SV600|overhead_scan
scanner|OpticFilm 8200i@07b3-130d|plustek_film
scanner|Noritsu LS-600|noritsu_ls
scanner|Noritsu HS-1800|noritsu_hs
scanner|SnapScan 1212U@06bd-0001|agfa_scan
scanner|IRIScan Book 5|portable_scan
scanner|Kodak Slide N SCAN|film_digitizer
scanner|Scanner generico|scanner
webcam|HD Pro Webcam C920@046d-082d|logi_c920
webcam|Logitech BRIO|logi_brio
webcam|Logitech StreamCam|streamcam
webcam|Razer Kiyo|razer_kiyo
webcam|Elgato Facecam|elgato_facecam
webcam|Cam Link 4K@0fd9-0066|capture
webcam|USB3.0 HDMI Capture|capture
webcam|OBSBOT Tiny 2|ptz_cam
webcam|Logitech MeetUp|meeting_bar
webcam|Futudent proCam|medical_camera
webcam|USB Microscope|microscope
webcam|Integrated Camera|webcam
still_camera|Canon EOS 5D Mark IV|still_camera
still_camera|Canon EOS R6|mirrorless
still_camera|ILCE-7M4@054c-0d9f|mirrorless
still_camera|NIKON D750@04b0-0437|still_camera
still_camera|GoPro HERO12|action_cam
storage|Samsung PSSD T7|samsung_t7
storage|Samsung PSSD T7 Shield|samsung_shield
storage|PSSD T9@04e8-61fd|samsung_t9
storage|SanDisk Extreme SSD|sandisk_extreme
storage|SanDisk Extreme 55AE|sandisk_extreme
storage|SanDisk Extreme Pro 55AF|sandisk_pro
storage|SanDisk Extreme|storage
storage|SanDisk Ultra USB 3.0|storage
storage|SanDisk Cruzer Blade|storage
storage|Crucial X9 Pro SSD|crucial_x9
storage|CT1000X8SSD9@0634-5602|crucial_x9
storage|Crucial X6 Portable SSD|crucial_x6
storage|WD My Passport SSD|wd_passport_ssd
storage|My Passport 25E2@1058-25e2|wd_passport
storage|Elements 25A2@1058-25a2|wd_elements
storage|My Book 25EE@1058-25ee|wd_mybook
storage|WD_BLACK P10 Game Drive|wd_game
storage|Kingston XS1000|kingston_xs
storage|DataTraveler 3.0@0951-1666|storage
storage|Lexar SL500 SSD|lexar_sl
storage|LaCie Rugged USB-C|lacie_rugged
storage|LaCie Portable SSD|lacie_ssd
storage|One Touch SSD@0bc2-ab6b|seagate_ssd
storage|Seagate Expansion|seagate_expansion
storage|Expansion Desk@0bc2-3343|seagate_desktop
storage|Backup+ Hub@0bc2-ab38|seagate_desktop
storage|One Touch HDD@0bc2-ac30|seagate_onetouch
storage|Toshiba External USB 3.0|toshiba_canvio
storage|Transcend StoreJet 25M3|transcend_storejet
storage|ADATA HD710 Pro|adata_rugged
storage|RTL9210B-CG|nvme_box
storage|ASM105x SATA bridge|hdd_dock
storage|USB3.0 Card Reader|card_reader
storage|Portable Super Multi DVD Drive|dvd_drive
storage|Disco esterno|disk
audio|Yeti Stereo Microphone|blue_yeti
audio|Blue Snowball|snowball
audio|Shure MV7|shure_mv7
audio|Shure MV5|shure_mv5
audio|RODE NT-USB|rode_nt
audio|HyperX QuadCast S|quadcast
audio|Elgato Wave:3|elgato_wave
audio|AT2020USB+|at2020
audio|USB Microphone|microphone
audio|Logitech H390 USB Headset|headset
audio|HyperX Cloud II|headset
audio|Jabra SPEAK 510 USB|speakerphone
audio|FiiO K5 Pro DAC|dac
audio|RODECaster Pro|usb_mixer
audio|Creative Pebble|usb_speakers
audio|Scarlett 2i2 USB|audio
input|Logitech Spotlight Presenter|presenter
input|USB Optical Mouse|mouse
input|USB Keyboard|keyboard
network|802.11ac NIC|wifi_stick
network|USB 10/100/1000 LAN|ethernet_adapter
network|Scheda di rete|network
bluetooth|Bluetooth Radio|bt_nano
other|USB3.0 Hub|usb_hub
other|USB-C Dock|dock
other|YubiKey 5 NFC|security_key
other|ACR39U ICC Reader|smartcard_reader
other|i1Display Pro|color_probe
other|SpyderX@085c-0a00|color_probe
other|Smart-UPS 750|ups
other|Aggeggio|other
other+controller|Wireless Controller@054c-09cc|ps4
other+controller|DualSense Wireless Controller|ps5
other+controller|Xbox Elite Series 2@045e-0b00|xbox_elite
other+controller|Xbox Controller@045e-0b12|xbox_one
other+controller|Pro Controller@057e-2009|switch_pro
other+controller|8BitDo Arcade Stick|arcade_stick
other+controller|Generic Gamepad|controller
other+sim_rig|Thrustmaster T.16000M|flight_stick
other+sim_rig|Logitech G29 Driving Force|sim_rig
other+vr|Valve Index|vr
other+printer3d|Prusa MK4|printer3d
other+laser|xTool D1|laser
other+cnc|Shapeoko|cnc
other+serial|CH340|serial
other+license_key|Sentinel HL|license_key
other+midi|Launchkey Mini|midi_keys
other+tablet|Wacom Intuos S|pen_tablet
other+tablet|Wacom Cintiq 16|pen_display
other+deck|Stream Deck MK.2|stream_deck
other+barcode|Barcode Scanner|barcode_gun
other+ups|Back-UPS|ups
other+radio|RTL2838UHIDIR|sdr_stick
`.trim().split('\n').map((l) => l.split('|'));
const seen = new Set(['phone', 'bluetooth']); let bad = 0;
if (M3.which({ key: 'tel-1' }) !== 'phone') { bad += 1; console.log('KO telefono'); }
for (const [k, nk, want] of CASES) {
  const [kind, special] = k.split('+'), [name, id] = nk.split('@'), got = M3.which({ kind, special, name, key: id ? `${id}-bus-1` : '????-????-bus-1' });
  seen.add(got); if (got !== want) { bad += 1; console.log(`KO ${k} «${name}»: ${got}, atteso ${want}`); }
}
for (const n of M3.names) if (!seen.has(n)) { bad += 1; console.log(`KO ${n}: nessun dispositivo lo mostra`); }
for (const n of M3.names) if (!M3.center[n]) { bad += 1; console.log(`KO ${n}: manca in CENTER, rilancia packaging/grafica/centro.py`); }
for (const n of seen) if (!M3.names.includes(n)) { bad += 1; console.log(`KO ${n}: modello che non esiste`); }
const rust = Object.fromEntries([...fs.readFileSync(path.join(__dirname, '../../crates/lanusb-core/src/types.rs'), 'utf8').matchAll(/^ {4}t\("(\w+)", DeviceKind::(\w+)/gm)].map((m) => [m[1], m[2].replace(/\B[A-Z]/g, '_$&').toLowerCase()]));
for (const [id, t] of Object.entries(TYPES)) if (rust[id] !== t.kind || !M3.names.includes(t.model)) { bad += 1; console.log(`KO tipo ${id}: server ${rust[id]}, interfaccia ${t.kind}, modello ${t.model}`); }
if (Object.keys(rust).length !== Object.keys(TYPES).length) { bad += 1; console.log('KO tipi diversi tra server e interfaccia'); }
// Pagina «Strumenti»: ogni voce ha la sua icona.
const kit = fs.readFileSync(path.join(__dirname, '../../crates/lanusb/gui/kit.js'), 'utf8'), icons = new Function(`return {${/KIT_IC = \{([\s\S]*?)\n\};/.exec(kit)[1]}}`)(), tools = [...kit.matchAll(/^\s+\['(\w+)', /gm)].map((m) => m[1]);
if (tools.length < 10) { bad += 1; console.log('KO strumenti non trovati in kit.js'); }
for (const n of tools) if (!icons[n]) { bad += 1; console.log(`KO strumento ${n}: manca l'icona`); }
console.log(bad ? `Modellini: ${bad} problemi.` : `Modellini: OK (${M3.names.length} modelli, ${CASES.length} dispositivi).`); process.exit(bad ? 1 : 0);
