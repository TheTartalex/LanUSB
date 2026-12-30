//! **Correzione dei colori di una stampante**, trovata stampando e rileggendo
//! il foglio dei colori (`gui/colors.js`). È una tabella 17×17×17 da sRGB a
//! sRGB, una per ogni carta, in `colori.json`.
//!
//! Se nelle impostazioni del dispositivo è attiva, il server la applica a ogni
//! foto prima di darla al driver, da qualunque parte arrivi: Stampa foto,
//! ordini dei clienti, cabina, cartelle, ristampe. L'originale non cambia.

use std::path::{Path, PathBuf};

const SIDE: usize = 17;
const BYTES: usize = SIDE * SIDE * SIDE * 3;

/// Campioni e correzioni: stampante → carta → dati (`colori.json`).
pub type Colors = std::collections::BTreeMap<String, std::collections::BTreeMap<String, serde_json::Value>>;

pub fn read(data_dir: &Path) -> Colors {
    std::fs::read(data_dir.join("colori.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

#[derive(Clone, PartialEq, Debug)]
pub struct Lut(Vec<u8>);

impl Lut {
    pub fn parse(text: &str) -> Option<Self> {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.decode(text).ok().filter(|b| b.len() == BYTES).map(Self)
    }

    /// La correzione scelta per questa stampante e questa carta.
    pub fn of(all: &Colors, device: &str, finish: Option<&str>) -> Option<Self> {
        let e = all.get(device)?.get(finish.unwrap_or("any"))?;
        // Finché si sta ancora cercando il valore migliore non vale.
        e.get("done")?.as_bool().filter(|d| *d)?;
        Self::parse(e.get("lut")?.as_str()?)
    }

    fn pixel(&self, p: [u8; 3]) -> [u8; 3] {
        // Interi: 0…255 sui 16 intervalli, in 255esimi.
        let at = |v: u8| {
            let x = usize::from(v) * (SIDE - 1);
            let i = (x / 255).min(SIDE - 2);
            (i, (x - i * 255) as u32)
        };
        let ((r, fr), (g, fg), (b, fb)) = (at(p[0]), at(p[1]), at(p[2]));
        let i = (r * SIDE * SIDE + g * SIDE + b) * 3;
        let (dr, dg, db) = (SIDE * SIDE * 3, SIDE * 3, 3);
        [0, 1, 2].map(|k| {
            let v = |o: usize| u32::from(self.0[i + k + o]);
            let mix = |a: u32, b: u32, f: u32| a * (255 - f) + b * f;
            let side = |o: usize| u64::from(mix(mix(v(o), v(o + db), fb), mix(v(o + dg), v(o + dg + db), fb), fg));
            let all = side(0) * u64::from(255 - fr) + side(dr) * u64::from(fr);
            ((all + 255 * 255 * 255 / 2) / (255 * 255 * 255)) as u8
        })
    }

    /// Cambia i punti RGB, usando qualche processore se sono tanti.
    pub fn apply(&self, rgb: &mut [u8]) {
        let n = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 4);
        let part = (rgb.len() / 3).div_ceil(n).max(1 << 16) * 3;
        std::thread::scope(|s| {
            for c in rgb.chunks_mut(part) {
                s.spawn(|| c.as_chunks_mut::<3>().0.iter_mut().for_each(|p| *p = self.pixel(*p)));
            }
        });
    }
}

/// Una copia corretta di `file`, da cancellare dopo la stampa. `Err` dice
/// perché non si può (il formato non si sa leggere).
pub fn corrected(file: &Path, lut: &Lut) -> Result<PathBuf, String> {
    use std::io::Read as _;
    let mut start = [0u8; 8];
    std::fs::File::open(file).and_then(|mut f| f.read_exact(&mut start)).map_err(|e| e.to_string())?;
    let out = |ext: &str| file.with_extension(format!("colori.{ext}"));
    let (path, done) = match start {
        [0xFF, 0xD8, ..] => return crate::photo_prep::prepare(file, Some(lut)).ok_or_else(|| "JPEG non leggibile".into()),
        [0x89, b'P', b'N', b'G', ..] => (out("png"), png_file(file, &out("png"), lut)),
        [b'I', b'I', 42, 0, ..] => (out("tif"), tiff_file(file, &out("tif"), lut)),
        _ => return Err("formato senza correzione".into()),
    };
    if done.is_err() {
        let _ = std::fs::remove_file(&path);
    }
    done.map(|()| path)
}

fn png_file(from: &Path, to: &Path, lut: &Lut) -> Result<(), String> {
    let say = |e: &dyn std::fmt::Display| e.to_string();
    let mut d = png::Decoder::new_with_limits(std::io::BufReader::new(std::fs::File::open(from).map_err(|e| say(&e))?), png::Limits { bytes: 1 << 30 });
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = d.read_info().map_err(|e| say(&e))?;
    let mut px = vec![0u8; r.output_buffer_size().ok_or("PNG troppo grande")?];
    let i = r.next_frame(&mut px).map_err(|e| say(&e))?;
    px.truncate(i.buffer_size());
    // Le parti trasparenti si stampano sulla carta bianca.
    let over = |v: u8, a: u8| (u32::from(v) * u32::from(a) + 255 * (255 - u32::from(a)) + 127).div_euclid(255) as u8;
    let mut rgb: Vec<u8> = match i.color_type {
        png::ColorType::Rgb => px,
        png::ColorType::Rgba => px.as_chunks::<4>().0.iter().flat_map(|p| [over(p[0], p[3]), over(p[1], p[3]), over(p[2], p[3])]).collect(),
        png::ColorType::Grayscale => px.iter().flat_map(|v| [*v; 3]).collect(),
        png::ColorType::GrayscaleAlpha => px.as_chunks::<2>().0.iter().flat_map(|p| [over(p[0], p[1]); 3]).collect(),
        png::ColorType::Indexed => return Err("PNG a tavolozza".into()),
    };
    lut.apply(&mut rgb);
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(to).map_err(|e| say(&e))?), i.width, i.height);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::Fast);
    let mut w = e.write_header().map_err(|e| say(&e))?;
    w.write_image_data(&rgb).map_err(|e| say(&e))?;
    w.finish().map_err(|e| say(&e))
}

/// I TIFF di «Stampa foto» (RGB a 8 bit, non compressi, anche con più pagine
/// che usano la stessa immagine): si cambiano i punti al loro posto.
fn tiff_file(from: &Path, to: &Path, lut: &Lut) -> Result<(), String> {
    let mut b = std::fs::read(from).map_err(|e| e.to_string())?;
    let mut strips = strips(&b).ok_or("TIFF di un altro tipo")?;
    strips.sort_unstable();
    strips.dedup();
    if strips.windows(2).any(|w| w[0].0 + w[0].1 > w[1].0) {
        return Err("TIFF non valido".into());
    }
    for (at, len) in strips {
        lut.apply(b.get_mut(at..at + len).ok_or("TIFF tronco")?);
    }
    std::fs::write(to, b).map_err(|e| e.to_string())
}

/// Dove stanno i punti: (inizio, lunghezza) di ogni striscia di ogni pagina.
fn strips(b: &[u8]) -> Option<Vec<(usize, usize)>> {
    let u16_ = |o: usize| b.get(o..o + 2).map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])));
    let u32_ = |o: usize| b.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let (mut out, mut ifd, mut pages) = (Vec::new(), u32_(4)?, 0);
    while ifd != 0 {
        pages += 1;
        if pages > 1000 {
            return None;
        }
        let n = u16_(ifd)?;
        // Valori di una voce: dentro la voce se stanno in 4 byte, se no altrove.
        let tag = |id: usize| -> Option<Vec<usize>> {
            let e = (0..n).map(|k| ifd + 2 + k * 12).find(|&e| u16_(e) == Some(id))?;
            let (size, count) = (if u16_(e + 2)? == 3 { 2 } else { 4 }, u32_(e + 4)?);
            let at = if size * count <= 4 { e + 8 } else { u32_(e + 8)? };
            (count <= 100_000).then_some(())?;
            (0..count).map(|k| if size == 2 { u16_(at + k * 2) } else { u32_(at + k * 4) }).collect()
        };
        let one = |id: usize, or: usize| tag(id).map_or(Some(or), |v| v.first().copied());
        if tag(258)? != [8, 8, 8] || one(259, 1)? != 1 || one(262, 0)? != 2 || one(277, 1)? != 3 || one(284, 1)? != 1 {
            return None;
        }
        let (at, len) = (tag(273)?, tag(279)?);
        if at.len() != len.len() || len.iter().any(|l| l % 3 != 0) {
            return None;
        }
        out.extend(at.into_iter().zip(len));
        ifd = u32_(ifd + 2 + n * 12)?;
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Una tabella da una formula.
    pub(crate) fn lut(f: impl Fn([u8; 3]) -> [u8; 3]) -> Lut {
        let n = |i: usize| (i * 255 / (SIDE - 1)) as u8;
        Lut((0..SIDE).flat_map(|r| (0..SIDE).flat_map(move |g| (0..SIDE).map(move |b| [r, g, b]))).flat_map(|c| f(c.map(n))).collect())
    }

    #[test]
    fn a_table_changes_the_colours_between_its_points() {
        let same = lut(|c| c);
        for c in [[0, 0, 0], [255, 255, 255], [1, 100, 254], [13, 77, 200], [255, 0, 128]] {
            assert!(same.pixel(c).iter().zip(c).all(|(a, b)| a.abs_diff(b) <= 1), "{c:?} {:?}", same.pixel(c));
        }
        let swap = lut(|[r, g, b]| [b, g, 255 - r]);
        let mut px: Vec<u8> = [10, 100, 200].repeat(200_000);
        swap.apply(&mut px);
        assert!(px.chunks(3).all(|p| p[0].abs_diff(200) <= 1 && p[1].abs_diff(100) <= 1 && p[2].abs_diff(245) <= 1), "{:?}", &px[..3]);
    }

    #[test]
    fn only_a_finished_correction_of_this_paper_counts() {
        use base64::Engine as _;
        let t = base64::engine::general_purpose::STANDARD.encode(lut(|c| c).0);
        let all: Colors = serde_json::from_value(serde_json::json!({ "d800": { "satin": { "lut": t, "done": true }, "gloss": { "lut": t, "done": false } }, "ds620": { "any": { "lut": "AAAA", "done": true } } })).unwrap();
        assert!(Lut::of(&all, "d800", Some("satin")).is_some());
        assert!(Lut::of(&all, "d800", Some("gloss")).is_none() && Lut::of(&all, "d800", None).is_none());
        assert!(Lut::of(&all, "ds620", None).is_none() && Lut::of(&all, "altra", None).is_none());
    }

    #[test]
    fn png_with_transparency_and_tiff_with_repeated_pages() {
        let d = tempfile::tempdir().unwrap();
        let dark = lut(|c| c.map(|v| v / 2));
        let f = d.path().join("a.png");
        let mut e = png::Encoder::new(std::fs::File::create(&f).unwrap(), 2, 1);
        e.set_color(png::ColorType::Rgba);
        e.write_header().unwrap().write_image_data(&[200, 100, 50, 255, 0, 0, 0, 0]).unwrap();
        let out = corrected(&f, &dark).unwrap();
        let mut r = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&out).unwrap())).read_info().unwrap();
        let mut px = vec![0; r.output_buffer_size().unwrap()];
        r.next_frame(&mut px).unwrap();
        assert!(px.iter().zip([100u8, 50, 25, 127, 127, 127]).all(|(a, b)| a.abs_diff(b) <= 1), "{px:?}");
        // Due pagine con la stessa immagine: si corregge una volta sola.
        let mut t = b"II*\0\x0e\0\0\0".to_vec();
        t.extend([200, 100, 50, 40, 40, 40]);
        for k in 0..2u32 {
            let next = if k == 0 { t.len() as u32 + 2 + 9 * 12 + 4 + 6 } else { 0 };
            let bits = t.len() as u32 + 2 + 9 * 12 + 4;
            t.extend(9u16.to_le_bytes());
            for (id, ty, n, v) in [(256u16, 4u16, 1u32, 2u32), (257, 4, 1, 1), (258, 3, 3, bits), (259, 3, 1, 1), (262, 3, 1, 2), (273, 4, 1, 8), (277, 3, 1, 3), (278, 4, 1, 1), (279, 4, 1, 6)] {
                t.extend(id.to_le_bytes());
                t.extend(ty.to_le_bytes());
                t.extend(n.to_le_bytes());
                t.extend(v.to_le_bytes());
            }
            t.extend(next.to_le_bytes());
            t.extend([8, 0, 8, 0, 8, 0]);
        }
        let f = d.path().join("b.tif");
        std::fs::write(&f, &t).unwrap();
        let o = std::fs::read(corrected(&f, &dark).unwrap()).unwrap();
        assert!(o[8..14].iter().zip([100u8, 50, 25, 20, 20, 20]).all(|(a, b)| a.abs_diff(b) <= 1), "{:?}", &o[8..14]);
        assert_eq!(o[14..], t[14..]);
        for (n, b) in [("c.tif", &t[..40]), ("d.gif", b"GIF89a....".as_slice()), ("e.pdf", b"%PDF-1.7 ..")] {
            std::fs::write(d.path().join(n), b).unwrap();
            assert!(corrected(&d.path().join(n), &dark).is_err(), "{n}");
        }
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 7, "niente avanzi");
    }
}
