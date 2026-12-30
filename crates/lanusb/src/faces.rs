//! Dove sono i volti in una foto, per non tagliarli quando la si adatta alla
//! carta. È la rete YuNet (`faces.bin`, `docs/LICENZE.md`): 53 mila numeri. Il
//! conto è scritto qui, così non serve portarsi dietro un motore per le reti
//! neurali che da solo pesa cento volte tanto. La foto non esce dal computer.

/// Un volto, in frazioni della foto.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Face {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub score: f32,
}

/// Il lato lungo più grande che si guarda: oltre si perde solo tempo.
pub const SIDE: usize = 640;

/// Un'immagine a più canali, con i canali di ogni punto uno accanto all'altro.
struct Map {
    w: usize,
    h: usize,
    c: usize,
    v: Vec<f32>,
}

/// I pesi, letti in fila nell'ordine del conto.
struct Weights<'a>(&'a [u8]);

impl Weights<'_> {
    fn take(&mut self, n: usize) -> Vec<f32> {
        let (a, b) = self.0.split_at(n * 2);
        self.0 = b;
        a.as_chunks::<2>().0.iter().map(|x| half(u16::from_le_bytes(*x))).collect()
    }
}

/// Da 16 a 32 bit.
fn half(b: u16) -> f32 {
    let (s, e, m) = (if b >> 15 == 1 { -1.0 } else { 1.0 }, i32::from(b >> 10 & 31), f32::from(b & 1023));
    s * if e == 0 { m * 2f32.powi(-24) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) }
}

fn relu(mut m: Map) -> Map {
    m.v.iter_mut().for_each(|x| *x = x.max(0.0));
    m
}

/// La prima convoluzione: 3 × 3, un punto sì e uno no.
fn first(m: &Map, w: &mut Weights, c: usize) -> Map {
    let (k, b) = (w.take(9 * m.c * c), w.take(c));
    let mut o = Map { w: m.w.div_ceil(2), h: m.h.div_ceil(2), c, v: Vec::new() };
    o.v = b.repeat(o.w * o.h);
    for y in 0..o.h {
        for x in 0..o.w {
            let out = &mut o.v[(y * o.w + x) * c..][..c];
            for j in 0..3 {
                for i in 0..3 {
                    let (sx, sy) = (2 * x + i, 2 * y + j);
                    if sx == 0 || sy == 0 || sx > m.w || sy > m.h {
                        continue;
                    }
                    for (n, &p) in m.v[((sy - 1) * m.w + sx - 1) * m.c..][..m.c].iter().enumerate() {
                        add(out, &k[((j * 3 + i) * m.c + n) * c..][..c], p);
                    }
                }
            }
        }
    }
    relu(o)
}

#[inline]
fn add(out: &mut [f32], k: &[f32], p: f32) {
    out.iter_mut().zip(k).for_each(|(o, k)| *o += k * p);
}

/// Mescola i canali di ogni punto, poi 3 × 3 canale per canale.
fn unit(m: &Map, w: &mut Weights, c: usize) -> Map {
    let (k, b) = (w.take(m.c * c), w.take(c));
    let mut a = Map { w: m.w, h: m.h, c, v: b.repeat(m.w * m.h) };
    for (out, src) in a.v.chunks_exact_mut(c).zip(m.v.chunks_exact(m.c)) {
        for (n, &p) in src.iter().enumerate() {
            if p != 0.0 {
                add(out, &k[n * c..][..c], p);
            }
        }
    }
    let (k, b) = (w.take(9 * c), w.take(c));
    let mut o = Map { w: a.w, h: a.h, c, v: b.repeat(a.w * a.h) };
    for y in 0..a.h {
        for j in 0..3 {
            if y + j == 0 || y + j > a.h {
                continue;
            }
            let line = &a.v[(y + j - 1) * a.w * c..][..a.w * c];
            for i in 0..3 {
                let k = &k[(j * 3 + i) * c..][..c];
                // Il punto `x + i - 1` della riga va nel punto `x`.
                let (to, from, n) = (usize::from(i == 0), usize::from(i == 2), a.w - usize::from(i != 1));
                let out = &mut o.v[(y * a.w + to) * c..][..n * c];
                for (out, src) in out.chunks_exact_mut(c).zip(line[from * c..][..n * c].chunks_exact(c)) {
                    out.iter_mut().zip(src).zip(k).for_each(|((o, s), k)| *o += s * k);
                }
            }
        }
    }
    o
}

fn block(m: &Map, w: &mut Weights, c: usize) -> Map {
    relu(unit(m, w, c))
}

/// Metà misura: di ogni quattro punti il più forte.
fn pool(m: &Map) -> Map {
    let (w, h, c) = (m.w / 2, m.h / 2, m.c);
    let mut v = Vec::with_capacity(w * h * c);
    for y in 0..h {
        for x in 0..w {
            let at = |i: usize, j: usize| &m.v[((2 * y + j) * m.w + 2 * x + i) * c..][..c];
            let (a, b, d, e) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
            v.extend((0..c).map(|n| a[n].max(b[n]).max(d[n]).max(e[n])));
        }
    }
    Map { w, h, c, v }
}

/// `big` più `small` al doppio della misura.
fn join(mut big: Map, small: &Map) -> Map {
    for y in 0..big.h {
        for x in 0..big.w {
            let s = &small.v[(y / 2 * small.w + x / 2) * big.c..][..big.c];
            big.v[(y * big.w + x) * big.c..][..big.c].iter_mut().zip(s).for_each(|(b, s)| *b += s);
        }
    }
    big
}

/// Per ogni passo della griglia (8, 16, 32): quanto è un volto, il riquadro,
/// quanto è un oggetto.
fn net(m: &Map) -> [[Map; 3]; 3] {
    let mut all = Weights(include_bytes!("faces.bin"));
    let w = &mut all;
    let m = pool(&block(&first(m, w, 16), w, 16));
    let m = block(&block(&m, w, 16), w, 32);
    let m = pool(&block(&block(&m, w, 32), w, 64));
    let a = block(&block(&m, w, 64), w, 64);
    let b = block(&block(&pool(&a), w, 64), w, 64);
    let c = block(&block(&block(&pool(&b), w, 64), w, 64), w, 64);
    let b = block(&join(b, &c), w, 64);
    let a = block(&join(a, &b), w, 64);
    let l = [a, b, c];
    let mut head = |n: usize| l.each_ref().map(|m| unit(m, w, n));
    // Nel file stanno in quest'ordine: volto, riquadro, oggetto.
    let (cls, boxes, obj) = (head(1), head(4), head(1));
    let mut it = cls.into_iter().zip(boxes).zip(obj).map(|((a, b), c)| [a, b, c]);
    std::array::from_fn(|_| it.next().expect("tre passi"))
}

/// I volti in un'immagine RGBA larga `w` e alta `h`, dal più sicuro.
pub fn find(rgba: &[u8], w: usize, h: usize) -> Vec<Face> {
    if w < 16 || h < 16 || w > SIDE || h > SIDE || rgba.len() != w * h * 4 {
        return Vec::new();
    }
    // La rete dimezza cinque volte: i lati vanno a multipli di 32, col nero.
    let mut m = Map { w: w.next_multiple_of(32), h: h.next_multiple_of(32), c: 3, v: Vec::new() };
    m.v = vec![0.0; m.w * m.h * 3];
    for (y, row) in rgba.chunks_exact(w * 4).enumerate() {
        for (out, p) in m.v[y * m.w * 3..].as_chunks_mut::<3>().0.iter_mut().zip(row.as_chunks::<4>().0) {
            *out = [p[2], p[1], p[0]].map(f32::from);
        }
    }
    let sure = |x: f32| 1.0 / (1.0 + (-x).exp());
    let mut all = Vec::new();
    for ([cls, boxes, obj], step) in net(&m).iter().zip([8.0f32, 16.0, 32.0]) {
        for (i, b) in boxes.v.as_chunks::<4>().0.iter().enumerate() {
            let score = (sure(cls.v[i]) * sure(obj.v[i])).sqrt();
            if score < 0.6 {
                continue;
            }
            let (bw, bh) = (b[2].exp() * step, b[3].exp() * step);
            let (cx, cy) = (((i % cls.w) as f32 + b[0]) * step, ((i / cls.w) as f32 + b[1]) * step);
            let cut = |v: f32, side: usize| (v / side as f32).clamp(0.0, 1.0);
            let (x0, y0, x1, y1) = (cut(cx - bw / 2.0, w), cut(cy - bh / 2.0, h), cut(cx + bw / 2.0, w), cut(cy + bh / 2.0, h));
            if x1 > x0 && y1 > y0 {
                all.push(Face { x: x0, y: y0, w: x1 - x0, h: y1 - y0, score });
            }
        }
    }
    all.sort_by(|a, b| b.score.total_cmp(&a.score));
    // Lo stesso volto si trova più volte: resta il più sicuro.
    let mut out: Vec<Face> = Vec::new();
    for f in all {
        if out.len() < 200 && out.iter().all(|o| same(o, &f) < 0.3) {
            out.push(f);
        }
    }
    out
}

/// Quanto si sovrappongono due riquadri, da 0 a 1.
fn same(a: &Face, b: &Face) -> f32 {
    let i = ((a.x + a.w).min(b.x + b.w) - a.x.max(b.x)).max(0.0) * ((a.y + a.h).min(b.y + b.h) - a.y.max(b.y)).max(0.0);
    i / (a.w * a.h + b.w * b.h - i).max(f32::EPSILON)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gli stessi numeri del calcolo di riferimento (ONNX Runtime con gli
    /// stessi pesi) su un'immagine inventata, un'uscita per passo.
    #[test]
    fn the_sums_match_the_reference() {
        let (w, h) = (96, 64);
        let v = (0..h).flat_map(|y| (0..w).flat_map(move |x| [(x * 2 + y * 11) % 256, (x * y) % 256, (x * 7 + y * 3) % 256])).map(|p| p as f32).collect();
        let out = net(&Map { w, h, c: 3, v });
        let sure = |x: f32| 1.0 / (1.0 + (-x).exp());
        let sums = out.map(|[cls, boxes, _]| (cls.v.iter().map(|x| sure(*x)).sum::<f32>(), boxes.v.iter().sum::<f32>()));
        for ((a, b), (ra, rb)) in sums.into_iter().zip([(50.2338, 284.4802), (11.5233, 21.0092), (2.8238, 15.8392)]) {
            assert!((a - ra).abs() < 0.01 && (b - rb).abs() < 0.05, "{sums:?}");
        }
    }

    #[test]
    fn no_faces_where_there_are_none() {
        assert!(find(&[90; 64 * 48 * 4], 64, 48).is_empty());
        assert!(find(&[0; 10], 64, 48).is_empty(), "misure sbagliate");
        assert!(find(&[], 0, 0).is_empty());
        assert_eq!((half(0x3c00), half(0xc000), half(0), half(0x0400)), (1.0, -2.0, 0.0, 2f32.powi(-14)));
    }

    #[test]
    fn overlaps() {
        let f = |x, w| Face { x, y: 0.0, w, h: 1.0, score: 1.0 };
        assert!((same(&f(0.0, 0.5), &f(0.25, 0.5)) - 1.0 / 3.0).abs() < 1e-5);
        assert_eq!(same(&f(0.0, 0.2), &f(0.5, 0.2)), 0.0);
    }
}
