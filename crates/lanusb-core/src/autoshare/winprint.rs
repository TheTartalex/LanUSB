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
pub use win::{extras, print};

#[cfg(windows)]
mod win {
    use super::Custom;
    use crate::autoshare::print::{MediaType, Paper};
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

    /// Tipi di carta, misure limite (decimi di mm) e formati dell'utente.
    pub fn extras(queue: &str) -> (Vec<MediaType>, Option<[f64; 4]>, Vec<Paper>) {
        let q = w(queue);
        let cap = |what: u16, out: *mut u16| {
            // SAFETY: con `out` nullo il driver dice solo quanti ce ne sono.
            unsafe { DeviceCapabilitiesW(q.as_ptr(), std::ptr::null(), what, out, std::ptr::null()) }
        };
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

    /// Stampa le pagine di `file` su carta `size`. `media`: codice del tipo di
    /// carta del driver (vedi [`extras`]), se si sa quale è montata.
    pub fn print(queue: &str, file: &Path, title: &str, copies: u32, size: Custom, media: Option<u32>, fill: bool) -> Result<(), String> {
        gdiplus()?;
        let (q, path, title) = (w(queue), w(&file.to_string_lossy()), w(title));
        let p = Printer::open(&q)?;
        let mut dm = p.devmode(&q)?;
        let d = dm.as_mut_ptr().cast::<DEVMODEW>();
        // SAFETY: `d` punta a un DEVMODE completo scritto dal driver; i campi
        // cambiati sono pubblici e poi il driver li ricontrolla.
        let hdc = unsafe {
            let a = &mut (*d).Anonymous1.Anonymous1;
            (a.dmOrientation, a.dmPaperSize, a.dmPaperWidth, a.dmPaperLength, a.dmCopies) = (1, DMPAPER_USER, size.w as i16, size.h as i16, copies.clamp(1, 999) as i16);
            (*d).dmFormName = [0; 32];
            (*d).dmFields = ((*d).dmFields | DM_ORIENTATION | DM_PAPERSIZE | DM_PAPERLENGTH | DM_PAPERWIDTH | DM_COPIES) & !DM_FORMNAME;
            if let Some(m) = media {
                (*d).dmMediaType = m;
                (*d).dmFields |= DM_MEDIATYPE;
            }
            if DocumentPropertiesW(std::ptr::null_mut(), p.0, q.as_ptr(), d, d, DM_IN_BUFFER | DM_OUT_BUFFER) < 0 {
                return Err(crate::tr!("il driver non accetta questo formato", "the driver does not accept this size").into());
            }
            let a = &(*d).Anonymous1.Anonymous1;
            tracing::info!("stampa a misura {}×{} mm su «{queue}»: il driver usa formato {}, {}×{}, carta {}", f64::from(size.w) / 10.0, f64::from(size.h) / 10.0, a.dmPaperSize, a.dmPaperWidth, a.dmPaperLength, (*d).dmMediaType);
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
        if dx <= 0.0 || dy <= 0.0 || (got_w - f64::from(size.w)).abs() > 80.0 || (got_h - f64::from(size.h)).abs() > 80.0 {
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
                page(dc.0, img.0, (pw, ph), (dx, dy), off, fill)?;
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
        println!("{:?}", print(&v("PROVA_CODA"), std::path::Path::new(&v("PROVA_FILE")), "Prova", 1, custom(&v("PROVA_CARTA")).unwrap(), None, true));
    }
}
