//! **Profili colore delle stampanti** (ICC): che cosa riesce a stampare quella
//! carta. Il driver li usa già per conto suo; qui servono solo a mostrare
//! l'anteprima «come esce su carta» e ad adattare «Migliora».
//!
//! Si leggono le tabelle dei profili di stampa: `mft1`, `mft2` e `mAB `/`mBA `
//! verso lo spazio Lab, con 3 o 4 canali (RGB, CMY o CMYK).

use std::path::PathBuf;

type V3 = [f64; 3];

/// Lato della tabella che si manda alla finestra: 17×17×17 colori.
pub const SIDE: usize = 17;

struct Curve(Vec<f64>, Option<[f64; 7]>);

impl Curve {
    fn at(&self, x: f64) -> f64 {
        if let Some([g, a, b, c, d, e, f]) = self.1 {
            return (if x >= d { (a * x + b).max(0.0).powf(g) + e } else { c * x + f }).clamp(0.0, 1.0);
        }
        let v = &self.0;
        match v.len() {
            0 => x,
            1 => v[0],
            n => {
                let p = x.clamp(0.0, 1.0) * (n - 1) as f64;
                let i = (p as usize).min(n - 2);
                v[i] + (v[i + 1] - v[i]) * (p - i as f64)
            }
        }
    }
}

/// Una tabella del profilo: curve, griglia, curve e matrice.
struct Lut {
    first: Vec<Curve>,
    grid: Vec<usize>,
    clut: Vec<f64>,
    out: usize,
    middle: Vec<Curve>,
    matrix: Option<[f64; 12]>,
    last: Vec<Curve>,
    /// Lab scritto come nei profili 2 a 16 bit (il bianco è 0xFF00).
    old_lab: bool,
}

fn u16at(b: &[u8], i: usize) -> Option<usize> {
    Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize)
}

fn u32at(b: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_be_bytes(b.get(i..i.checked_add(4)?)?.try_into().ok()?) as usize)
}

fn fixed(b: &[u8], i: usize) -> Option<f64> {
    Some(f64::from(i32::from_be_bytes(b.get(i..i.checked_add(4)?)?.try_into().ok()?)) / 65536.0)
}

fn numbers(b: &[u8], from: usize, n: usize, wide: bool) -> Option<Vec<f64>> {
    let size = if wide { 2 } else { 1 };
    let raw = b.get(from..from.checked_add(n.checked_mul(size)?)?)?;
    Some(if wide { raw.as_chunks::<2>().0.iter().map(|c| f64::from(u16::from_be_bytes([c[0], c[1]])) / 65535.0).collect() } else { raw.iter().map(|c| f64::from(*c) / 255.0).collect() })
}

/// Le curve di un `mAB `, una dietro l'altra, allineate a 4 byte.
fn curves(b: &[u8], mut at: usize, n: usize) -> Option<Vec<Curve>> {
    let mut out = Vec::new();
    for _ in 0..n {
        let count = u32at(b, at + 8);
        let len = match b.get(at..at + 4)? {
            b"curv" => {
                let c = count?;
                if c > 65536 {
                    return None;
                }
                out.push(if c == 1 { Curve(vec![], Some([u16at(b, at + 12)? as f64 / 256.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0])) } else { Curve(numbers(b, at + 12, c, true)?, None) });
                12 + c * 2
            }
            b"para" => {
                let kind = u16at(b, at + 8)?;
                let k = *[1usize, 3, 4, 5, 7].get(kind)?;
                let p: Vec<f64> = (0..k).map(|i| fixed(b, at + 12 + i * 4)).collect::<Option<_>>()?;
                let v = match kind {
                    0 => [p[0], 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                    1 => [p[0], p[1], p[2], 0.0, -p[2] / p[1], 0.0, 0.0],
                    2 => [p[0], p[1], p[2], 0.0, -p[2] / p[1], p[3], p[3]],
                    3 => [p[0], p[1], p[2], p[3], p[4], 0.0, 0.0],
                    _ => [p[0], p[1], p[2], p[3], p[4], p[5], p[6]],
                };
                out.push(Curve(vec![], Some(v)));
                12 + k * 4
            }
            _ => return None,
        };
        at += len.next_multiple_of(4);
    }
    Some(out)
}

impl Lut {
    fn read(b: &[u8]) -> Option<Self> {
        let (i, o) = (*b.get(8)? as usize, *b.get(9)? as usize);
        if !(3..=4).contains(&i) || !(3..=4).contains(&o) {
            return None;
        }
        match b.get(..4)? {
            kind @ (b"mft1" | b"mft2") => {
                let wide = kind == b"mft2";
                let g = *b.get(10)? as usize;
                let (n_in, n_out, mut at) = if wide { (u16at(b, 48)?, u16at(b, 50)?, 52) } else { (256, 256, 48) };
                if g < 2 || !(2..=4096).contains(&n_in) || !(2..=4096).contains(&n_out) {
                    return None;
                }
                let size = if wide { 2 } else { 1 };
                let mut take = |n: usize| {
                    let v = numbers(b, at, n, wide);
                    at += n * size;
                    v
                };
                let first = take(i * n_in)?.chunks(n_in).map(|c| Curve(c.to_vec(), None)).collect();
                let clut = take(g.checked_pow(i as u32)?.checked_mul(o)?)?;
                let last = take(o * n_out)?.chunks(n_out).map(|c| Curve(c.to_vec(), None)).collect();
                Some(Self { first, grid: vec![g; i], clut, out: o, middle: vec![], matrix: None, last, old_lab: wide })
            }
            // Dal dispositivo a Lab: A, griglia, M, matrice, B. Al contrario
            // (`mBA `) lo stesso, a rovescio.
            kind @ (b"mAB " | b"mBA ") => {
                let off: Vec<usize> = (0..5).map(|k| u32at(b, 12 + k * 4)).collect::<Option<_>>()?;
                let [pb, pm, pmc, pc, pa] = off[..] else { return None };
                let to_lab = kind == b"mAB ";
                let (dev, lab) = if to_lab { (i, o) } else { (o, i) };
                let get = |at: usize, n: usize| if at == 0 { Some(vec![]) } else { curves(b, at, n) };
                let (cb, cm, ca) = (get(pb, lab)?, get(pmc, lab)?, get(pa, dev)?);
                let matrix = if pm == 0 { None } else { Some((0..12).map(|k| fixed(b, pm + k * 4)).collect::<Option<Vec<_>>>()?.try_into().ok()?) };
                // Senza griglia non è una stampante.
                if pc == 0 {
                    return None;
                }
                let grid: Vec<usize> = b.get(pc..pc + i)?.iter().map(|g| *g as usize).collect();
                if grid.iter().any(|g| *g < 2) {
                    return None;
                }
                let n = grid.iter().try_fold(o, |a, g| a.checked_mul(*g))?;
                let clut = numbers(b, pc + 20, n, *b.get(pc + 16)? == 2)?;
                Some(if to_lab { Self { first: ca, grid, clut, out: o, middle: cm, matrix, last: cb, old_lab: false } } else { Self { first: cb, grid, clut, out: o, middle: vec![], matrix: None, last: ca, old_lab: false }.before(cm, matrix)? })
            }
            _ => None,
        }
    }

    /// `mBA ` con matrice e curve M prima della griglia: raro, non si usa.
    fn before(self, m: Vec<Curve>, x: Option<[f64; 12]>) -> Option<Self> {
        let plain = x.is_none_or(|x| x.iter().enumerate().all(|(i, v)| (v - f64::from(u8::from(i < 9 && i % 4 == 0))).abs() < 1e-3));
        (plain && m.iter().all(|c| (c.at(0.5) - 0.5).abs() < 1e-3)).then_some(self)
    }

    fn eval(&self, x: &[f64]) -> Vec<f64> {
        let n = self.grid.len();
        let mut base = [0usize; 4];
        let mut f = [0f64; 4];
        for k in 0..n {
            let v = self.first.get(k).map_or(x[k], |c| c.at(x[k])).clamp(0.0, 1.0) * (self.grid[k] - 1) as f64;
            base[k] = (v as usize).min(self.grid[k] - 2);
            f[k] = v - base[k] as f64;
        }
        let mut out = vec![0f64; self.out];
        for c in 0..1usize << n {
            let (mut w, mut at) = (1.0, 0);
            for k in 0..n {
                let up = c >> k & 1;
                w *= if up == 1 { f[k] } else { 1.0 - f[k] };
                at = at * self.grid[k] + base[k] + up;
            }
            if w > 0.0 {
                for (o, v) in out.iter_mut().zip(&self.clut[at * self.out..]) {
                    *o += w * v;
                }
            }
        }
        for (o, c) in out.iter_mut().zip(&self.middle) {
            *o = c.at(*o);
        }
        if let (Some(m), &[a, b, c]) = (&self.matrix, &out[..]) {
            out = (0..3).map(|r| (m[r * 3] * a + m[r * 3 + 1] * b + m[r * 3 + 2] * c + m[9 + r]).clamp(0.0, 1.0)).collect();
        }
        for (o, c) in out.iter_mut().zip(&self.last) {
            *o = c.at(*o);
        }
        out
    }
}

/// Profilo di una stampante: dal colore a carta e inchiostri e ritorno.
pub struct Profile {
    /// Percettivo, dal Lab al dispositivo: quello che usa il driver per le foto.
    to_device: Lut,
    /// Colorimetrico, dal dispositivo al Lab: quello che si vede sul foglio.
    to_lab: Lut,
}

impl Profile {
    pub fn read(b: &[u8]) -> Option<Self> {
        if b.get(36..40)? != b"acsp" || b.get(12..16)? != b"prtr" || b.get(20..24)? != b"Lab " {
            return None;
        }
        let n = u32at(b, 128)?.min(200);
        let tag = |want: &[u8; 4]| -> Option<Lut> {
            (0..n).map(|i| 132 + i * 12).find(|p| b.get(*p..p + 4) == Some(want)).and_then(|p| {
                let (at, len) = (u32at(b, p + 4)?, u32at(b, p + 8)?);
                Lut::read(b.get(at..at.checked_add(len)?)?)
            })
        };
        Some(Self { to_device: tag(b"B2A0")?, to_lab: tag(b"A2B1").or_else(|| tag(b"A2B0"))? }).filter(|p| p.to_device.out == p.to_lab.grid.len() && p.to_lab.out == 3 && p.to_device.grid.len() == 3)
    }

    /// Il colore (Lab, bianco della carta = 100) che esce chiedendo `lab`.
    pub fn printed(&self, lab: V3) -> V3 {
        let k = if self.to_device.old_lab { 65280.0 / 65535.0 } else { 1.0 };
        let q = [lab[0] / 100.0 * k, (lab[1] + 128.0) / 255.0 * k, (lab[2] + 128.0) / 255.0 * k];
        let r = self.to_lab.eval(&self.to_device.eval(&q));
        let k = if self.to_lab.old_lab { 65535.0 / 65280.0 } else { 1.0 };
        [r[0] * k * 100.0, r[1] * k * 255.0 - 128.0, r[2] * k * 255.0 - 128.0]
    }

    /// Per ogni colore dello schermo (17 livelli per canale, rosso per primo)
    /// quello che si vedrà sulla carta, in sRGB.
    pub fn table(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(SIDE.pow(3) * 3);
        for i in 0..SIDE.pow(3) {
            let c = [i / SIDE / SIDE, i / SIDE % SIDE, i % SIDE].map(|v| v as f64 / (SIDE - 1) as f64);
            out.extend(to_srgb(self.printed(to_lab(c))).map(|v| (v * 255.0).round() as u8));
        }
        out
    }

    /// Luminosità (L*) del nero più scuro.
    pub fn black(&self) -> f64 {
        self.printed([0.0; 3])[0].clamp(0.0, 100.0)
    }
}

/// Da sRGB a Lab con il bianco D50, come nei profili.
pub fn to_lab(c: V3) -> V3 {
    let l = c.map(|x| if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) });
    let f = |a: V3, w: f64| {
        let t = (a[0] * l[0] + a[1] * l[1] + a[2] * l[2]) / w;
        if t > 216.0 / 24389.0 { t.cbrt() } else { (24389.0 / 27.0 * t + 16.0) / 116.0 }
    };
    let (x, y, z) = (f([0.436_074_7, 0.385_064_9, 0.143_080_4], 0.96422), f([0.222_504_5, 0.716_878_6, 0.060_616_9], 1.0), f([0.013_932_2, 0.097_104_5, 0.714_173_3], 0.82521));
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

pub fn to_srgb(o: V3) -> V3 {
    let y = (o[0] + 16.0) / 116.0;
    let f = |t: f64, w: f64| w * if t > 6.0 / 29.0 { t * t * t } else { (116.0 * t - 16.0) * 27.0 / 24389.0 };
    let (x, z, y) = (f(y + o[1] / 500.0, 0.96422), f(y - o[2] / 200.0, 0.82521), f(y, 1.0));
    [3.133_856_1 * x - 1.616_866_7 * y - 0.490_614_6 * z, -0.978_768_4 * x + 1.916_141_5 * y + 0.033_454 * z, 0.071_945_3 * x - 0.228_991_4 * y + 1.405_242_7 * z].map(|v| (if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.max(0.0).powf(1.0 / 2.4) - 0.055 }).clamp(0.0, 1.0))
}

/// Cartelle dei profili colore del sistema.
fn folders() -> Vec<PathBuf> {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        vec![root.join(r"System32\spool\drivers\color")]
    } else {
        ["/usr/share/color/icc", "/var/lib/color/icc", "/Library/ColorSync/Profiles"].iter().map(PathBuf::from).collect()
    }
}

/// Il profilo più adatto fra i `names`: quello che il driver dice di usare, o
/// uno con il modello della stampante e la superficie della carta nel nome.
fn choose<'a>(names: &'a [String], said: Option<&str>, driver: &str, finish: Option<&str>) -> Option<&'a String> {
    if let Some(n) = said.and_then(|s| names.iter().find(|n| n.eq_ignore_ascii_case(s))) {
        return Some(n);
    }
    let words = |t: &str| t.to_ascii_uppercase().split(|c: char| !c.is_ascii_alphanumeric()).map(str::to_string).collect::<Vec<_>>();
    // «EPSON SL-D800 Series» → D800; «DP-DS620» → DS620.
    let model = words(driver).into_iter().find(|w| w.len() >= 4 && w.chars().any(|c| c.is_ascii_digit()) && w.starts_with(|c: char| c.is_ascii_alphabetic()))?;
    let of = |n: &str| {
        let l = n.to_ascii_lowercase();
        if l.contains("matte") {
            "matte"
        } else if ["luster", "lustre", "satin", "semi"].iter().any(|w| l.contains(w)) {
            "satin"
        } else {
            "gloss"
        }
    };
    let mine: Vec<&String> = names.iter().filter(|n| words(n).contains(&model)).collect();
    mine.iter().find(|n| Some(of(n)) == finish).or_else(|| mine.first().filter(|_| finish.is_none())).copied()
}

/// Cerca e legge il profilo (bloccante): nome e profilo.
pub fn find(said: Option<&str>, driver: &str, finish: Option<&str>) -> Option<(String, Profile)> {
    for dir in folders() {
        let names: Vec<String> = std::fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| [".icc", ".icm"].iter().any(|x| n.to_ascii_lowercase().ends_with(x))).collect();
        if let Some(n) = choose(&names, said, driver, finish) {
            let path = dir.join(n);
            if std::fs::metadata(&path).is_ok_and(|m| m.len() <= 16 << 20) {
                if let Some(p) = std::fs::read(&path).ok().and_then(|b| Profile::read(&b)) {
                    return Some((n.clone(), p));
                }
            }
        }
    }
    None
}

/// Che carta c'è sotto: superficie e, se si trova il profilo colore del
/// driver, il nero più scuro e come cambiano i colori.
#[derive(serde::Serialize, Default, Clone)]
pub struct Paper {
    pub finish: Option<&'static str>,
    pub paper: Option<String>,
    pub profile: Option<String>,
    pub black: Option<f64>,
    /// Tabella 17×17×17 da sRGB a sRGB stampato, in base64.
    pub table: Option<String>,
}

/// La carta di una coda di stampa (bloccante).
pub fn paper_of(queue: &str) -> Paper {
    paper_for(queue, None)
}

/// Come [`paper_of`], ma per la superficie scelta da chi stampa (gloss, satin o
/// matte): se non è quella montata, conta solo il suo profilo (bloccante).
pub fn paper_for(queue: &str, want: Option<&str>) -> Paper {
    use base64::Engine as _;
    let mut out = Paper::default();
    let driver = lanusb_core::spooler::windows_queue_state(queue).map(|q| q.driver).unwrap_or_else(|| queue.replace('_', " "));
    let mut said = None;
    if let Some((r, _)) = crate::surelab::is_one(&driver).then(|| crate::surelab::status(queue, &driver)).flatten() {
        out.paper = r.paper.map(|p| p.2).filter(|n| !n.is_empty());
        out.finish = out.paper.as_deref().and_then(crate::surelab::finish);
        // Il profilo dell'ultima stampa vale solo per la stessa superficie.
        said = r.profile.filter(|p| out.finish.is_none() || crate::surelab::finish(p) == out.finish);
    }
    if let Some(w) = ["gloss", "satin", "matte"].into_iter().find(|w| want == Some(*w) && out.finish != Some(*w)) {
        out = Paper { finish: Some(w), ..Paper::default() };
        said = None;
    }
    if let Some((name, p)) = find(said.as_deref(), &driver, out.finish) {
        out.finish = out.finish.or_else(|| crate::surelab::finish(&name));
        out.black = Some(p.black());
        out.table = Some(base64::engine::general_purpose::STANDARD.encode(p.table()));
        out.profile = Some(name);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Profilo di prova: stampante RGB con griglia 2×2×2, bianco 95 e nero 20.
    fn small() -> Vec<u8> {
        let lut = |clut: &[[u16; 3]; 8]| {
            let mut b = b"mft2\0\0\0\0\x03\x03\x02\0".to_vec();
            b.extend([0u8; 36]);
            b.extend([0, 2, 0, 2]);
            for _ in 0..3 {
                b.extend([0, 0, 0xFF, 0xFF]);
            }
            for v in clut.iter().flatten() {
                b.extend(v.to_be_bytes());
            }
            for _ in 0..3 {
                b.extend([0, 0, 0xFF, 0xFF]);
            }
            b
        };
        // Lab → grigi: i tre canali seguono L. Dispositivo → L da 20 a 95.
        let l = |v: f64| (v / 100.0 * 65280.0) as u16;
        let mid = 0x8000;
        let b2a = lut(&std::array::from_fn(|i| [if i >= 4 { 0xFFFF } else { 0 }; 3]));
        let a2b = lut(&std::array::from_fn(|i| [l(20.0 + 75.0 * f64::from((i as u32).count_ones()) / 3.0), mid, mid]));
        let mut b = vec![0u8; 128];
        b[12..16].copy_from_slice(b"prtr");
        b[16..20].copy_from_slice(b"RGB ");
        b[20..24].copy_from_slice(b"Lab ");
        b[36..40].copy_from_slice(b"acsp");
        b.extend(2u32.to_be_bytes());
        let at = 132 + 24;
        for (n, o, len) in [(b"B2A0", at, b2a.len()), (b"A2B1", at + b2a.len(), a2b.len())] {
            b.extend(n);
            b.extend((o as u32).to_be_bytes());
            b.extend((len as u32).to_be_bytes());
        }
        b.extend(b2a);
        b.extend(a2b);
        b
    }

    #[test]
    fn a_paper_has_its_own_white_and_black() {
        let p = Profile::read(&small()).unwrap();
        assert!((p.black() - 20.0).abs() < 0.2, "{}", p.black());
        // 65280 su 65535: il bianco chiesto non arriva in fondo alla griglia.
        let w = p.printed([100.0, 0.0, 0.0]);
        assert!((w[0] - 94.7).abs() < 0.3 && w[1].abs() < 0.1, "{w:?}");
        let t = p.table();
        assert_eq!(t.len(), 17 * 17 * 17 * 3);
        assert!(t[0] > 40 && t[t.len() - 1] < 245);
    }

    #[test]
    fn broken_profiles_are_refused() {
        let b = small();
        for n in (0..b.len()).step_by(7) {
            assert!(Profile::read(&b[..n]).is_none(), "{n}");
        }
        for i in 0..b.len() {
            let mut x = b.clone();
            x[i] ^= 0xFF;
            if let Some(p) = Profile::read(&x) {
                p.table();
            }
        }
    }

    #[test]
    fn the_right_profile_is_chosen() {
        let n: Vec<String> = ["sRGB.icm", "Epson SL-D800 SureLab Pro-S Paper Luster.icc", "Epson SL-D800 Photo Paper (Glossy).icc", "Epson SL-D700 Glossy.icc", "DS620_v1.icm"].map(String::from).into();
        let c = |said, driver, f| choose(&n, said, driver, f).map(String::as_str);
        assert_eq!(c(Some("epson sl-d800 photo paper (glossy).icc"), "", None), Some(n[2].as_str()));
        assert_eq!(c(None, "EPSON SL-D800 Series", Some("satin")), Some(n[1].as_str()));
        assert_eq!(c(None, "EPSON SL-D700 Series", Some("matte")), None);
        assert_eq!(c(None, "DP-DS620", None), Some(n[4].as_str()));
        assert_eq!(c(None, "HP LaserJet", None), None);
    }

    #[test]
    fn lab_round_trip() {
        for c in [[0.0; 3], [1.0; 3], [0.2, 0.5, 0.8], [0.9, 0.1, 0.3]] {
            let r = to_srgb(to_lab(c));
            assert!(c.iter().zip(r).all(|(a, b)| (a - b).abs() < 0.002), "{c:?} {r:?}");
        }
        let w = to_lab([1.0; 3]);
        assert!((w[0] - 100.0).abs() < 0.01 && w[1].abs() < 0.05 && w[2].abs() < 0.05, "{w:?}");
    }

    /// Con `ICC_PROVA=file` stampa la tabella, per confrontarla con altri programmi.
    #[test]
    fn table_of_a_given_profile() {
        if let Ok(f) = std::env::var("ICC_PROVA") {
            let p = Profile::read(&std::fs::read(&f).unwrap()).unwrap();
            std::fs::write(format!("{}.tab", std::env::var("ICC_USCITA").unwrap()), p.table()).unwrap();
        }
    }
}
