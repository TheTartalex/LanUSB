//! Stampa su un **formato a misura** con il driver di Windows: le stampanti a
//! rotolo (Epson SureLab, Fujifilm DX) tagliano la carta alla lunghezza
//! chiesta, quindi larghezza, lunghezza e tipo di carta si scrivono nelle
//! impostazioni del lavoro (DEVMODE) in decimi di millimetro. .NET arrotonda
//! ai centesimi di pollice: 102 mm diventerebbero 102,1.
//!
//! Qui anche quello che il driver sa dire della carta ([`extras`]): tipi di
//! carta, misure minime e massime e formati creati dall'utente in Windows.

/// Misura della carta in decimi di millimetro: larghezza del rotolo e lunghezza.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Custom {
    pub w: u16,
    pub h: u16,
}

/// «mm:102x152» o «mm:101.6x152.4»: formato a misura in
/// [`super::print::PrintSettings::media`].
pub fn custom(media: &str) -> Option<Custom> {
    let (w, h) = media.strip_prefix("mm:")?.split_once('x')?;
    let one = |t: &str| t.trim().parse::<f64>().ok().filter(|v| (50.0..=1300.0).contains(v)).map(|v| (v * 10.0).round() as u16);
    Some(Custom { w: one(w)?, h: one(h)? })
}

/// Lo stesso formato con il nome che capisce CUPS.
pub fn cups_name(media: &str) -> Option<String> {
    custom(media).map(|c| format!("Custom.{}x{}mm", f64::from(c.w) / 10.0, f64::from(c.h) / 10.0))
}

/// Dove va l'immagine sulla pagina (x, y, larghezza, altezza) e se va girata:
/// come il resto di LanUSB, riempie ritagliando oppure sta intera.
pub fn place(img: (f64, f64), page: (f64, f64), fill: bool) -> (bool, [f64; 4]) {
    let turn = (img.0 > img.1) != (page.0 > page.1) && (img.0 - img.1).abs() > 0.5;
    let (iw, ih) = if turn { (img.1, img.0) } else { img };
    let (ir, pr) = (iw / ih, page.0 / page.1);
    let (w, h) = if (ir > pr) == fill { (page.1 * ir, page.1) } else { (page.0, page.0 / ir) };
    (turn, [(page.0 - w) / 2.0, (page.1 - h) / 2.0, w, h])
}

#[cfg(windows)]
pub use win::{extras, options, print, size_for};

#[cfg(windows)]
mod win {
    use super::Custom;
    use crate::autoshare::driver::{Choice, DriverOption, Kind};
    use crate::autoshare::print::{FitMode, MediaType, Paper, PrintSettings};
    use std::path::Path;
    use windows_sys::Win32::Foundation::{HANDLE, POINT};
    use windows_sys::Win32::Graphics::Gdi::{CreateDCW, DeleteDC, GetDeviceCaps, DEVMODEW, HDC, LOGPIXELSX, LOGPIXELSY, PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY, PHYSICALWIDTH};
    use windows_sys::Win32::Graphics::GdiPlus as gp;
    use windows_sys::Win32::Graphics::Printing::{ClosePrinter, DocumentPropertiesW, EnumFormsW, OpenPrinterW, FORM_INFO_1W};
    use windows_sys::Win32::Storage::Xps::{AbortDoc, DeviceCapabilitiesW, EndDoc, EndPage, StartDocW, StartPage, DOCINFOW};

    const DM_ORIENTATION: u32 = 0x1;
    const DM_PAPERSIZE: u32 = 0x2;
    const DM_PAPERLENGTH: u32 = 0x4;
    const DM_PAPERWIDTH: u32 = 0x8;
    const DM_COPIES: u32 = 0x100;
    const DM_FORMNAME: u32 = 0x10000;
    const DM_MEDIATYPE: u32 = 0x0200_0000;
    const DM_OUT_BUFFER: u32 = 2;
    const DM_IN_BUFFER: u32 = 8;
    const DMPAPER_USER: i16 = 256;
    const DC_MINEXTENT: u16 = 4;
    const DC_MAXEXTENT: u16 = 5;
    const DC_PAPERS: u16 = 2;
    const DC_ENUMRESOLUTIONS: u16 = 13;
    const DC_PAPERNAMES: u16 = 16;
    const DC_COLORDEVICE: u16 = 32;
    const DM_PRINTQUALITY: u32 = 0x400;
    const DM_COLOR: u32 = 0x800;
    const DM_YRESOLUTION: u32 = 0x2000;
    const DC_MEDIATYPENAMES: u16 = 34;
    const DC_MEDIATYPES: u16 = 35;
    /// Dimensione «pagina» dei TIFF con più immagini.
    const PAGE: windows_sys::core::GUID = windows_sys::core::GUID::from_u128(0x7462dc86_6180_4c7e_8e3f_ee7333a7a483);

    fn w(t: &str) -> Vec<u16> {
        t.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn text(b: &[u16]) -> String {
        String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]).trim().to_string()
    }

    /// Su quale carta: a misura, un formato del driver o quella impostata.
    #[derive(Debug, Clone, Copy)]
    pub enum Size {
        Custom(Custom),
        Driver(i16),
        Default,
    }

    impl Size {
        fn custom(self) -> Option<Custom> {
            match self {
                Self::Custom(c) => Some(c),
                _ => None,
            }
        }
    }

    struct Printer(HANDLE);

    impl Printer {
        fn open(name: &[u16]) -> Result<Self, String> {
            let mut h: HANDLE = std::ptr::null_mut();
            // SAFETY: nome terminato da zero; la maniglia si chiude in Drop.
            if unsafe { OpenPrinterW(name.as_ptr(), &mut h, std::ptr::null()) } == 0 {
                return Err(crate::tr!("stampante non trovata", "printer not found").into());
            }
            Ok(Self(h))
        }

        /// Impostazioni predefinite della coda, con i dati privati del driver.
        fn devmode(&self, name: &[u16]) -> Result<Vec<u64>, String> {
            // SAFETY: buffer della misura chiesta dal driver, allineato a 8.
            unsafe {
                let n = DocumentPropertiesW(std::ptr::null_mut(), self.0, name.as_ptr(), std::ptr::null_mut(), std::ptr::null(), 0);
                if n <= 0 {
                    return Err(crate::tr!("il driver non dà le sue impostazioni", "the driver does not give its settings").into());
                }
                let mut b = vec![0u64; (n as usize).max(std::mem::size_of::<DEVMODEW>()).div_ceil(8) + 8];
                if DocumentPropertiesW(std::ptr::null_mut(), self.0, name.as_ptr(), b.as_mut_ptr().cast(), std::ptr::null(), DM_OUT_BUFFER) < 0 {
                    return Err(crate::tr!("il driver non dà le sue impostazioni", "the driver does not give its settings").into());
                }
                Ok(b)
            }
        }
    }

    impl Drop for Printer {
        fn drop(&mut self) {
            // SAFETY: maniglia aperta da OpenPrinterW.
            unsafe { ClosePrinter(self.0) };
        }
    }

    fn cap(q: &[u16], what: u16, out: *mut u16) -> i32 {
        // SAFETY: con `out` nullo il driver dice solo quanti ce ne sono.
        unsafe { DeviceCapabilitiesW(q.as_ptr(), std::ptr::null(), what, out, std::ptr::null()) }
    }

    /// Le voci del driver, con quelle classiche per chi non ha il documento
    /// PrintCapabilities completo.
    pub fn options(queue: &str) -> Vec<DriverOption> {
        let q = w(queue);
        let Ok(dm) = Printer::open(&q).and_then(|p| p.devmode(&q)) else { return Vec::new() };
        let mut l = super::ticket::read(&q, &dm);
        // SAFETY: DEVMODE completo scritto dal driver.
        let d = unsafe { &*dm.as_ptr().cast::<DEVMODEW>() };
        let has = |l: &[DriverOption], k: &[Kind]| l.iter().any(|o| k.contains(&o.kind));
        if !has(&l, &[Kind::Quality, Kind::Resolution]) {
            let n = cap(&q, DC_ENUMRESOLUTIONS, std::ptr::null_mut());
            if (2..=64).contains(&n) {
                let mut v = vec![0i32; 2 * n as usize];
                if cap(&q, DC_ENUMRESOLUTIONS, v.as_mut_ptr().cast()) == n {
                    // SAFETY: campo pubblico della parte stampanti.
                    let now = (i32::from(unsafe { d.Anonymous1.Anonymous1.dmPrintQuality }), i32::from(d.dmYResolution));
                    let choices: Vec<Choice> = v.chunks(2).map(|r| Choice { id: format!("{}x{}", r[0], r[1]), name: format!("{} × {} dpi", r[0], r[1]) }).collect();
                    let current = Some(format!("{}x{}", now.0, now.1)).filter(|c| choices.iter().any(|x| x.id == *c));
                    l.push(DriverOption { key: "dm:resolution".into(), name: crate::tr!("Risoluzione", "Resolution").into(), kind: Kind::Resolution, choices, current });
                }
            }
        }
        if !has(&l, &[Kind::Color]) && cap(&q, DC_COLORDEVICE, std::ptr::null_mut()) == 1 {
            let choices = vec![Choice { id: "2".into(), name: crate::tr!("A colori", "Colour").into() }, Choice { id: "1".into(), name: crate::tr!("Bianco e nero", "Black and white").into() }];
            l.push(DriverOption { key: "dm:color".into(), name: crate::tr!("Colore", "Colour").into(), kind: Kind::Color, choices, current: Some(d.dmColor.to_string()) });
        }
        l
    }

    /// Le voci classiche scritte direttamente nelle impostazioni del lavoro.
    pub fn classic(dm: &mut [u64], picks: &std::collections::BTreeMap<String, String>) {
        // SAFETY: DEVMODE completo; si cambiano solo campi pubblici.
        let d = unsafe { &mut *dm.as_mut_ptr().cast::<DEVMODEW>() };
        if let Some((x, y)) = picks.get("dm:resolution").and_then(|v| v.split_once('x')).and_then(|(x, y)| Some((x.parse::<i16>().ok()?, y.parse::<i16>().ok()?))) {
            d.Anonymous1.Anonymous1.dmPrintQuality = x;
            d.dmYResolution = y;
            d.dmFields |= DM_PRINTQUALITY | DM_YRESOLUTION;
        }
        if let Some(c @ (1 | 2)) = picks.get("dm:color").and_then(|v| v.parse::<i16>().ok()) {
            d.dmColor = c;
            d.dmFields |= DM_COLOR;
        }
    }

    /// Tipi di carta, misure limite (decimi di mm) e formati dell'utente.
    pub fn extras(queue: &str) -> (Vec<MediaType>, Option<[f64; 4]>, Vec<Paper>) {
        let q = w(queue);
        let cap = |what: u16, out: *mut u16| cap(&q, what, out);
        let mut types = Vec::new();
        let n = cap(DC_MEDIATYPES, std::ptr::null_mut());
        if (1..=512).contains(&n) && cap(DC_MEDIATYPENAMES, std::ptr::null_mut()) == n {
            let mut ids = vec![0u32; n as usize];
            let mut names = vec![0u16; 64 * n as usize];
            if cap(DC_MEDIATYPES, ids.as_mut_ptr().cast()) == n && cap(DC_MEDIATYPENAMES, names.as_mut_ptr()) == n {
                types = ids.iter().zip(names.chunks(64)).map(|(id, c)| MediaType { id: *id, name: text(c) }).collect();
            }
        }
        // Larghezza e altezza nei 16 bit bassi e alti.
        let two = |v: i32| (v > 0).then(|| (f64::from(v as u32 & 0xFFFF) / 10.0, f64::from(v as u32 >> 16) / 10.0));
        let limits = two(cap(DC_MINEXTENT, std::ptr::null_mut())).zip(two(cap(DC_MAXEXTENT, std::ptr::null_mut()))).map(|(a, b)| [a.0, a.1, b.0, b.1]);
        (types, limits, forms(&q).unwrap_or_default())
    }

    /// Formati aggiunti a mano in «Proprietà server di stampa».
    fn forms(q: &[u16]) -> Option<Vec<Paper>> {
        let p = Printer::open(q).ok()?;
        let (mut need, mut n) = (0u32, 0u32);
        // SAFETY: la prima chiamata chiede solo la misura; poi un buffer di
        // quella misura, allineato, con `n` FORM_INFO_1W all'inizio.
        unsafe {
            EnumFormsW(p.0, 1, std::ptr::null_mut(), 0, &mut need, &mut n);
            let mut b = vec![0u64; (need as usize).div_ceil(8).max(1)];
            if need == 0 || EnumFormsW(p.0, 1, b.as_mut_ptr().cast(), (b.len() * 8) as u32, &mut need, &mut n) == 0 {
                return None;
            }
            let list = std::slice::from_raw_parts(b.as_ptr().cast::<FORM_INFO_1W>(), n as usize);
            // 0 = FORM_USER; misure in millesimi di millimetro.
            Some(list.iter().filter(|f| f.Flags == 0 && f.Size.cx > 0 && f.Size.cy > 0).map(|f| Paper { name: crate::spooler::wide(f.pName), w_mm: f64::from(f.Size.cx) / 1000.0, h_mm: f64::from(f.Size.cy) / 1000.0 }).collect())
        }
    }

    struct Dc(HDC);

    impl Drop for Dc {
        fn drop(&mut self) {
            // SAFETY: contesto creato da CreateDCW.
            unsafe { DeleteDC(self.0) };
        }
    }

    struct Image(*mut gp::GpImage);

    impl Drop for Image {
        fn drop(&mut self) {
            // SAFETY: immagine creata da GDI+.
            unsafe { gp::GdipDisposeImage(self.0) };
        }
    }

    fn gdiplus() -> Result<(), String> {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let ok = *ON.get_or_init(|| {
            let mut token = 0usize;
            let i = gp::GdiplusStartupInput { GdiplusVersion: 1, DebugEventCallback: 0, SuppressBackgroundThread: 0, SuppressExternalCodecs: 0 };
            // SAFETY: struttura di ingresso valida; resta acceso per tutto il processo.
            unsafe { gp::GdiplusStartup(&mut token, &i, std::ptr::null_mut()) == gp::Ok }
        });
        ok.then_some(()).ok_or_else(|| "GDI+".to_string())
    }

    fn done(s: gp::Status, what: &str) -> Result<(), String> {
        if s == gp::Ok { Ok(()) } else { Err(format!("{what}: GDI+ {s}")) }
    }

    /// Il formato con cui passare da qui: a misura, o uno del driver quando ci
    /// sono sue voci o il tipo di carta da impostare. `None`: basta la strada normale.
    pub fn size_for(queue: &str, s: &PrintSettings) -> Option<Size> {
        if let Some(c) = s.media.as_deref().and_then(super::custom) {
            return Some(Size::Custom(c));
        }
        if s.options.is_empty() && s.media_type.is_none() {
            return None;
        }
        let Some(m) = s.media.as_deref() else { return Some(Size::Default) };
        let q = w(queue);
        let n = cap(&q, DC_PAPERS, std::ptr::null_mut());
        if !(1..=4096).contains(&n) || cap(&q, DC_PAPERNAMES, std::ptr::null_mut()) != n {
            return None;
        }
        let (mut ids, mut names) = (vec![0u16; n as usize], vec![0u16; 64 * n as usize]);
        if cap(&q, DC_PAPERS, ids.as_mut_ptr()) != n || cap(&q, DC_PAPERNAMES, names.as_mut_ptr()) != n {
            return None;
        }
        let i = names.chunks(64).position(|c| text(c) == m)?;
        Some(Size::Driver(ids[i] as i16))
    }

    /// Stampa le pagine di `file` su carta `size`, con le voci del driver
    /// scelte. `media_type`: codice del tipo di carta (vedi [`extras`]).
    pub fn print(queue: &str, file: &Path, title: &str, size: Size, s: &PrintSettings) -> Result<(), String> {
        gdiplus()?;
        let (q, path, title) = (w(queue), w(&file.to_string_lossy()), w(title));
        let p = Printer::open(&q)?;
        let mut dm = p.devmode(&q)?;
        if !s.options.is_empty() {
            dm = super::ticket::apply(&q, dm, &s.options);
        }
        // Il tipo di carta scelto a mano vince su quello letto dal rotolo.
        let (fill, media) = (s.fit != Some(FitMode::Fit), s.media_type.filter(|_| !s.options.keys().any(|k| k.ends_with("PageMediaType"))));
        // Copie come pagine dello stesso lavoro, o fatte dal driver.
        let (copies, each) = if s.pages { (1, s.copies.max(1)) } else { (s.copies, 1) };
        let d = dm.as_mut_ptr().cast::<DEVMODEW>();
        // SAFETY: `d` punta a un DEVMODE completo scritto dal driver; i campi
        // cambiati sono pubblici e poi il driver li ricontrolla.
        let hdc = unsafe {
            let a = &mut (*d).Anonymous1.Anonymous1;
            (a.dmOrientation, a.dmCopies) = (1, copies.clamp(1, 999) as i16);
            (*d).dmFields |= DM_ORIENTATION | DM_COPIES;
            match size {
                Size::Custom(c) => {
                    (a.dmPaperSize, a.dmPaperWidth, a.dmPaperLength) = (DMPAPER_USER, c.w as i16, c.h as i16);
                    (*d).dmFormName = [0; 32];
                    (*d).dmFields = ((*d).dmFields | DM_PAPERSIZE | DM_PAPERLENGTH | DM_PAPERWIDTH) & !DM_FORMNAME;
                }
                Size::Driver(id) => {
                    a.dmPaperSize = id;
                    (*d).dmFormName = [0; 32];
                    (*d).dmFields = ((*d).dmFields | DM_PAPERSIZE) & !(DM_FORMNAME | DM_PAPERLENGTH | DM_PAPERWIDTH);
                }
                Size::Default => {}
            }
            if let Some(m) = media {
                (*d).dmMediaType = m;
                (*d).dmFields |= DM_MEDIATYPE;
            }
            if DocumentPropertiesW(std::ptr::null_mut(), p.0, q.as_ptr(), d, d, DM_IN_BUFFER | DM_OUT_BUFFER) < 0 {
                return Err(crate::tr!("il driver non accetta questo formato", "the driver does not accept this size").into());
            }
            let a = &(*d).Anonymous1.Anonymous1;
            let (res, color) = ((a.dmPrintQuality, (*d).dmYResolution), (*d).dmColor);
            tracing::info!("stampa {size:?} su «{queue}»: il driver usa formato {}, {}×{}, carta {}, qualità {res:?}, colore {color}, voci {:?}", a.dmPaperSize, a.dmPaperWidth, a.dmPaperLength, (*d).dmMediaType, s.options);
            CreateDCW(w("WINSPOOL").as_ptr(), q.as_ptr(), std::ptr::null(), d)
        };
        if hdc.is_null() {
            return Err(crate::tr!("il driver della stampante non risponde", "the printer driver does not answer").into());
        }
        let dc = Dc(hdc);
        // SAFETY: contesto valido.
        let cap = |c| f64::from(unsafe { GetDeviceCaps(dc.0, c as i32) });
        let (dx, dy, pw, ph) = (cap(LOGPIXELSX), cap(LOGPIXELSY), cap(PHYSICALWIDTH), cap(PHYSICALHEIGHT));
        // La pagina vera deve essere quella chiesta: su un'altra carta la foto
        // uscirebbe tagliata. Le senza bordi aggiungono un paio di millimetri.
        let (got_w, got_h) = (pw / dx * 254.0, ph / dy * 254.0);
        if dx <= 0.0 || dy <= 0.0 {
            return Err(crate::tr!("il driver della stampante non risponde", "the printer driver does not answer").into());
        }
        if let Some(size) = size.custom().filter(|c| (got_w - f64::from(c.w)).abs() > 80.0 || (got_h - f64::from(c.h)).abs() > 80.0) {
            return Err(crate::tr!(
                format!("la stampante non accetta {:.1}×{:.1} cm: il driver propone {:.1}×{:.1}", f64::from(size.w) / 100.0, f64::from(size.h) / 100.0, got_w / 100.0, got_h / 100.0),
                format!("the printer does not accept {:.1}×{:.1} cm: the driver offers {:.1}×{:.1}", f64::from(size.w) / 100.0, f64::from(size.h) / 100.0, got_w / 100.0, got_h / 100.0)
            ));
        }
        let mut raw = std::ptr::null_mut();
        // SAFETY: percorso terminato da zero; l'immagine si libera in Drop.
        done(unsafe { gp::GdipLoadImageFromFileICM(path.as_ptr(), &mut raw) }, "file")?;
        let img = Image(raw);
        upright(img.0);
        let mut pages = 1u32;
        // SAFETY: puntatori locali validi. Chi non ha pagine risponde errore.
        if unsafe { gp::GdipImageGetFrameCount(img.0, &PAGE, &mut pages) } != gp::Ok || pages == 0 {
            pages = 1;
        }
        let info = DOCINFOW { cbSize: std::mem::size_of::<DOCINFOW>() as i32, lpszDocName: title.as_ptr(), lpszOutput: std::ptr::null(), lpszDatatype: std::ptr::null(), fwType: 0 };
        // SAFETY: struttura e titolo validi per tutta la stampa.
        if unsafe { StartDocW(dc.0, &info) } <= 0 {
            return Err(crate::tr!("la coda di stampa non accetta il lavoro", "the print queue does not accept the job").into());
        }
        let off = (cap(PHYSICALOFFSETX), cap(PHYSICALOFFSETY));
        let draw = || -> Result<(), String> {
            for i in 0..pages {
                if pages > 1 {
                    // SAFETY: indice sotto il numero di pagine.
                    done(unsafe { gp::GdipImageSelectActiveFrame(img.0, &PAGE, i) }, "pagina")?;
                }
                for _ in 0..each {
                    page(dc.0, img.0, (pw, ph), (dx, dy), off, fill)?;
                }
            }
            Ok(())
        };
        match draw() {
            // SAFETY: documento aperto da StartDocW.
            Ok(()) if unsafe { EndDoc(dc.0) } > 0 => Ok(()),
            Ok(()) => Err(crate::tr!("la coda di stampa non ha preso il lavoro", "the print queue did not take the job").into()),
            Err(e) => {
                // SAFETY: come sopra.
                unsafe { AbortDoc(dc.0) };
                Err(e)
            }
        }
    }

    /// Le foto dei telefoni si raddrizzano secondo l'EXIF.
    fn upright(img: *mut gp::GpImage) {
        let mut n = 0u32;
        // SAFETY: buffer della misura chiesta, allineato; il valore si legge
        // solo se sta dentro il buffer.
        unsafe {
            if gp::GdipGetPropertyItemSize(img, 274, &mut n) != gp::Ok || n as usize <= std::mem::size_of::<gp::PropertyItem>() {
                return;
            }
            let mut b = vec![0u64; (n as usize).div_ceil(8)];
            let p = b.as_mut_ptr().cast::<gp::PropertyItem>();
            if gp::GdipGetPropertyItem(img, 274, n, p) != gp::Ok || (*p).length < 2 || (*p).value.is_null() {
                return;
            }
            let turn = [0, 0, 4, 2, 6, 5, 1, 7, 3].get(usize::from((*p).value.cast::<u16>().read_unaligned())).copied().unwrap_or(0);
            if turn != 0 {
                gp::GdipImageRotateFlip(img, turn);
            }
        }
    }

    fn page(dc: HDC, img: *mut gp::GpImage, px: (f64, f64), dpi: (f64, f64), off: (f64, f64), fill: bool) -> Result<(), String> {
        let (mut iw, mut ih) = (0u32, 0u32);
        // SAFETY: immagine valida, uscite locali.
        unsafe {
            done(gp::GdipGetImageWidth(img, &mut iw), "larghezza")?;
            done(gp::GdipGetImageHeight(img, &mut ih), "altezza")?;
        }
        // In millimetri (i punti possono non essere quadrati), poi in punti.
        let mm = (px.0 / dpi.0 * 25.4, px.1 / dpi.1 * 25.4);
        let (turn, [x, y, bw, bh]) = super::place((f64::from(iw), f64::from(ih)), mm, fill);
        let to = |x: f64, y: f64| gp::PointF { X: (x / 25.4 * dpi.0 - off.0) as f32, Y: (y / 25.4 * dpi.1 - off.1) as f32 };
        // Angolo in alto a sinistra, in alto a destra, in basso a sinistra
        // dell'immagine: girata di 90° in senso orario se serve.
        let at = if turn { [to(x + bw, y), to(x + bw, y + bh), to(x, y)] } else { [to(x, y), to(x + bw, y), to(x, y + bh)] };
        // SAFETY: contesto con un documento aperto; oggetti GDI+ liberati qui.
        unsafe {
            if StartPage(dc) <= 0 {
                return Err(crate::tr!("la stampante non apre la pagina", "the printer does not open the page").into());
            }
            let (mut g, mut a) = (std::ptr::null_mut(), std::ptr::null_mut());
            let r = done(gp::GdipCreateFromHDC(dc, &mut g), "pagina").and_then(|()| {
                gp::GdipSetPageUnit(g, gp::UnitPixel);
                gp::GdipSetInterpolationMode(g, gp::InterpolationModeHighQualityBicubic);
                gp::GdipSetPixelOffsetMode(g, gp::PixelOffsetModeHighQuality);
                // I bordi non si sfumano con il bianco.
                if gp::GdipCreateImageAttributes(&mut a) == gp::Ok {
                    gp::GdipSetImageAttributesWrapMode(a, gp::WrapModeTileFlipXY, 0, 0);
                }
                done(gp::GdipDrawImagePointsRect(g, img, at.as_ptr(), 3, 0.0, 0.0, iw as f32, ih as f32, gp::UnitPixel, a, 0, std::ptr::null_mut()), "disegno")
            });
            if !a.is_null() {
                gp::GdipDisposeImageAttributes(a);
            }
            if !g.is_null() {
                gp::GdipDeleteGraphics(g);
            }
            let end = EndPage(dc);
            r?;
            if end <= 0 {
                return Err(crate::tr!("la stampante non chiude la pagina", "the printer does not close the page").into());
            }
        }
        Ok(())
    }

    const _: () = assert!(std::mem::size_of::<POINT>() == 8);
}

/// PrintCapabilities e PrintTicket: il modo in cui Windows racconta tutte le
/// voci di un driver, anche quelle private. `prntvpt.dll` si apre solo quando
/// serve: se manca restano le voci classiche.
#[cfg(windows)]
mod ticket {
    use crate::autoshare::driver::{delta_ticket, from_capabilities, DriverOption};
    use std::collections::BTreeMap;
    use std::ffi::c_void;
    use windows_sys::Win32::Graphics::Gdi::DEVMODEW;
    use windows_sys::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
    use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

    type Ptr = *mut c_void;
    /// Tutto il lavoro, non una pagina o un documento.
    const JOB: i32 = 2;
    const USER_DEFAULT: i32 = 0;

    #[derive(Clone, Copy)]
    struct Api {
        open: unsafe extern "system" fn(*const u16, u32, *mut Ptr) -> i32,
        close: unsafe extern "system" fn(Ptr) -> i32,
        free: unsafe extern "system" fn(Ptr),
        caps: unsafe extern "system" fn(Ptr, Ptr, Ptr, *mut *mut u16) -> i32,
        from_devmode: unsafe extern "system" fn(Ptr, u32, *const DEVMODEW, i32, Ptr) -> i32,
        to_devmode: unsafe extern "system" fn(Ptr, Ptr, i32, i32, *mut u32, *mut *mut DEVMODEW, *mut *mut u16) -> i32,
        merge: unsafe extern "system" fn(Ptr, Ptr, Ptr, i32, Ptr, *mut *mut u16) -> i32,
    }

    fn api() -> Option<Api> {
        static API: std::sync::OnceLock<Option<Api>> = std::sync::OnceLock::new();
        // SAFETY: libreria di sistema mai scaricata; le firme sono quelle
        // pubblicate in prntvpt.h.
        #[allow(clippy::missing_transmute_annotations)] // il tipo è quello del campo
        let open = || unsafe {
            let name: Vec<u16> = "prntvpt.dll\0".encode_utf16().collect();
            let lib = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if lib.is_null() {
                return None;
            }
            macro_rules! get {
                ($n:literal) => {
                    std::mem::transmute(GetProcAddress(lib, concat!($n, "\0").as_ptr())?)
                };
            }
            Some(Api { open: get!("PTOpenProvider"), close: get!("PTCloseProvider"), free: get!("PTReleaseMemory"), caps: get!("PTGetPrintCapabilities"), from_devmode: get!("PTConvertDevModeToPrintTicket"), to_devmode: get!("PTConvertPrintTicketToDevMode"), merge: get!("PTMergeAndValidatePrintTicket") })
        };
        *API.get_or_init(open)
    }

    struct Com(bool);
    impl Com {
        fn on() -> Self {
            // SAFETY: bilanciata in Drop se è andata bene.
            Self(unsafe { CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32) } >= 0)
        }
    }
    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: inizializzata su questo stesso thread.
                unsafe { CoUninitialize() };
            }
        }
    }

    /// Un IStream in memoria. Le funzioni si chiamano dalla tabella: ordine
    /// fissato da COM (IUnknown, ISequentialStream, IStream).
    struct Stream(Ptr);
    impl Stream {
        fn new(data: &str) -> Option<Self> {
            let mut p: Ptr = std::ptr::null_mut();
            // SAFETY: con maniglia nulla la memoria la crea e la libera lo stream.
            if unsafe { CreateStreamOnHGlobal(std::ptr::null_mut(), 1, &mut p) } < 0 || p.is_null() {
                return None;
            }
            let s = Self(p);
            let mut n = 0u32;
            // SAFETY: voce 4 = Write(this, dati, quanti, scritti).
            let ok = unsafe { std::mem::transmute::<Ptr, unsafe extern "system" fn(Ptr, *const u8, u32, *mut u32) -> i32>(s.slot(4))(p, data.as_ptr(), data.len() as u32, &mut n) } >= 0;
            s.seek(0, 0);
            (ok && n as usize == data.len()).then_some(s)
        }
        unsafe fn slot(&self, i: usize) -> Ptr {
            *(*self.0.cast::<*const Ptr>()).add(i)
        }
        fn seek(&self, to: i64, from: u32) -> u64 {
            let mut at = 0u64;
            // SAFETY: voce 5 = Seek(this, spostamento, da dove, posizione).
            unsafe { std::mem::transmute::<Ptr, unsafe extern "system" fn(Ptr, i64, u32, *mut u64) -> i32>(self.slot(5))(self.0, to, from, &mut at) };
            at
        }
        fn text(&self) -> String {
            let size = self.seek(0, 2).min(16 << 20) as usize;
            self.seek(0, 0);
            let (mut b, mut n) = (vec![0u8; size], 0u32);
            // SAFETY: voce 3 = Read(this, dove, quanti, letti), nel buffer.
            unsafe { std::mem::transmute::<Ptr, unsafe extern "system" fn(Ptr, *mut u8, u32, *mut u32) -> i32>(self.slot(3))(self.0, b.as_mut_ptr(), size as u32, &mut n) };
            self.seek(0, 0);
            b.truncate(n as usize);
            let wide = |le: bool| String::from_utf16_lossy(&b[2..].as_chunks::<2>().0.iter().map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect::<Vec<_>>());
            match b.get(..2) {
                Some([0xFF, 0xFE]) => wide(true),
                Some([0xFE, 0xFF]) => wide(false),
                _ => String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string(),
            }
        }
    }
    impl Drop for Stream {
        fn drop(&mut self) {
            // SAFETY: voce 2 = Release.
            unsafe { std::mem::transmute::<Ptr, unsafe extern "system" fn(Ptr) -> u32>(self.slot(2))(self.0) };
        }
    }

    struct Provider(Api, Ptr);
    impl Provider {
        fn open(q: &[u16]) -> Option<Self> {
            let a = api()?;
            let mut p: Ptr = std::ptr::null_mut();
            // SAFETY: nome terminato da zero; si chiude in Drop.
            (unsafe { (a.open)(q.as_ptr(), 1, &mut p) } >= 0 && !p.is_null()).then_some(Self(a, p))
        }
        /// Partendo dalle impostazioni di adesso o, se non le accetta, da zero.
        fn caps(&self, dm: &[u64]) -> Option<String> {
            let ask = |t: Ptr| {
                let s = Stream::new("")?;
                // SAFETY: biglietto valido o assente; stream vuoto in scrittura.
                let r = unsafe { (self.0.caps)(self.1, t, s.0, std::ptr::null_mut()) };
                if r < 0 {
                    tracing::info!("voci del driver non lette: {r:#010x}");
                }
                (r >= 0).then(|| s.text())
            };
            self.now(dm).and_then(|t| ask(t.0)).or_else(|| ask(std::ptr::null_mut()))
        }
        fn now(&self, dm: &[u64]) -> Option<Stream> {
            let d = dm.as_ptr().cast::<DEVMODEW>();
            let s = Stream::new("")?;
            // SAFETY: DEVMODE completo, lungo quanto dichiara.
            let r = unsafe { (self.0.from_devmode)(self.1, u32::from((*d).dmSize) + u32::from((*d).dmDriverExtra), d, JOB, s.0) };
            s.seek(0, 0);
            (r >= 0).then_some(s)
        }
    }
    impl Drop for Provider {
        fn drop(&mut self) {
            // SAFETY: aperto da PTOpenProvider.
            unsafe { (self.0.close)(self.1) };
        }
    }

    pub fn read(q: &[u16], dm: &[u64]) -> Vec<DriverOption> {
        let _com = Com::on();
        let Some(p) = Provider::open(q) else { return Vec::new() };
        let Some(caps) = p.caps(dm) else { return Vec::new() };
        from_capabilities(&caps, p.now(dm).map(|s| s.text()).as_deref())
    }

    /// Le impostazioni della stampante con le voci scelte. Se il driver non
    /// le prende la stampa parte lo stesso, con quelle di sempre.
    pub fn apply(q: &[u16], mut dm: Vec<u64>, picks: &BTreeMap<String, String>) -> Vec<u64> {
        if picks.keys().any(|k| !k.starts_with("dm:")) {
            match merged(q, &dm, picks) {
                Some(n) => dm = n,
                None => tracing::warn!("il driver non ha accettato le voci {picks:?}: valgono quelle della stampante"),
            }
        }
        super::win::classic(&mut dm, picks);
        dm
    }

    fn merged(q: &[u16], dm: &[u64], picks: &BTreeMap<String, String>) -> Option<Vec<u64>> {
        let _com = Com::on();
        let p = Provider::open(q)?;
        let delta = Stream::new(&delta_ticket(&p.caps(dm)?, picks)?)?;
        let (base, out) = (p.now(dm)?, Stream::new("")?);
        // SAFETY: stream validi e posizionati all'inizio; il DEVMODE dato dal
        // sistema si copia e si libera subito.
        unsafe {
            if (p.0.merge)(p.1, base.0, delta.0, JOB, out.0, std::ptr::null_mut()) < 0 {
                return None;
            }
            out.seek(0, 0);
            let (mut n, mut d) = (0u32, std::ptr::null_mut::<DEVMODEW>());
            if (p.0.to_devmode)(p.1, out.0, USER_DEFAULT, JOB, &mut n, &mut d, std::ptr::null_mut()) < 0 || d.is_null() {
                return None;
            }
            let size = n as usize;
            let good = size >= usize::from((*d).dmSize) + usize::from((*d).dmDriverExtra) && usize::from((*d).dmSize) >= std::mem::size_of::<DEVMODEW>();
            // Mai più corto di quello del driver: DocumentProperties ci riscrive dentro.
            let mut v = vec![0u64; size.div_ceil(8).max(dm.len())];
            std::ptr::copy_nonoverlapping(d.cast::<u8>(), v.as_mut_ptr().cast::<u8>(), size);
            (p.0.free)(d.cast());
            good.then_some(v)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_sizes() {
        assert_eq!(custom("mm:102x152"), Some(Custom { w: 1020, h: 1520 }));
        assert_eq!(custom("mm:101.6x152.4"), Some(Custom { w: 1016, h: 1524 }));
        for bad in ["102x152", "mm:102", "mm:10x152", "mm:ax152", "mm:102x5000", "mm:NaNx152"] {
            assert_eq!(custom(bad), None, "{bad}");
        }
        assert_eq!(cups_name("mm:127x178").as_deref(), Some("Custom.127x178mm"));
        assert_eq!(cups_name("w288h432"), None);
    }

    #[test]
    fn a_wide_photo_turns_on_the_roll() {
        // 15×10 sul rotolo da 10,2: si gira; sul rotolo da 15,2 no.
        let (turn, r) = place((1520.0, 1020.0), (102.0, 152.0), true);
        assert!(turn && r[0].abs() < 0.01 && (r[2] - 102.0).abs() < 0.01 && (r[3] - 152.0).abs() < 0.01, "{r:?}");
        assert!(!place((1520.0, 1020.0), (152.0, 102.0), true).0);
        // Riempi ritaglia, adatta lascia il bianco.
        let (_, r) = place((100.0, 100.0), (102.0, 152.0), true);
        assert!((r[2] - 152.0).abs() < 0.01 && r[0] < 0.0);
        let (_, r) = place((100.0, 100.0), (102.0, 152.0), false);
        assert!((r[2] - 102.0).abs() < 0.01 && r[1] > 0.0);
    }

    /// Stampa vera su una coda di Windows (anche sotto Wine):
    /// `PROVA_CODA=… PROVA_FILE=… PROVA_CARTA=mm:102x152 … --ignored on_a_queue`.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn on_a_queue() {
        let v = |k: &str| std::env::var(k).unwrap();
        println!("{:?}", extras(&v("PROVA_CODA")));
        options(&v("PROVA_CODA")).iter().for_each(|o| println!("{o:?}"));
        // PROVA_VOCI: «chiave=scelta;chiave=scelta».
        let picks = std::env::var("PROVA_VOCI").unwrap_or_default().split(';').filter_map(|p| p.split_once('=')).map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let s = crate::autoshare::print::PrintSettings { media: Some(v("PROVA_CARTA")), options: picks, ..Default::default() };
        println!("{:?}", print(&v("PROVA_CODA"), std::path::Path::new(&v("PROVA_FILE")), "Prova", size_for(&v("PROVA_CODA"), &s).unwrap(), &s));
    }
}
