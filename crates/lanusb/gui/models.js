// LanUSB · modellini 3D dei dispositivi. Senza una foto del produttore la
// scheda mostra un modello nostro (packaging/grafica/modelli.py): /m3/<nome>.webp
// da fermo e /m3/<nome>-giro.webp con il giro completo in una striscia. Girano
// al passaggio del mouse; nelle impostazioni si ruotano trascinando.
'use strict';

const M3 = (() => {
  const TURN = 30;                                        // fotogrammi del giro
  const NAMES = 'dnp surelab kodak68 kodak69 photo_printer lab_printer printer scanner webcam medical_camera still_camera storage disk license_key audio microphone keyboard mouse controller sim_rig vr printer3d laser cnc bluetooth network serial phone other canon_pro canon_large canon_selphy canon_laser hp_designjet hp_laser hp_mfp hp_inkjet epson_photo epson_large epson_ecotank brother_laser label_printer receipt_printer card_printer mitsubishi_photo citizen_photo hiti_photo fuji_lab sinfonia_photo office_copier epson_v600 epson_a3 epson_doc nikon_coolscan canon_lide canon_scan9000 canon_dr hp_scanjet scansnap plustek_film noritsu_ls noritsu_hs agfa_scan overhead_scan portable_scan barcode_gun film_digitizer ps4 ps5 xbox_one xbox_elite switch_pro arcade_stick flight_stick blue_yeti snowball shure_mv7 shure_mv5 rode_nt quadcast elgato_wave at2020 logi_c920 logi_brio streamcam razer_kiyo elgato_facecam ptz_cam meeting_bar headset speakerphone dac usb_mixer midi_keys usb_speakers usb_hub dock samsung_t7 samsung_shield samsung_t9 sandisk_extreme sandisk_pro crucial_x9 crucial_x6 wd_passport_ssd kingston_xs lexar_sl lacie_ssd seagate_ssd nvme_box wd_elements wd_passport seagate_expansion seagate_onetouch toshiba_canvio lacie_rugged transcend_storejet adata_rugged wd_game wd_mybook seagate_desktop hdd_dock card_reader capture dvd_drive pen_tablet pen_display stream_deck ethernet_adapter wifi_stick bt_nano security_key ups smartcard_reader color_probe microscope presenter sdr_stick action_cam mirrorless'.split(' ');

  // La marca dal codice USB del produttore: molti dispositivi non la dicono nel nome.
  const BRANDS = { '03f0': 'hp', '04a9': 'canon', '04b8': 'epson', '04b0': 'nikon', '04c5': 'scansnap', '05ca': 'ricoh', '1083': 'canon', '04f9': 'brother', '06bd': 'agfa', '07b3': 'plustek', '040a': 'kodak', '1343': 'dnp', '1452': 'dnp', '06d3': 'mitsubishi', '0d16': 'hiti', '10ce': 'sinfonia', '2574': 'noritsu', '0a5f': 'zebra', '0922': 'dymo', '0519': 'star micronics', '045e': 'microsoft', '054c': 'sony', '057e': 'nintendo', '046d': 'logitech', '1532': 'razer', '0fd9': 'elgato', '14ed': 'shure', '19f7': 'rode', 'b58e': 'blue', '0951': 'kingston', '0909': 'audio-technica', '04e8': 'samsung', '0781': 'sandisk', '0634': 'crucial', 'c0a9': 'crucial', '1058': 'wd', '0bc2': 'seagate', '0480': 'toshiba', '059f': 'lacie', '8564': 'transcend', '125f': 'adata', '056a': 'wacom', '1050': 'yubikey', '051d': 'apc', '0765': 'x-rite', '085c': 'datacolor', '2672': 'gopro' };
  // Per ogni tipo, la prima regola che combacia. Il testo è «marca nome vid:pid».
  const PHOTO = [
    [/\bds-?[68]20/, 'dnp'], [/sure\s?lab|\b(sl-?)?d[78]00\b/, 'surelab'], [/\bkodak\b.*\b69\d\d\b/, 'kodak69'], [/\bkodak\b.*\b(68\d\d|605|70\d\d)\b/, 'kodak68'],
    [/selphy|\bcp-?(1[35]00|1000|9[01]0|8[012]0|7\d\d)\b.*canon|canon.*\bcp-?(1[35]00|1000|9[01]0|8[012]0|7\d\d)\b/, 'canon_selphy'], [/mitsubishi|\bcp-?(d\d|k60|m1|w5|98|95)/, 'mitsubishi_photo'], [/\bcitizen\b|\bc[xyzw]-?0?[12]w?\b/, 'citizen_photo'], [/hiti\b|\bp5[12]\dl?\b/, 'hiti_photo'],
    [/sinfonia|shinko|\bchc-|\bs(2145|1245|6145|6245|2245)\b|\bask-?\d{3,4}/, 'sinfonia_photo'], [/\bdx-?100\b|\bde-?100\b|frontier/, 'fuji_lab'], [/\b(dnp|ds-?(40|80|rx)|qw-?410|rx-?1)/, 'photo_printer'], [/sl-?d\d|minilab/, 'lab_printer'],
  ];
  const RULES = {
    printer: [...PHOTO,
      [/evolis|fargo|\b(hdp|dtc)\d{3,4}|primacy|zenius|badgy|\bzc\d{2,3}\b|magicard|card printer/, 'card_printer'], [/\btm-(?!\d{3}\b)[tmupl]|\btm[ -]?(t|m|u)\d|\btsp\d|star micronics|receipt|\bpos-?\d{2}|bixolon|xprinter/, 'receipt_printer'], [/zebra|dymo|labelwriter|\bql-?\d{3}|\bpt-?[a-z]?\d{3}|\btd-?\d{4}|\bz[dtmp]\d{3}|\bgk4\d\d|munbyn|rollo|label/, 'label_printer'],
      [/canon.*(\btm-?\d{3}|\bta-?\d{2}|\btx-?\d{4}|\bgp-?\d{3,4}|\bpro-?[2-6][016]00|\bpro-?[2-6]000|ipf\d{3})|imageprograf (?!pro-?(1000|1100|300|310))/, 'canon_large'], [/imageprograf|pixma pro|canon.*\bpro-?(1000|1100|300|310|200|100s?|10s?|1)\b/, 'canon_pro'],
      [/i-?sensys|imageclass|imagerunner|canon.*\b(mf|lbp)-?\d/, 'canon_laser'], [/designjet|latex/, 'hp_designjet'], [/laser\s?jet.*(mfp|m1\d\d\dn?f|m[24]\d\d(fdw|fdn|dw?f|sdn)|flow)|(color )?laser mfp/, 'hp_mfp'], [/laser\s?jet|hp.*\blaser\b/, 'hp_laser'], [/(\bhp\b|hewlett).*(smart ?tank|office\s?jet|desk\s?jet|envy|photosmart|ink ?tank|tango)|office\s?jet|desk\s?jet|smart ?tank/, 'hp_inkjet'],
      [/sure\s?color.*(p[5-9]\d\d\b|p400)|sc-p([4-9]00)\b|stylus photo|\br[23]\d{3}\b.*epson|\bxp-?(1[05]\d\d\d|9\d\d)\b/, 'epson_photo'], [/sure\s?color|\bsc-?[ptsf]\d|stylus pro/, 'epson_large'], [/ecotank|\bet-?\d{4}|\bl\d{3,5}\b.*epson|epson.*\b(l\d{3,5}|xp-?\d{3,4}|wf-?\w?\d{3,4})\b/, 'epson_ecotank'],
      [/brother|\b(hl|dcp|mfc)-?l?\d/, 'brother_laser'], [/ricoh|kyocera|xerox|sharp|konica|bizhub|toshiba|lexmark|oki\b|versalink|taskalfa|aficio|\bim c\d/, 'office_copier']],
    scanner: [
      [/perfection v|\bgt-?[xf]\d/, 'epson_v600'], [/expression|\b1[0-3]000xl/, 'epson_a3'], [/epson.*(\bds-?\d|\bes-?\d|fastfoto|\bff-?\d|\brr-?\d)|workforce ds/, 'epson_doc'], [/coolscan|\bls-?(40|50|4000|5000|8000|9000|2000|30)\b|super coolscan/, 'nikon_coolscan'], [/noritsu.*\bhs|\bhs-?1800/, 'noritsu_hs'], [/noritsu|\bls-?(600|1100)\b/, 'noritsu_ls'],
      [/\blide\b/, 'canon_lide'], [/canoscan|\b[89][0-9]00f\b/, 'canon_scan9000'], [/imageformula|canon.*\b(dr-?[a-z]?|r|p)-?\d/, 'canon_dr'], [/scan\s?jet|\bhp\b/, 'hp_scanjet'], [/scansnap sv|\bsv600|czur|overhead|document camera/, 'overhead_scan'], [/scansnap|\bfi-?\d{4}|\bix\d{3,4}|avision|\bads-?\d{4}/, 'scansnap'], [/opticfilm|reflecta|pacific image|primefilm|crystalscan/, 'plustek_film'],
      [/snapscan|\bagfa/, 'agfa_scan'], [/kodak.*(scanza|slide)|film (scan|digit)|slide/, 'film_digitizer'], [/iris|doxie|docketport|portable|mobile/, 'portable_scan'], [/\bdr-?\d{4}|document/, 'canon_dr'], [/epson/, 'epson_v600'], [/canon/, 'canon_lide'], [/plustek/, 'epson_v600']],
    webcam: [
      [/futudent|procam|intraoral|dental|endoscop/, 'medical_camera'], [/microscop|dino-?lite/, 'microscope'], [/\bbrio\b/, 'logi_brio'], [/streamcam/, 'streamcam'], [/kiyo/, 'razer_kiyo'], [/facecam/, 'elgato_facecam'], [/capture|cam link|game ?capture|hd60|hdmi|\buhd60|live gamer|ms21\d\d|grabber|video grab/, 'capture'], [/meetup|rally bar|meeting|jabra panacast|poly studio|owl/, 'meeting_bar'], [/ptz|obsbot|link|tracking|rally|bcc950|conference/, 'ptz_cam'],
      [/gopro|action|\bhero ?\d/, 'action_cam'], [/eos webcam|imaging edge|cam engine/, 'mirrorless'], [/logitech|\bc(9[0-9]{2}|270|310|505|615)e?\b/, 'logi_c920']],
    still_camera: [[/gopro|osmo|insta360|action|\bhero ?\d/, 'action_cam'], [/\b(ilce|alpha|eos r|eos m|z ?[5-9]\b|z ?[3-8]0\b|x-[tseh]\d|gfx|lumix|dc-|om-d|e-m\d|sigma fp|leica)|sony/, 'mirrorless']],
    storage: [
      [/card ?reader|sd reader|multi-?card|\bsd\/mmc|microsd|cfexpress|compact ?flash|mass storage controller|lettore di schede/, 'card_reader'], [/dvd|blu-?ray|cd-?rw|optical|bd-?re/, 'dvd_drive'],
      [/t7 shield|t7shield/, 'samsung_shield'], [/samsung.*\bt9\b|pssd t9/, 'samsung_t9'], [/samsung.*\b(t[1357]|x5)\b|pssd|samsung.*portable ssd/, 'samsung_t7'], [/sandisk.*extreme pro|extreme pro.*ssd/, 'sandisk_pro'], [/sandisk.*(extreme|portable).*(ssd|5[0-9a-f]{3})|(sandisk|extreme) (portable )?ssd|extreme ssd/, 'sandisk_extreme'],
      [/crucial.*x[68]\b|\bx[68] (portable )?ssd/, 'crucial_x6'], [/crucial|\bx(9|10)( pro)?\b.*ssd/, 'crucial_x9'], [/passport.*ssd/, 'wd_passport_ssd'], [/p10|\bp40|\bp50|wd.?black|game drive/, 'wd_game'], [/my ?book|(wd|western).*desktop|elements desktop|easystore desktop/, 'wd_mybook'], [/passport/, 'wd_passport'], [/(wd|western).*(elements|easystore|\b25[0-9a-f]{2}\b)|^elements|\belements\b/, 'wd_elements'],
      [/\bxs[12]000|kingston.*ssd/, 'kingston_xs'], [/lexar.*(ssd|sl\d|es\d)|\bsl[256]00\b/, 'lexar_sl'], [/lacie.*(ssd|portable)|rugged ssd/, 'lacie_ssd'], [/lacie|rugged/, 'lacie_rugged'], [/seagate.*(ssd|ultra compact)|one ?touch ssd|barracuda fast/, 'seagate_ssd'], [/seagate.*(desk|hub|backup\+ hub)|expansion desk|expansion hdd|backup\+ hub/, 'seagate_desktop'], [/one ?touch|backup ?(\+|plus)|ultra touch|\bbup\b/, 'seagate_onetouch'], [/expansion|seagate/, 'seagate_expansion'],
      [/canvio|toshiba.*(external|hdd|usb 3\.0)|stor\.?e\b/, 'toshiba_canvio'], [/storejet|transcend.*(25|esd|ssd|hdd)/, 'transcend_storejet'], [/adata.*(h[dmv]\d|s[ce]\d|sd\d)|\bhd(330|650|680|710|830)/, 'adata_rugged'], [/nvme|rtl9210|jms58[13]|asm236[24]|m\.2/, 'nvme_box'], [/dock|asm1[01]5\d|asmt|jms5[67]\d|sata|ide\b|bridge/, 'hdd_dock'],
      [/ssd|solid state/, 'samsung_t7'], [/hdd|hard ?dis[ck]|portable/, 'disk'], [/ultra|cruzer|stick|flash|datatraveler|\bpen|usb 3|sandisk|jump ?drive|blade|dual drive|fit\b|bar plus/, 'storage']],
    audio: [
      [/yeti/, 'blue_yeti'], [/snowball/, 'snowball'], [/\bmv ?7/, 'shure_mv7'], [/\bmv ?(5|51|88|i|6)\b|shure/, 'shure_mv5'], [/nt-?usb|podmic|\brode\b.*mic|røde/, 'rode_nt'], [/quadcast|solocast|hyperx.*mic/, 'quadcast'], [/elgato wave|\bwave:? ?[13]|seiren/, 'elgato_wave'], [/\bat(r?)2(02|04|1|5)|audio-technica/, 'at2020'], [/headset|headphone|cuffi|cloud|arctis|blackshark|kraken|barracuda|jabra (evolve|biz)|h\d{3}e?\b|plantronics|voyager|blackwire|earphone|earbud/, 'headset'],
      [/speakerphone|jabra speak|conference|poly sync|powerconf|emeet/, 'speakerphone'], [/mixer|goxlr|rodecaster|podtrak|livetrak|yamaha (ag|mg)|console/, 'usb_mixer'], [/speaker|soundbar|pebble|altoparlant/, 'usb_speakers'], [/\bdac\b|amp\b|fiio|topping|schiit|ifi |dragonfly|sound ?blaster|smsl|hi-?fi/, 'dac'], [/mic\b|microphone|microfon/, 'microphone']],
    input: [
      [/presenter|spotlight|\br[458]00\b|clicker/, 'presenter'], [/barcode|bar code|honeywell|datalogic|symbol|ls2208|scanner/, 'barcode_gun'], [/mouse|trackball/, 'mouse']],
    network: [[/ethernet|gigabit|\blan\b|rtl815\d|ax8817\d|ax88179/, 'ethernet_adapter'], [/wi-?fi|wlan|wireless|802\.11/, 'wifi_stick']],
    bluetooth: [[/./, 'bt_nano']],
    other: [
      [/yubi|security key|titan|fido|solokey|onlykey|nitrokey|u2f/, 'security_key'], [/smart ?card|ccid|\bacr\d|omnikey|card terminal|miniLector|bit4id|cie reader/i, 'smartcard_reader'], [/colorimeter|spyder|i1 ?(display|pro|studio)|colormunki|x-rite|datacolor|calibri|spectro/, 'color_probe'], [/dock|displaylink|thunderbolt|\bd6000|wd1[59]/, 'dock'], [/\bhub\b/, 'usb_hub'], [/wacom one|cintiq|pen display|kamvas|artist/, 'pen_display'], [/ethernet|gigabit|rtl815\d|ax88179/, 'ethernet_adapter'], [/wi-?fi|wlan|802\.11/, 'wifi_stick'], [/bluetooth/, 'bt_nano'], [/capture|hdmi|grabber/, 'capture'], [/microscop/, 'microscope'], [/smart-?ups|back-?ups|\bups\b/, 'ups']],
    // Le categorie speciali riconosciute dal server.
    controller: [[/054c:(05c4|09cc|0ba0)|dualshock ?4|ps4|playstation ?4/, 'ps4'], [/054c:(0ce6|0df2)|dualsense|ps5|playstation ?5/, 'ps5'], [/045e:(02e3|0b00|0b05|0b22)|elite/, 'xbox_elite'], [/045e:|xbox|x-?input|x-?box/, 'xbox_one'], [/057e:(2009|2069)|switch|pro controller/, 'switch_pro'], [/arcade|fight ?stick|hitbox|mixbox|joystick/, 'arcade_stick']],
    sim_rig: [[/arcade|fight ?stick/, 'arcade_stick'], [/hotas|flight|throttle|joystick|yoke|rudder|warthog|\bx5[256]\b|t\.?16000|t-?flight|gladiator|stick/, 'flight_stick']],
    tablet: [[/cintiq|pen display|kamvas|artist|wacom one|movink|display/, 'pen_display'], [/./, 'pen_tablet']],
    deck: [[/./, 'stream_deck']], barcode: [[/./, 'barcode_gun']], ups: [[/./, 'ups']], midi: [[/mixer|goxlr|control surface|nanokontrol|\bdj\b|ddj/, 'usb_mixer'], [/./, 'midi_keys']], radio: [[/./, 'sdr_stick']],
  };
  const pick = (kind, n) => { const r = (RULES[kind] || []).find((x) => x[0].test(n)); return r ? r[1] : ''; };

  // Il modellino giusto: dalla categoria speciale e dal nome, poi dal tipo.
  function which(d) {
    const id = /^([0-9a-f]{4})-([0-9a-f]{4})-/.exec(String(d.key || '')) || [];
    const n = `${BRANDS[id[1]] || ''} ${d.name || ''} ${d.product || ''} ${id[1] ? `${id[1]}:${id[2]}` : ''}`.toLowerCase().trim();
    if (String(d.key || '').startsWith('tel-')) return 'phone';
    const special = d.special && (pick(d.special, n) || (NAMES.includes(d.special) ? d.special : ''));
    if (special) return special;
    const m = pick(d.kind, n) || (NAMES.includes(d.kind) ? '' : pick('other', n)); if (m) return m;
    return d.kind === 'storage' ? 'disk' : d.kind === 'input' ? 'keyboard' : NAMES.includes(d.kind) ? d.kind : 'other';
  }

  const html = (d, cls = '') => { const n = which(d); return `<span class="m3 ${cls}" data-m3="${n}"><img src="/m3/${n}.webp" alt="" draggable="false"></span>`; };

  // Striscia del giro: si scarica la prima volta che serve.
  const strips = {};
  const strip = (n) => (strips[n] = strips[n] || new Promise((ok, no) => { const i = new Image(); i.onload = () => ok(i); i.onerror = () => { delete strips[n]; no(); }; i.src = `/m3/${n}-giro.webp`; }));
  // Fotogramma k del giro, disegnato al posto dell'immagine ferma.
  function show(el, img, k) {
    let c = el.querySelector('canvas');
    if (!c) { c = document.createElement('canvas'); c.width = c.height = img.height; el.append(c); el.classList.add('live'); }
    const x = c.getContext('2d'), s = img.height;
    x.clearRect(0, 0, s, s);
    x.drawImage(img, (((Math.round(k) % TURN) + TURN) % TURN) * s, 0, s, s, 0, 0, s, s);
  }
  const still = (el) => { const c = el.querySelector('canvas'); if (c) c.remove(); el.classList.remove('live'); };

  // Un giro al passaggio sulla scheda.
  const turning = new WeakSet();
  async function spin(el, ms = 1400) {
    if (turning.has(el) || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    turning.add(el);
    const img = await strip(el.dataset.m3).catch(() => null);
    if (!img) { turning.delete(el); return; }
    const t0 = performance.now(), ease = (t) => (t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2);
    const step = (now) => {
      const t = Math.min(1, Math.max(0, (now - t0) / ms));
      if (t < 1 && el.isConnected) { show(el, img, ease(t) * TURN); requestAnimationFrame(step); } else { still(el); turning.delete(el); }
    };
    requestAnimationFrame(step);
  }
  // La pagina si ridisegna da sola: la stessa scheda sotto il mouse non rigira.
  let last = null;
  document.addEventListener('mouseover', (e) => {
    const c = e.target.closest && e.target.closest('[data-card]'), k = c ? c.dataset.card : null;
    if (k === last) return;
    last = k;
    const s = c && c.querySelector('.ico .m3');
    if (s) spin(s);
  });
  document.documentElement.addEventListener('mouseleave', () => { last = null; });
  // Grande, nelle impostazioni: si gira trascinando.
  document.addEventListener('pointerdown', async (e) => {
    const el = e.target.closest && e.target.closest('.m3.big');
    if (!el || turning.has(el)) return;
    e.preventDefault();
    let x = e.clientX, k = Number(el.dataset.at || 0), img = null;
    const move = (m) => { k += (m.clientX - x) / 7; x = m.clientX; el.dataset.at = k; if (img) show(el, img, k); };
    const end = () => { removeEventListener('pointermove', move); removeEventListener('pointerup', end); };
    addEventListener('pointermove', move); addEventListener('pointerup', end);
    img = await strip(el.dataset.m3).catch(() => null);
    if (img) show(el, img, k);
  });
  return { html, which, spin, names: NAMES };
})();
