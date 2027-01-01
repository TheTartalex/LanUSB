//! Foto **HEIC** di iPhone e Samsung: né Chrome né Windows, di solito, le aprono.
//! Qui si legge il contenitore (ISO 23008-12): i riquadri HEVC di cui è fatta la
//! foto, come si affiancano, come si gira e con quali colori. I riquadri li
//! decodifica l'ffmpeg incluso in LanUSB; il resto si fa qui, e ne esce una JPEG
//! dritta e in sRGB.
//!
//! Il file arriva da fuori: ogni lunghezza si controlla, niente si dà per buono.

use crate::photo_prep::{matrix_profile, turn, ToSrgb};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// I punti che si accettano: oltre non c'è telefono che arrivi.
const MOST: usize = 220_000_000;
/// Un riquadro alla volta è questione di secondi: poi qualcosa non va.
const LIMIT: Duration = Duration::from_secs(60);

/// Le prime lettere dicono se è una foto HEIC (le AVIF le aprono i browser).
pub fn is_heic(b: &[u8]) -> bool {
    b.len() > 16 && &b[4..8] == b"ftyp" && {
        let n = (be(b, 0, 4).unwrap_or(0) as usize).clamp(16, b.len().min(128));
        b[8..n].as_chunks::<4>().0.iter().any(|k| matches!(k, b"heic" | b"heix" | b"heim" | b"heis"))
    }
}

/// Numero di `n` byte in `at`.
fn be(b: &[u8], at: usize, n: usize) -> Option<u64> {
    Some(b.get(at..at.checked_add(n)?)?.iter().fold(0, |s, v| s << 8 | u64::from(*v)))
}

/// Lettore in ordine.
struct Rd<'a>(&'a [u8], usize);

impl<'a> Rd<'a> {
    fn n(&mut self, n: usize) -> Option<u64> {
        let v = be(self.0, self.1, n)?;
        self.1 += n;
        Some(v)
    }
    fn u(&mut self, n: usize) -> Option<usize> {
        usize::try_from(self.n(n)?).ok()
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let v = self.0.get(self.1..self.1.checked_add(n)?)?;
        self.1 += n;
        Some(v)
    }
}

/// I riquadri («box») uno dietro l'altro: nome e contenuto.
fn boxes(b: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let (mut out, mut at) = (Vec::new(), 0usize);
    while let (Some(size), Some(kind)) = (be(b, at, 4), b.get(at + 4..at + 8)) {
        let (head, size) = match size {
            0 => (8, (b.len() - at) as u64),
            1 => match be(b, at + 8, 8) {
                Some(s) => (16, s),
                None => break,
            },
            s => (8, s),
        };
        let Some(end) = usize::try_from(size).ok().filter(|s| *s >= head).and_then(|s| at.checked_add(s)).filter(|e| *e <= b.len()) else { break };
        out.push(([kind[0], kind[1], kind[2], kind[3]], &b[at + head..end]));
        at = end;
        if out.len() > 4096 {
            break;
        }
    }
    out
}

fn find<'a>(l: &[([u8; 4], &'a [u8])], kind: &[u8; 4]) -> Option<&'a [u8]> {
    l.iter().find(|(k, _)| k == kind).map(|(_, b)| *b)
}

/// Dove sta una voce (0 = nel file, 1 = in `idat`) e i suoi pezzi: da, quanti byte.
type Place = (u64, Vec<(usize, usize)>);

/// Quel che serve del contenitore.
struct Meta<'a> {
    file: &'a [u8],
    idat: &'a [u8],
    primary: u64,
    kinds: HashMap<u64, [u8; 4]>,
    places: HashMap<u64, Place>,
    tiles: HashMap<u64, Vec<u64>>,
    /// La miniatura della foto principale.
    small: Option<u64>,
    props: Vec<([u8; 4], &'a [u8])>,
    has: HashMap<u64, Vec<usize>>,
}

impl<'a> Meta<'a> {
    fn read(file: &'a [u8]) -> Option<Self> {
        let top = boxes(file);
        let inner = boxes(find(&top, b"meta")?.get(4..)?);
        let mut r = Rd(find(&inner, b"pitm")?, 0);
        let v = r.n(4)? >> 24;
        let primary = r.n(if v == 0 { 2 } else { 4 })?;

        let mut kinds = HashMap::new();
        let b = find(&inner, b"iinf")?;
        let skip = if *b.first()? == 0 { 6 } else { 8 };
        for (k, e) in boxes(b.get(skip..)?) {
            let v = e.first().copied().unwrap_or(0);
            if &k == b"infe" && v >= 2 {
                let mut r = Rd(e, 4);
                let id = r.n(if v == 2 { 2 } else { 4 })?;
                r.n(2)?;
                kinds.insert(id, r.take(4)?.try_into().ok()?);
            }
        }

        let (mut tiles, mut small) = (HashMap::new(), None);
        if let Some(b) = find(&inner, b"iref") {
            let w = if *b.first()? == 0 { 2 } else { 4 };
            for (k, e) in boxes(b.get(4..)?) {
                let mut r = Rd(e, 0);
                let from = r.n(w)?;
                let n = r.u(2)?;
                let to = (0..n).map(|_| r.n(w)).collect::<Option<Vec<_>>>()?;
                match &k {
                    b"dimg" => { tiles.insert(from, to); }
                    b"thmb" if to.contains(&primary) => small = Some(from),
                    _ => {}
                }
            }
        }

        let iprp = boxes(find(&inner, b"iprp")?);
        let props = boxes(find(&iprp, b"ipco")?);
        let mut has: HashMap<u64, Vec<usize>> = HashMap::new();
        for (_, b) in iprp.iter().filter(|(k, _)| k == b"ipma") {
            let mut r = Rd(b, 0);
            let vf = r.n(4)?;
            let (v, wide) = (vf >> 24, vf & 1 == 1);
            for _ in 0..r.n(4)? {
                let id = r.n(if v == 0 { 2 } else { 4 })?;
                for _ in 0..r.n(1)? {
                    let p = if wide { r.u(2)? & 0x7FFF } else { r.u(1)? & 0x7F };
                    if p > 0 {
                        has.entry(id).or_default().push(p - 1);
                    }
                }
            }
        }
        Some(Self { file, idat: find(&inner, b"idat").unwrap_or(&[]), primary, kinds, places: places(find(&inner, b"iloc")?)?, tiles, small, props, has })
    }

    /// Le proprietà di una voce, nell'ordine in cui si applicano.
    fn of(&self, id: u64) -> impl Iterator<Item = (usize, [u8; 4], &'a [u8])> + '_ {
        self.has.get(&id).into_iter().flatten().filter_map(|i| self.props.get(*i).map(|(k, b)| (*i, *k, *b)))
    }

    fn data(&self, id: u64) -> Option<Vec<u8>> {
        let (how, parts) = self.places.get(&id)?;
        let from = match how {
            0 => self.file,
            1 => self.idat,
            _ => return None,
        };
        let mut out = Vec::new();
        for (at, n) in parts {
            out.extend(if *n == 0 { from.get(*at..)? } else { from.get(*at..at.checked_add(*n)?)? });
            // I pezzi possono ripetersi: una foto non è mai più grande del suo file.
            if out.len() > from.len() {
                return None;
            }
        }
        Some(out)
    }

    fn size(&self, id: u64) -> Option<(usize, usize)> {
        let b = self.of(id).find(|(_, k, _)| k == b"ispe")?.2;
        let (w, h) = (be(b, 4, 4)? as usize, be(b, 8, 4)? as usize);
        (w > 0 && h > 0 && w.checked_mul(h)? <= MOST).then_some((w, h))
    }
}

/// «iloc»: dove stanno i dati di ogni voce.
fn places(b: &[u8]) -> Option<HashMap<u64, Place>> {
    let mut r = Rd(b, 0);
    let v = r.n(4)? >> 24;
    let s = r.u(2)?;
    let (off, len, base, index) = (s >> 12, s >> 8 & 15, s >> 4 & 15, if v > 0 { s & 15 } else { 0 });
    if [off, len, base, index].iter().any(|n| !matches!(n, 0 | 4 | 8)) {
        return None;
    }
    let mut out = HashMap::new();
    for _ in 0..r.n(if v < 2 { 2 } else { 4 })? {
        let id = r.n(if v < 2 { 2 } else { 4 })?;
        let how = if v > 0 { r.n(2)? & 15 } else { 0 };
        r.n(2)?;
        let from = r.u(base)?;
        let mut l = Vec::new();
        for _ in 0..r.n(2)? {
            r.n(index)?;
            l.push((from.checked_add(r.u(off)?)?, r.u(len)?));
        }
        out.insert(id, (how, l));
    }
    Some(out)
}

/// «hvcC»: i parametri del video, già separati, e quanti byte ha la lunghezza
/// davanti a ogni pezzo.
fn params(b: &[u8]) -> Option<(Vec<u8>, usize)> {
    let mut r = Rd(b, 21);
    let size = (r.u(1)? & 3) + 1;
    let mut out = Vec::new();
    for _ in 0..r.n(1)? {
        r.n(1)?;
        for _ in 0..r.n(2)? {
            let n = r.u(2)?;
            out.extend([0, 0, 0, 1]);
            out.extend(r.take(n)?);
        }
    }
    Some((out, size))
}

/// La foto da rifare: il video con i riquadri in fila e come metterli insieme.
struct Scene {
    video: Vec<u8>,
    tile: (usize, usize),
    cols: usize,
    rows: usize,
    /// Le misure vere: i riquadri dell'ultima fila escono dal bordo.
    size: (usize, usize),
    steps: Vec<Step>,
    icc: Vec<u8>,
    /// Primari, curva, matrice, tutta la scala: se il file li dice.
    nclx: Option<(u64, u64, u64, bool)>,
}

#[derive(Debug, PartialEq)]
enum Step {
    /// x, y, larghezza, altezza.
    Cut(usize, usize, usize, usize),
    /// Come l'orientamento EXIF.
    Turn(u8),
}

/// «clap»: ritaglio, in frazioni, misurato dal centro.
fn cut(b: &[u8], (w, h): (usize, usize)) -> Option<Step> {
    let v: Vec<f64> = (0..8).map(|i| be(b, i * 4, 4).map(|v| v as u32)).collect::<Option<Vec<_>>>()?.as_chunks::<2>().0.iter().enumerate().map(|(i, p)| if i < 2 { f64::from(p[0]) } else { f64::from(p[0].cast_signed()) } / f64::from(p[1].max(1))).collect();
    let (cw, ch) = (v[0].round().clamp(1.0, w as f64), v[1].round().clamp(1.0, h as f64));
    let x = (v[2] + (w as f64 - cw) / 2.0).round().clamp(0.0, w as f64 - cw);
    let y = (v[3] + (h as f64 - ch) / 2.0).round().clamp(0.0, h as f64 - ch);
    Some(Step::Cut(x as usize, y as usize, cw as usize, ch as usize))
}

/// `small`: la miniatura, se c'è.
fn scene(file: &[u8], small: bool) -> Option<Scene> {
    let m = Meta::read(file)?;
    let (top, icc_of) = (if small { m.small? } else { m.primary }, m.primary);
    // «iden»: un'altra voce così com'è, da girare o ritagliare.
    let base = match m.kinds.get(&top)? {
        b"iden" => *m.tiles.get(&top)?.first()?,
        _ => top,
    };
    let (mut ids, mut cols, mut rows, mut size) = (vec![base], 1, 1, None);
    match m.kinds.get(&base)? {
        b"hvc1" | b"hev1" => {}
        b"grid" => {
            let g = m.data(base)?;
            let mut r = Rd(&g, 1);
            let wide = if r.n(1)? & 1 == 1 { 4 } else { 2 };
            (rows, cols) = (r.u(1)? + 1, r.u(1)? + 1);
            size = Some((r.u(wide)?, r.u(wide)?));
            ids = m.tiles.get(&base)?.clone();
        }
        _ => return None,
    }
    if ids.len() != rows * cols {
        return None;
    }
    let tile = m.size(ids[0])?;
    let size = size.unwrap_or(tile);
    let whole = (tile.0.checked_mul(cols)?, tile.1.checked_mul(rows)?);
    if size.0 == 0 || size.1 == 0 || size.0 > whole.0 || size.1 > whole.1 || whole.0.checked_mul(whole.1)? > MOST {
        return None;
    }
    let (mut video, mut last) = (Vec::with_capacity(file.len()), None);
    let mut len = 4;
    for id in &ids {
        if m.size(*id)? != tile {
            return None;
        }
        let (i, _, b) = m.of(*id).find(|(_, k, _)| k == b"hvcC")?;
        if last != Some(i) {
            let (p, n) = params(b)?;
            video.extend(p);
            (len, last) = (n, Some(i));
        }
        let d = m.data(*id)?;
        let mut r = Rd(&d, 0);
        while r.1 < d.len() {
            let n = r.u(len)?;
            video.extend([0, 0, 0, 1]);
            video.extend(r.take(n)?);
        }
    }
    let (mut steps, mut icc, mut nclx, mut now) = (Vec::new(), Vec::new(), None, size);
    for (_, k, b) in m.of(base).chain((base != top).then(|| m.of(top)).into_iter().flatten()) {
        match &k {
            b"clap" => {
                let c = cut(b, now)?;
                if let Step::Cut(_, _, w, h) = c {
                    now = (w, h);
                }
                steps.push(c);
            }
            // Quarti di giro in senso antiorario.
            b"irot" => match b.first()? & 3 {
                1 => { steps.push(Step::Turn(8)); now = (now.1, now.0); }
                2 => steps.push(Step::Turn(3)),
                3 => { steps.push(Step::Turn(6)); now = (now.1, now.0); }
                _ => {}
            },
            b"imir" => steps.push(Step::Turn(if b.first()? & 1 == 0 { 4 } else { 2 })),
            _ => {}
        }
    }
    // I colori possono stare solo sui riquadri.
    for (_, _, b) in m.of(top).chain(m.of(base)).chain(m.of(ids[0])).chain(m.of(icc_of)).filter(|(_, k, _)| k == b"colr") {
        match b.get(..4)? {
            b"prof" | b"rICC" if icc.is_empty() => icc = b[4..].to_vec(),
            b"nclx" if nclx.is_none() => nclx = Some((be(b, 4, 2)?, be(b, 6, 2)?, be(b, 8, 2)?, be(b, 10, 1)? >> 7 == 1)),
            _ => {}
        }
    }
    Some(Scene { video, tile, cols, rows, size, steps, icc, nclx })
}

/// I riquadri decodificati, già affiancati: punti RGB della foto intera.
fn decode(s: &Scene, ffmpeg: &Path) -> Result<Vec<u8>, String> {
    let (tw, th) = s.tile;
    // Il file dice i colori meglio del video, quando li dice. «scale» fa i conti
    // per esteso: con quelli veloci i chiari perdono un livello.
    let mut f = String::new();
    if let Some((_, _, m, full)) = s.nclx {
        let space = match m { 1 => "bt709", 9 | 10 => "bt2020nc", _ => "smpte170m" };
        f = format!("setparams=range={}:colorspace={space},", if full { "pc" } else { "tv" });
    }
    f += "scale=flags=bicubic+accurate_rnd+full_chroma_int+full_chroma_inp";
    let mut c = Command::new(ffmpeg);
    c.args(["-hide_banner", "-nostdin", "-v", "error", "-f", "hevc", "-i", "pipe:0", "-an", "-vf", &f, "-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"]);
    c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let mut child = c.spawn().map_err(|e| e.to_string())?;
    let (mut to, mut from, mut err) = (child.stdin.take().ok_or("stdin")?, child.stdout.take().ok_or("stdout")?, child.stderr.take().ok_or("stderr")?);
    let (w, h) = s.size;
    std::thread::scope(|sc| {
        sc.spawn(move || { let _ = to.write_all(&s.video); });
        let said = sc.spawn(move || { let mut t = Vec::new(); let _ = (&mut err).take(4000).read_to_end(&mut t); let _ = std::io::copy(&mut err, &mut std::io::sink()); String::from_utf8_lossy(&t).trim().to_string() });
        // Se ffmpeg non va avanti si chiude: le letture qui sotto finiscono.
        let (done, wait) = std::sync::mpsc::channel::<()>();
        let guard = sc.spawn(move || {
            if wait.recv_timeout(LIMIT) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                let _ = child.kill();
            }
            let _ = child.wait();
        });
        let mut px = vec![0u8; w * h * 3];
        let mut one = vec![0u8; tw * th * 3];
        let mut got = 0;
        for i in 0..s.rows * s.cols {
            if from.read_exact(&mut one).is_err() {
                break;
            }
            let (x, y) = (i % s.cols * tw, i / s.cols * th);
            let n = tw.min(w.saturating_sub(x));
            for row in 0..th.min(h.saturating_sub(y)) {
                let to = ((y + row) * w + x) * 3;
                px[to..to + n * 3].copy_from_slice(&one[row * tw * 3..][..n * 3]);
            }
            got += 1;
        }
        drop(from);
        let _ = done.send(());
        drop(done);
        let _ = guard.join();
        let said = said.join().unwrap_or_default();
        if got == s.rows * s.cols { Ok(px) } else { Err(format!("{got}/{} {}", s.rows * s.cols, said.lines().next().unwrap_or(""))) }
    })
}

/// La foto com'è in un HEIC, dritta e in sRGB: una JPEG di qualità alta.
pub fn to_jpeg(file: &[u8]) -> Result<Vec<u8>, String> {
    open(file, false)
}

/// La miniatura che il telefono ci ha messo dentro: si apre molto prima.
pub fn thumbnail(file: &[u8]) -> Option<Vec<u8>> {
    open(file, true).ok()
}

/// Il nome che prende la foto diventata JPEG.
pub fn renamed(name: &str) -> String {
    format!("{}.jpg", name.rsplit_once('.').map_or(name, |(n, _)| n))
}

fn open(file: &[u8], small: bool) -> Result<Vec<u8>, String> {
    let bad = || lanusb_core::tr!("foto HEIC non leggibile", "unreadable HEIC photo").to_string();
    let ffmpeg = crate::video::find_ffmpeg().ok_or_else(|| lanusb_core::tr!("per aprire le foto HEIC serve ffmpeg, che si installa con LanUSB", "opening HEIC photos needs ffmpeg, which is installed with LanUSB").to_string())?;
    let s = scene(file, small).ok_or_else(bad)?;
    let mut px = decode(&s, &ffmpeg).map_err(|e| { tracing::warn!("foto HEIC non aperta: {e}"); bad() })?;
    let (mut w, mut h) = s.size;
    for t in &s.steps {
        match t {
            Step::Cut(x, y, cw, ch) => {
                px = (*y..y + ch).flat_map(|r| px[(r * w + x) * 3..][..cw * 3].iter().copied()).collect();
                (w, h) = (*cw, *ch);
            }
            Step::Turn(o) => (px, w, h) = turn(&px, w, h, 3, *o),
        }
    }
    // Il profilo del file, o i primari detti a numeri (12 = Display P3).
    let color = matrix_profile(&s.icc).map(ToSrgb::new).or_else(|| (s.icc.is_empty() && s.nclx.is_some_and(|n| n.0 == 12)).then(ToSrgb::display_p3)).filter(|c| !c.same());
    if let Some(c) = color {
        px.as_chunks_mut::<3>().0.iter_mut().for_each(|p| *p = c.pixel(*p));
    }
    let (Ok(jw), Ok(jh)) = (u16::try_from(w), u16::try_from(h)) else { return Err(bad()) };
    let mut out = Vec::with_capacity(px.len() / 6);
    let mut e = jpeg_encoder::Encoder::new(&mut out, 96);
    e.set_sampling_factor(jpeg_encoder::SamplingFactor::F_1_1);
    e.encode(&px, jw, jh, jpeg_encoder::ColorType::Rgb).map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Quattro quadrati di 32 punti: rosso, verde, blu e bianco sporco.
    const FOUR: &[u8] = include_bytes!("../tests/quattro-colori.heic");

    fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [&(body.len() as u32 + 8).to_be_bytes()[..], kind, body].concat()
    }

    /// Una foto come quelle dei telefoni: due riquadri per due, tagliata a
    /// `w`×`h` e con le altre proprietà `more`. La voce 1 è la foto.
    fn phone(w: u16, h: u16, more: &[Vec<u8>]) -> Vec<u8> {
        let m = Meta::read(FOUR).unwrap();
        let (_, _, hvcc) = m.of(m.primary).find(|p| &p.1 == b"hvcC").unwrap();
        let tile = m.data(m.primary).unwrap();
        let grid = [&[0, 0, 1, 1][..], &w.to_be_bytes(), &h.to_be_bytes()].concat();
        let infe = |id: u8, k: &[u8; 4]| bx(b"infe", &[&[2, 0, 0, 0, 0, id, 0, 0][..], k, &[0]].concat());
        let iinf = bx(b"iinf", &[&[0, 0, 0, 0, 0, 5][..], &infe(1, b"grid"), &infe(2, b"hvc1"), &infe(3, b"hvc1"), &infe(4, b"hvc1"), &infe(5, b"hvc1")].concat());
        let iref = bx(b"iref", &[&[0, 0, 0, 0][..], &bx(b"dimg", &[0, 1, 0, 4, 0, 2, 0, 3, 0, 4, 0, 5])].concat());
        let ispe = bx(b"ispe", &[&[0u8; 4][..], &64u32.to_be_bytes(), &64u32.to_be_bytes()].concat());
        let ipco = bx(b"ipco", &[bx(b"hvcC", hvcc), ispe, more.concat()].concat());
        let n = more.len() as u8;
        let mut ipma = vec![0, 0, 0, 0, 0, 0, 0, 5, 0, 1, n];
        ipma.extend(3..3 + n);
        (2..=5).for_each(|i| ipma.extend([0, i, 2, 1, 2]));
        let iprp = bx(b"iprp", &[ipco, bx(b"ipma", &ipma)].concat());
        // Tutto in «idat»: prima la griglia, poi il riquadro, lo stesso per tutti.
        let mut iloc = vec![1, 0, 0, 0, 0x44, 0, 0, 5];
        for i in 1..=5u8 {
            let (at, len) = if i == 1 { (0, grid.len()) } else { (grid.len(), tile.len()) };
            iloc.extend([0, i, 0, 1, 0, 0, 0, 1]);
            iloc.extend((at as u32).to_be_bytes());
            iloc.extend((len as u32).to_be_bytes());
        }
        let meta = [vec![0; 4], bx(b"pitm", &[0, 0, 0, 0, 0, 1]), iinf, iref, iprp, bx(b"iloc", &iloc), bx(b"idat", &[grid, tile].concat())].concat();
        [bx(b"ftyp", b"heic\0\0\0\0mif1heic"), bx(b"meta", &meta)].concat()
    }

    fn read(j: &[u8]) -> (Vec<u8>, usize, usize) {
        let mut d = jpeg_decoder::Decoder::new(j);
        let px = d.decode().unwrap();
        let i = d.info().unwrap();
        (px, usize::from(i.width), usize::from(i.height))
    }

    /// Il colore del quadrato: r, v, b o bianco.
    fn at((px, w, _): &(Vec<u8>, usize, usize), x: usize, y: usize) -> char {
        let p = &px[(y * w + x) * 3..][..3];
        match p {
            [r, g, b] if *r > 200 && *g > 200 && *b > 200 => 'w',
            [r, g, b] if *r > 170 && *g < 70 && *b < 70 => 'r',
            [r, g, b] if *r < 70 && *g > 130 && *b < 80 => 'g',
            [r, g, b] if *r < 70 && *g < 80 && *b > 160 => 'b',
            _ => '?',
        }
    }

    #[test]
    fn a_heic_is_told_from_the_rest() {
        assert!(is_heic(FOUR) && is_heic(&phone(100, 90, &[])));
        assert!(!is_heic(b"\xFF\xD8\xFF\xE0 una JPEG qualsiasi") && !is_heic(b"") && !is_heic(b"\0\0\0\x18ftypmp42\0\0\0\0isommp42"));
        assert_eq!((renamed("IMG_1.HEIC"), renamed("foto")), ("IMG_1.jpg".into(), "foto.jpg".into()));
    }

    #[test]
    fn tiles_cut_and_turns_end_up_in_the_right_place() {
        let s = scene(&phone(100, 90, &[bx(b"irot", &[1]), bx(b"imir", &[1])]), false).unwrap();
        assert_eq!((s.size, s.cols, s.rows, s.tile), ((100, 90), 2, 2, (64, 64)));
        assert_eq!(s.steps, [Step::Turn(8), Step::Turn(2)]);
        // Ritaglio al centro: 20 × 10 con il centro spostato di 5 a destra.
        let c: Vec<u8> = [20u32, 1, 10, 1, 5, 1, 0, 1].iter().flat_map(|v| v.to_be_bytes()).collect();
        assert_eq!(cut(&c, (100, 90)), Some(Step::Cut(45, 40, 20, 10)));
        if crate::video::find_ffmpeg().is_none() {
            return;
        }
        let one = read(&to_jpeg(FOUR).unwrap());
        assert_eq!((one.1, one.2, at(&one, 16, 16), at(&one, 48, 16), at(&one, 16, 48), at(&one, 48, 48)), (64, 64, 'r', 'g', 'b', 'w'));
        let whole = read(&to_jpeg(&phone(100, 90, &[])).unwrap());
        assert_eq!((whole.1, whole.2, at(&whole, 48, 16), at(&whole, 80, 16), at(&whole, 48, 80), at(&whole, 80, 80)), (100, 90, 'g', 'r', 'g', 'r'));
        // Un quarto di giro in senso antiorario: l'angolo in alto a destra va in alto a sinistra.
        let t = read(&to_jpeg(&phone(128, 64, &[bx(b"irot", &[1])])).unwrap());
        assert_eq!((t.1, t.2, at(&t, 16, 16), at(&t, 48, 16), at(&t, 16, 48), at(&t, 48, 48)), (64, 128, 'g', 'w', 'r', 'b'));
    }

    /// File rovinati o fatti apposta: si rifiutano, senza cadere.
    #[test]
    fn broken_files_are_refused() {
        let good = phone(100, 90, &[bx(b"irot", &[3])]);
        for n in 0..good.len() {
            let _ = scene(&good[..n], false);
        }
        let mut seed = 7u32;
        let mut dice = || { seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (seed >> 8) as usize };
        for src in [&good[..], FOUR] {
            for _ in 0..4000 {
                let mut b = src.to_vec();
                for _ in 0..1 + dice() % 4 {
                    let i = dice() % b.len().min(1400);
                    b[i] = [0, 255, 1, 127, dice() as u8][dice() % 5];
                }
                let _ = (scene(&b, false), scene(&b, true));
            }
        }
        assert!(scene(&phone(0, 90, &[]), false).is_none() && scene(&phone(200, 90, &[]), false).is_none());
    }
}
