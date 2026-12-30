//! **«Migliora»** (dalla 0.4.18): luce, colori e nitidezza di una foto da
//! stampare, corretti da soli. Scritto da zero per LanUSB.
//!
//! Prima si guarda la foto in piccolo ([`Plan::of`]): che luce c'era, se è
//! buia, velata, in controluce o già a posto. Poi la correzione si applica a
//! tutti i punti ([`Plan::apply`]), sempre la stessa per l'anteprima e per la
//! stampa. Due regole: una foto già buona deve cambiare poco, e un colore che è
//! della scena (un tramonto, una parete rossa) non è un difetto.

use serde::{Deserialize, Serialize};

type V3 = [f32; 3];

/// Lato lungo della copia piccola su cui si decide.
const SMALL: usize = 256;
const LUMA: V3 = [0.2126, 0.7152, 0.0722];

/// La correzione decisa per una foto (senza la dose).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// Luce della scena: guadagni di rosso, verde e blu.
    pub gain: V3,
    /// Velo chiaro da togliere (luce lineare).
    pub haze: f32,
    /// Esposizione, in diaframmi.
    pub ev: f32,
    /// Quanto si aprono le ombre e si aggiunge contrasto.
    pub lift: f32,
    pub contrast: f32,
    /// Bianco e nero: i colori non si toccano.
    pub bw: bool,
    /// Grana della foto (deviazione sulla luminosità).
    pub noise: f32,
}

// ------------------------------------------------------------ colori

fn lin(x: f32) -> f32 {
    if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
}

fn enc(x: f32) -> f32 {
    if x <= 0.0031308 { x.max(0.0) * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// OKLab (Björn Ottosson, di pubblico dominio): luminosità e due assi di
/// colore vicini a come vede l'occhio.
fn lab(c: V3) -> V3 {
    let m = [dot(c, [0.412_221_46, 0.536_332_55, 0.051_445_995]), dot(c, [0.211_903_5, 0.680_699_5, 0.107_396_96]), dot(c, [0.088_302_46, 0.281_718_85, 0.629_978_7])].map(|v| v.max(0.0).cbrt());
    [dot(m, [0.210_454_26, 0.793_617_8, -0.004_072_047]), dot(m, [1.977_998_5, -2.428_592_2, 0.450_593_7]), dot(m, [0.025_904_037, 0.782_771_77, -0.808_675_77])]
}

fn unlab(o: V3) -> V3 {
    let m = [dot(o, [1.0, 0.396_337_78, 0.215_803_76]), dot(o, [1.0, -0.105_561_346, -0.063_854_17]), dot(o, [1.0, -0.089_484_18, -1.291_485_5])].map(|v| v * v * v);
    [dot(m, [4.076_741_7, -3.307_711_6, 0.230_969_94]), dot(m, [-1.268_438, 2.609_757_4, -0.341_319_4]), dot(m, [-0.004_196_086, -0.703_418_6, 1.707_614_7])]
}

/// Da 0 a 1, morbido, tra `a` e `b`.
fn ramp(x: f32, a: f32, b: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Tinta in gradi (0-360) e quantità di colore.
fn hue(o: V3) -> (f32, f32) {
    let h = o[2].atan2(o[1]).to_degrees();
    (if h < 0.0 { h + 360.0 } else { h }, o[1].hypot(o[2]))
}

/// Quanto un punto ha il colore della pelle.
fn skin(o: V3) -> f32 {
    let (h, c) = hue(o);
    ramp(h, 15.0, 32.0) * (1.0 - ramp(h, 72.0, 90.0)) * ramp(c, 0.025, 0.05) * (1.0 - ramp(c, 0.13, 0.18)) * ramp(o[0], 0.3, 0.42)
}

// ------------------------------------------------------------ foto in piccolo

/// Foto in luce lineare, rimpicciolita facendo la media.
struct Small {
    w: usize,
    h: usize,
    px: Vec<V3>,
}

fn table() -> [f32; 256] {
    std::array::from_fn(|i| lin(i as f32 / 255.0))
}

impl Small {
    fn new(px: &[u8], w: usize, h: usize, ch: usize) -> Self {
        let t = table();
        let k = (w.max(h) as f32 / SMALL as f32).max(1.0);
        let (sw, sh) = (((w as f32 / k) as usize).max(1), ((h as f32 / k) as usize).max(1));
        let mut out = Vec::with_capacity(sw * sh);
        for y in 0..sh {
            let (y0, y1) = (y * h / sh, ((y + 1) * h / sh).max(y * h / sh + 1));
            for x in 0..sw {
                let (x0, x1) = (x * w / sw, ((x + 1) * w / sw).max(x * w / sw + 1));
                let (mut s, mut n) = ([0f32; 3], 0f32);
                for yy in y0..y1 {
                    for p in px[(yy * w + x0) * ch..(yy * w + x1) * ch].chunks_exact(ch) {
                        for i in 0..3 {
                            s[i] += t[p[i] as usize];
                        }
                        n += 1.0;
                    }
                }
                out.push(s.map(|v| v / n));
            }
        }
        Self { w: sw, h: sh, px: out }
    }
}

/// Il valore sotto cui sta la parte `f` dei punti.
fn quantile(v: &mut [f32], f: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let i = ((v.len() - 1) as f32 * f).round() as usize;
    *v.select_nth_unstable_by(i, f32::total_cmp).1
}

// ------------------------------------------------------------ luce della scena

/// Guadagni di una luce più calda o fredda (`t`) e più verde o magenta (`m`),
/// in diaframmi, senza cambiare la luminosità.
fn light(t: f32, m: f32) -> V3 {
    let g = [(m - t) / 2.0, -m / 2.0, (m + t) / 2.0].map(f32::exp2);
    let y = dot(g, LUMA);
    g.map(|v| v / y)
}

/// Si provano tante luci possibili: vince quella che fa tornare grigi più toni
/// di luminosità diversa. Se nessuna lo fa molto meglio della foto com'è, il
/// colore è della scena e non si tocca.
fn cast(s: &Small) -> V3 {
    let mut ys: Vec<f32> = s.px.iter().map(|p| dot(*p, LUMA)).collect();
    let floor = quantile(&mut ys, 0.05);
    let use_: Vec<V3> = s.px.iter().copied().filter(|p| dot(*p, LUMA) > floor && p.iter().all(|v| *v < 0.96)).collect();
    if use_.len() < 200 {
        return [1.0; 3];
    }
    let step = (use_.len() / 2500).max(1);
    let px: Vec<(V3, f32)> = use_.iter().step_by(step).map(|p| (*p, enc(dot(*p, LUMA)))).collect();
    let (lo, hi) = px.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
    let band: Vec<usize> = px.iter().map(|p| (((p.1 - lo) / (hi - lo + 1e-6) * 6.0) as usize).min(5)).collect();
    let mut count = [0f32; 6];
    for b in &band {
        count[*b] += 1.0;
    }
    // `every`: nel primo giro, largo, basta un punto ogni tanto.
    let vote = |g: V3, every: usize| -> f32 {
        let mut z = [0f32; 6];
        for ((p, _), b) in px.iter().zip(&band).step_by(every) {
            let q = [p[0] * g[0], p[1] * g[1], p[2] * g[2]];
            let y = dot(q, LUMA).max(1e-6);
            let o = lab(q.map(|v| v / y * 0.18));
            let c2 = (o[1] * o[1] + o[2] * o[2]) / (0.022 * 0.022);
            if c2 < 9.0 {
                z[*b] += (-c2).exp();
            }
        }
        let n = px.len().div_ceil(every) as f32;
        let used = z.iter().zip(count).filter(|(z, c)| **z > 0.02 * (c / every as f32).max(1.0)).count() as f32 / 6.0;
        z.iter().map(|v| (v / n).sqrt()).sum::<f32>() * used.sqrt()
    };
    let zero = vote([1.0; 3], 1);
    // Le luci lontane da quella giusta sono rare.
    let rare = |t: f32, m: f32| (-(t / 1.1).powi(2) * 0.35 - (m / 0.5).powi(2) * 0.5).exp();
    let mut best = (zero, 0f32, 0f32);
    for (step, reach, every) in [(0.1f32, 9i32, 5), (0.05, 2, 1), (0.025, 2, 1)] {
        let from = (vote(light(best.1, best.2), every) * rare(best.1, best.2), best.1, best.2);
        best = from;
        for a in -reach..=reach {
            for b in -reach..=reach {
                let (t, m) = (from.1 + a as f32 * step, from.2 + b as f32 * step * 0.5);
                if t.abs() > 0.95 || m.abs() > 0.4 {
                    continue;
                }
                let v = vote(light(t, m), every) * rare(t, m);
                if v > best.0 {
                    best = (v, t, m);
                }
            }
        }
    }
    let (v, t, m) = best;
    let mut trust = ramp(v / zero.max(1e-6), 1.05, 1.4) * ramp(v, 0.35, 0.9);
    // Tramonto o candele: la parte più chiara è calda e il resto no. Il caldo
    // è della scena.
    let scene = {
        let mut c: Vec<(f32, V3)> = px.iter().map(|(p, y)| (*y, lab(*p))).collect();
        c.sort_by(|a, b| a.0.total_cmp(&b.0));
        let n = c.len() / 5;
        let warm = |v: &[(f32, V3)]| v.iter().map(|x| x.1[2] / x.1[0].max(0.05)).sum::<f32>() / v.len().max(1) as f32;
        let (dark, bright) = (warm(&c[..n]), warm(&c[c.len() - n..]));
        1.0 - 0.85 * ramp(bright - dark, 0.03, 0.10)
    };
    if t > 0.0 {
        trust *= scene;
    }
    let sure = light(t, m).map(|g| g.powf(trust * 0.88));
    // Con una dominante forte i grigi non si riconoscono più come tali: lì è
    // più affidabile la media dei mezzi toni con poco colore. Le due stime si
    // uniscono in base a quanto la dominante è forte.
    let mean = middle(&s.px);
    let force = mean.iter().map(|g| g.log2().powi(2)).sum::<f32>().sqrt();
    let k = 0.7 * ramp(force, 0.2, 0.8) * scene;
    let g: V3 = std::array::from_fn(|i| sure[i].powf(1.0 - k) * mean[i].powf(k));
    let y = dot(g, LUMA);
    g.map(|v| v / y)
}

/// Guadagni che rendono grigia la media dei mezzi toni poco colorati (i pesi
/// vengono da craft-libs di ArtCraft, licenza MIT: vedi `third-party.txt`).
fn middle(px: &[V3]) -> V3 {
    let (mut sum, mut all) = ([0f32; 3], 0f32);
    for p in px {
        let y = dot(*p, LUMA);
        if y < 0.01 {
            continue;
        }
        let (hi, lo) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
        let w = (1.0 - (hi - lo) / hi).powi(2) * (1.0 - ((y.log2() + 2.5) / 4.0).abs().min(1.0));
        for i in 0..3 {
            sum[i] += p[i] * w;
        }
        all += w;
    }
    if all < 1.0 || sum.iter().any(|v| *v <= 0.0) {
        return [1.0; 3];
    }
    let g = sum.map(|v| (all / v).clamp(0.1, 10.0));
    let y = dot(g, LUMA);
    g.map(|v| (v / y).clamp(0.4, 2.5))
}

// ------------------------------------------------------------ analisi

impl Plan {
    /// Guarda una foto (`ch` byte per punto, i primi tre rosso, verde e blu).
    pub fn of(px: &[u8], w: usize, h: usize, ch: usize) -> Self {
        if w == 0 || h == 0 || px.len() < w * h * ch {
            return Self { gain: [1.0; 3], haze: 0.0, ev: 0.0, lift: 0.0, contrast: 0.0, bw: false, noise: 0.0 };
        }
        let mut s = Small::new(px, w, h, ch);
        let n = s.px.len() as f32;
        let bw = s.px.iter().map(|p| hue(lab(*p)).1).sum::<f32>() / n < 0.006;
        let gain = if bw { [1.0; 3] } else { cast(&s) };
        for p in &mut s.px {
            *p = [p[0] * gain[0], p[1] * gain[1], p[2] * gain[2]];
        }
        // Velo: il nero più scuro è già chiaro, e tra scuri e chiari c'è poco.
        let mut y: Vec<f32> = s.px.iter().map(|p| enc(dot(*p, LUMA))).collect();
        let (lo, hi) = (quantile(&mut y, 0.005), quantile(&mut y, 0.995));
        let haze = (lin((lo - 0.05).max(0.0)) * (0.35 + 0.55 * (1.0 - ramp(hi - lo, 0.5, 0.85)))).min(0.12);
        for p in &mut s.px {
            *p = p.map(|v| (v - haze).max(0.0) / (1.0 - haze));
        }
        // Luce: conta di più il centro, e ancora di più la pelle.
        let (mut sum, mut all) = (0f32, 0f32);
        let mut skins = 0f32;
        for (i, p) in s.px.iter().enumerate() {
            let (gx, gy) = ((i % s.w) as f32 / s.w as f32 * 2.0 - 1.0, (i / s.w) as f32 / s.h as f32 * 2.0 - 1.0);
            let o = lab(*p);
            let k = skin(o);
            skins += k;
            let e = (0.6 + 0.4 * (-(gx * gx + gy * gy)).exp()) * (1.0 + 2.0 * k);
            sum += o[0].clamp(0.0, 1.0) * e;
            all += e;
        }
        let mid = sum / all;
        let mut top: Vec<f32> = s.px.iter().map(|p| p[0].max(p[1]).max(p[2])).collect();
        let room = -quantile(&mut top, 0.99).max(1e-3).log2();
        // Notturna: quasi tutto scuro, e qualche luce piccola già piena.
        let night = ramp(quantile(&mut top, 0.997), 0.55, 0.95) * (1.0 - ramp(quantile(&mut top, 0.90), 0.08, 0.30));
        let need = 3.0 * (0.60 / mid.max(0.05)).log2();
        // Una foto scura che ha già i suoi bianchi è scura apposta, o in
        // controluce: lì lavorano le ombre, non l'esposizione.
        let ev = (need.clamp(0.0, 2.2) * 0.85).min(room.max(0.0) * 0.95 + 0.12) * ramp(need, 0.25, 0.9) * (1.0 - 0.6 * night);
        // Foto piatta (velata, o fatta attraverso un vetro): tra scuri e chiari
        // c'è poco, e i chiari tornano verso il bianco.
        let flat = 1.0 - ramp(hi - lo, 0.40, 0.80);
        let ev = ev.max(room.clamp(0.0, 1.2) * 0.7 * flat);
        let up = ev.exp2();
        let mut y: Vec<f32> = s.px.iter().map(|p| enc((dot(*p, LUMA) * up).min(1.0))).collect();
        let dark = y.iter().filter(|v| **v < 0.22).count() as f32 / n;
        let spread = quantile(&mut y, 0.95) - quantile(&mut y, 0.05);
        // Con delle persone al buio si aprono un po' di più.
        let people = ramp(skins / n, 0.02, 0.10);
        let lift = 0.26 * ramp(dark, 0.2, 0.6) * (1.0 + 0.25 * people);
        let contrast = 0.25 * (1.0 - ramp(spread, 0.3, 0.6));
        Self { gain, haze, ev, lift, contrast, bw, noise: noise(px, w, h, ch) }
    }

    /// La stessa correzione su un'altra misura della stessa foto: cambia solo la
    /// grana, che rimpicciolendo sparisce.
    pub fn on(mut self, px: &[u8], w: usize, h: usize, ch: usize) -> Self {
        self.noise = noise(px, w, h, ch);
        self
    }

    /// Tutti i numeri sono possibili? (Arriva dalla finestra.)
    pub fn sane(&self) -> bool {
        self.gain.iter().all(|g| (0.3..=3.0).contains(g)) && (0.0..=0.2).contains(&self.haze) && (0.0..=3.0).contains(&self.ev) && (0.0..=0.6).contains(&self.lift) && (0.0..=0.5).contains(&self.contrast) && (0.0..=1.0).contains(&self.noise)
    }

    /// Applica la correzione. `dose`: 0,6 leggera, 1 normale, 1,35 forte.
    pub fn apply(&self, px: &mut [u8], w: usize, h: usize, ch: usize, dose: f32) {
        self.apply_on(px, w, h, ch, dose, &Sheet::default());
    }

    /// Come [`Plan::apply`], adattata alla carta su cui si stampa.
    pub fn apply_on(&self, px: &mut [u8], w: usize, h: usize, ch: usize, dose: f32, sheet: &Sheet) {
        if w == 0 || h == 0 || px.len() < w * h * ch {
            return;
        }
        let t = table();
        let gain = self.gain.map(|g| g.powf(dose.min(1.12)));
        let haze = self.haze * dose.min(1.1);
        let up = (self.ev * dose.min(1.2)).exp2();
        let k = gain.map(|g| g * up / (1.0 - haze));
        let light = Local::new(px, w, h, ch, &t, k, haze, gain, self, dose);
        // Dettaglio: raggio in proporzione alla foto, come si vede stampata.
        let r = (w.max(h) as f32 / 2400.0).round().max(1.0) as usize;
        let src = px.to_vec();
        let threads = std::thread::available_parallelism().map_or(2, usize::from).min(8);
        let rows = h.div_ceil(threads);
        let (src, light, t, me) = (&src[..], &light, &t, self);
        std::thread::scope(|s| {
            for (part, out) in px[..w * h * ch].chunks_mut(rows * w * ch).enumerate() {
                s.spawn(move || me.rows(src, out, part * rows, (w, h, ch), light, t, k, haze, gain, dose, r, sheet.sharp));
            }
        });
        sheet.fit(px, w, h, ch);
    }

    #[allow(clippy::too_many_arguments)]
    fn rows(&self, src: &[u8], out: &mut [u8], y0: usize, (w, h, ch): (usize, usize, usize), light: &Local, t: &[f32; 256], k: V3, haze: f32, gain: V3, dose: f32, r: usize, crisp: f32) {
        let gray = |x: usize, y: usize| {
            let p = &src[(y * w + x) * ch..];
            0.3 * f32::from(p[0]) + 0.59 * f32::from(p[1]) + 0.11 * f32::from(p[2])
        };
        let coring = (self.noise * 2.2).clamp(0.004, 0.05);
        // Grana: con quella forte ogni punto prende il colore dei vicini che gli
        // somigliano, e metà della loro luminosità.
        let grain = ramp(self.noise, 0.010, 0.022) * dose.min(1.0);
        let near = self.noise * 255.0 * 3.0;
        let sharp = 0.55 * dose * crisp;
        let to8 = to8();
        for (row, line) in out.chunks_mut(w * ch).enumerate() {
            let y = y0 + row;
            let (ya, yb) = (y.saturating_sub(r), (y + r).min(h - 1));
            let gains = light.row(y, h, w);
            for x in 0..w {
                let p = &mut line[x * ch..x * ch + 3];
                let me = gray(x, y);
                let c: V3 = if grain > 0.02 {
                    let (mut sum, mut n) = ([0f32; 3], 0f32);
                    for yy in y.saturating_sub(2 * r)..=(y + 2 * r).min(h - 1) {
                        for xx in x.saturating_sub(2 * r)..=(x + 2 * r).min(w - 1) {
                            let q = &src[(yy * w + xx) * ch..];
                            let e = 1.0 - ((gray(xx, yy) - me) / near).powi(2);
                            if e > 0.0 {
                                for i in 0..3 {
                                    sum[i] += f32::from(q[i]) * e;
                                }
                                n += e;
                            }
                        }
                    }
                    let mean = sum.map(|v| v / n.max(1e-3));
                    let up = (me - (0.3 * mean[0] + 0.59 * mean[1] + 0.11 * mean[2])) * 0.5;
                    std::array::from_fn(|i| t[(f32::from(p[i]) * (1.0 - grain) + (mean[i] + up) * grain + 0.5).clamp(0.0, 255.0) as usize])
                } else {
                    [t[p[0] as usize], t[p[1] as usize], t[p[2] as usize]]
                };
                let mut c: V3 = std::array::from_fn(|i| ((c[i] - haze / gain[i].max(0.1)).max(0.0)) * k[i]);
                let g = gains[x];
                c = c.map(|v| v * g);
                let mut o = lab(c);
                let s = if self.bw { 0.0 } else { skin(o) };
                if !self.bw {
                    memory(&mut o, s, dose);
                }
                // Dettaglio dalla foto di partenza: la grana si smorza, i bordi
                // si rinforzano; sulla pelle la metà.
                let (xa, xb) = (x.saturating_sub(r), (x + r).min(w - 1));
                let around = (gray(xa, y) + gray(xb, y) + gray(x, ya) + gray(x, yb)) * 0.166_67 + (gray(xa, ya) + gray(xb, ya) + gray(xa, yb) + gray(xb, yb)) * 0.083_33;
                let d = (me - around) / 255.0;
                let a = d.abs();
                let edge = ramp(a, coring, coring * 2.5);
                let push = d * (sharp * edge * (1.0 - 0.5 * s) - 0.45 * (1.0 - ramp(a, coring * 0.5, coring * 1.2)) * dose.min(1.0) * ramp(self.noise, 0.004, 0.012) * (1.0 - grain));
                o[0] += push.clamp(-0.05, 0.05) * ramp(o[0], 0.1, 0.3);
                let mut q = unlab(o);
                // Fuori scala: un po' meno luce e il resto in meno colore, così un
                // arancione forte non diventa rosa.
                let m = q[0].max(q[1]).max(q[2]);
                if m > 1.0 {
                    let down = m.powf(-0.75);
                    q = q.map(|v| v * down);
                    let m = m * down;
                    let l = dot(q, LUMA).clamp(0.0, 1.0);
                    let f = ((1.0 - l) / (m - l).max(1e-6)).clamp(0.0, 1.0);
                    q = q.map(|v| l + (v - l) * f);
                }
                for i in 0..3 {
                    p[i] = to8[(q[i].clamp(0.0, 1.0).sqrt() * 4095.0 + 0.5) as usize];
                }
            }
        }
    }
}

/// La carta su cui si stampa, per «Migliora». Il driver converte già i colori
/// con il profilo: qui si fa solo quello che un profilo non può sapere della
/// foto, cioè tenere leggibili le ombre su un nero meno scuro, non appiattire
/// i colori che la carta non raggiunge e dare più nitidezza a quelle opache.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    sharp: f32,
    /// Quanto si aprono le ombre.
    lift: f32,
    /// Quanto colore tenere, su una griglia 17×17×17 (rosso per primo).
    keep: Option<Vec<f32>>,
}

impl Default for Sheet {
    fn default() -> Self {
        Self { sharp: 1.0, lift: 0.0, keep: None }
    }
}

const SIDE: usize = crate::icc::SIDE;

impl Sheet {
    /// `finish`: gloss, satin o matte. `black`: L* del nero più scuro.
    /// `table`: [`crate::icc::Profile::table`].
    pub fn new(finish: &str, black: Option<f32>, table: Option<&[u8]>) -> Self {
        let (sharp, usual) = match finish {
            "gloss" => (1.0, 4.0),
            "satin" => (1.12, 8.0),
            "matte" => (1.3, 17.0),
            _ => (1.0, 0.0),
        };
        let keep = table.filter(|t| t.len() == SIDE.pow(3) * 3).map(|t| {
            t.as_chunks::<3>().0.iter()
                .enumerate()
                .map(|(i, p)| {
                    let was = lab([i / SIDE / SIDE, i / SIDE % SIDE, i % SIDE].map(|v| lin(v as f32 / (SIDE - 1) as f32)));
                    let is = lab([p[0], p[1], p[2]].map(|v| lin(f32::from(v) / 255.0)));
                    let (a, b) = (hue(was).1, hue(is).1);
                    // Fino al 15% di perdita non si vede; oltre se ne toglie metà prima.
                    1.0 - 0.5 * ((a - b) / a.max(0.04) - 0.15).clamp(0.0, 0.5)
                })
                .collect()
        });
        Self { sharp, lift: 0.05 * ramp(black.unwrap_or(usual), 4.0, 20.0), keep }
    }

    fn fit(&self, px: &mut [u8], w: usize, h: usize, ch: usize) {
        if self.lift < 1e-3 && self.keep.is_none() {
            return;
        }
        // Le ombre salgono, nero e bianco restano dove sono.
        let curve: [f32; 256] = std::array::from_fn(|i| {
            let v = i as f32 / 255.0;
            (v + self.lift * 12.2 * v * (1.0 - v).powi(4)) * 255.0
        });
        let threads = std::thread::available_parallelism().map_or(2, usize::from).min(8);
        std::thread::scope(|s| {
            for part in px[..w * h * ch].chunks_mut(h.div_ceil(threads) * w * ch) {
                let curve = &curve;
                s.spawn(move || {
                    for p in part.chunks_exact_mut(ch) {
                        let c = [p[0], p[1], p[2]].map(f32::from);
                        let y = 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
                        let up = if y < 1.0 { 1.0 } else { curve[y as usize] / y.floor() };
                        let f = self.keep.as_deref().map_or(1.0, |k| at(k, c));
                        for i in 0..3 {
                            p[i] = ((y + (c[i] - y) * f) * up + 0.5).clamp(0.0, 255.0) as u8;
                        }
                    }
                });
            }
        });
    }
}

/// Valore della griglia nel punto `c` (0–255), sfumato fra i vicini.
fn at(grid: &[f32], c: V3) -> f32 {
    let q = c.map(|v| v / 255.0 * (SIDE - 1) as f32);
    let i = q.map(|v| (v as usize).min(SIDE - 2));
    let f: V3 = std::array::from_fn(|k| q[k] - i[k] as f32);
    let mut out = 0.0;
    for n in 0..8 {
        let up = [n >> 2 & 1, n >> 1 & 1, n & 1];
        let w: f32 = (0..3).map(|k| if up[k] == 1 { f[k] } else { 1.0 - f[k] }).product();
        out += w * grid[((i[0] + up[0]) * SIDE + i[1] + up[1]) * SIDE + i[2] + up[2]];
    }
    out
}

/// Da luce lineare (radice, 4096 passi) a sRGB in 8 bit.
fn to8() -> Vec<u8> {
    (0..4096).map(|i| (enc((i as f32 / 4095.0).powi(2)) * 255.0 + 0.5) as u8).collect()
}

/// Colori che tutti hanno in mente. Un cielo violaceo torna azzurro, il verde
/// delle foglie un po' meno freddo, la pelle né verde né magenta. Poco, e solo
/// vicino a quei colori.
fn memory(o: &mut V3, skin: f32, dose: f32) {
    let (h, c) = hue(*o);
    if c < 0.008 {
        return;
    }
    let pull = |to: f32, much: f32| (to - h) * much;
    let sky = ramp(h, 262.0, 274.0) * (1.0 - ramp(h, 290.0, 302.0)) * ramp(o[0], 0.45, 0.6) * ramp(c, 0.02, 0.05) * (1.0 - ramp(c, 0.16, 0.22));
    let leaf = ramp(h, 140.0, 150.0) * (1.0 - ramp(h, 162.0, 175.0)) * ramp(c, 0.03, 0.06);
    let turn = (pull(255.0, 0.35 * sky) + pull(138.0, 0.25 * leaf) + pull(52.0, 0.18 * skin)) * dose;
    // Un filo di colore a chi ne ha poco; la pelle quasi niente.
    let more = 1.0 + dose * 0.08 * (1.0 - ramp(c, 0.05, 0.2)) * (1.0 - 0.8 * skin) * ramp(c, 0.008, 0.03);
    let (sin, cos) = turn.to_radians().sin_cos();
    let (a, b) = (o[1], o[2]);
    o[1] = (a * cos - b * sin) * more;
    o[2] = (a * sin + b * cos) * more;
}

/// Grana: la mediana delle differenze piccole tra punti vicini.
fn noise(px: &[u8], w: usize, h: usize, ch: usize) -> f32 {
    if w < 16 || h < 16 {
        return 0.0;
    }
    let g = |x: usize, y: usize| {
        let p = &px[(y * w + x) * ch..];
        0.3 * f32::from(p[0]) + 0.59 * f32::from(p[1]) + 0.11 * f32::from(p[2])
    };
    let (sx, sy) = ((w / 200).max(1), (h / 200).max(1));
    let mut v = Vec::new();
    for y in (1..h - 1).step_by(sy) {
        for x in (1..w - 1).step_by(sx) {
            let c = g(x, y);
            // Bianchi e neri pieni non hanno grana.
            if (8.0..247.0).contains(&c) {
                v.push((c - (g(x - 1, y) + g(x + 1, y) + g(x, y - 1) + g(x, y + 1)) * 0.25).abs());
            }
        }
    }
    // La parte più liscia della foto: lì quello che si vede è grana.
    if v.len() < 200 { 0.0 } else { quantile(&mut v, 0.25) / 0.319 / 1.118 / 255.0 }
}

// ------------------------------------------------------------ zona per zona

/// Quanto schiarire o scurire ogni zona: la luce si sposta, i bordi e i
/// dettagli restano (filtro guidato, calcolato in piccolo).
struct Local {
    w: usize,
    h: usize,
    gain: Vec<f32>,
}

fn blur(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let pass = |v: &[f32], w: usize, h: usize| {
        let mut out = vec![0f32; v.len()];
        for y in 0..h {
            let l = &v[y * w..(y + 1) * w];
            let mut sum: f64 = l[..=r.min(w - 1)].iter().map(|x| f64::from(*x)).sum();
            for x in 0..w {
                let (a, b) = (x.saturating_sub(r), (x + r).min(w - 1));
                // Colonne al posto delle righe: due giri fanno la foto intera.
                out[x * h + y] = (sum / (b - a + 1) as f64) as f32;
                if x + r + 1 < w {
                    sum += f64::from(l[x + r + 1]);
                }
                if x >= r {
                    sum -= f64::from(l[x - r]);
                }
            }
        }
        out
    };
    pass(&pass(v, w, h), h, w)
}

impl Local {
    #[allow(clippy::too_many_arguments)]
    fn new(px: &[u8], w: usize, h: usize, ch: usize, t: &[f32; 256], k: V3, haze: f32, gain: V3, p: &Plan, dose: f32) -> Self {
        // Fino a 1000 punti di lato: i bordi restano al loro posto anche
        // riportati sulla foto grande.
        let f = (w.max(h) as f32 / 1000.0).max(1.0);
        let (sw, sh) = (((w as f32 / f) as usize).max(1), ((h as f32 / f) as usize).max(1));
        let mut y = Vec::with_capacity(sw * sh);
        let mut warm = Vec::with_capacity(sw * sh);
        for sy in 0..sh {
            for sx in 0..sw {
                let (x0, y0) = (sx * w / sw, sy * h / sh);
                let (x1, y1) = (((sx + 1) * w / sw).max(x0 + 1), ((sy + 1) * h / sh).max(y0 + 1));
                let (mut c, mut n) = ([0f32; 3], 0f32);
                for yy in (y0..y1).step_by(((y1 - y0) / 3).max(1)) {
                    for xx in (x0..x1).step_by(((x1 - x0) / 3).max(1)) {
                        let q = &px[(yy * w + xx) * ch..];
                        for i in 0..3 {
                            c[i] += t[q[i] as usize];
                        }
                        n += 1.0;
                    }
                }
                let c: V3 = std::array::from_fn(|i| (c[i] / n - haze / gain[i].max(0.1)).max(0.0) * k[i]);
                y.push(enc(dot(c, LUMA)).clamp(0.0, 1.3));
                warm.push(if p.bw { 0.0 } else { skin(lab(c)) });
            }
        }
        let r = (sw.max(sh) / 28).max(4);
        let mean = blur(&y, sw, sh, r);
        let sq: Vec<f32> = y.iter().map(|v| v * v).collect();
        let var: Vec<f32> = blur(&sq, sw, sh, r).iter().zip(&mean).map(|(s, m)| (s - m * m).max(0.0)).collect();
        let a: Vec<f32> = var.iter().map(|v| v / (v + 0.008)).collect();
        let b: Vec<f32> = a.iter().zip(&mean).map(|(a, m)| m - a * m).collect();
        let (a, b, face) = (blur(&a, sw, sh, r), blur(&b, sw, sh, r), blur(&warm, sw, sh, r));
        let base: Vec<f32> = y.iter().zip(&a).zip(&b).map(|((y, a), b)| (a * y + b).clamp(0.001, 1.3)).collect();
        let mut sorted = base.clone();
        let top = quantile(&mut sorted, 0.998).max(1.0);
        let (lift, contrast) = (p.lift * dose, p.contrast * dose);
        const KNEE: f32 = 0.75;
        let out = base
            .iter()
            .zip(&face)
            .map(|(&v, &face)| {
                let mut n = v + lift * v * (-(v / 0.30).powi(2)).exp() * 1.5;
                // Le luci si comprimono solo se con la correzione uscirebbero
                // dalla scala: un fondo bianco resta bianco.
                if top > 1.005 && n > KNEE {
                    let (u, m) = ((n - KNEE) / (1.0 - KNEE), (top - KNEE) / (1.0 - KNEE));
                    n = KNEE + (1.0 - KNEE) * u * (1.0 + u / (m * m)) / (1.0 + u);
                }
                // Un viso bruciato dal flash: un po' meno luce.
                n -= 0.07 * dose * ramp(face, 0.25, 0.7) * ramp(n, 0.78, 0.95);
                n += contrast * (n - 0.45) * (1.0 - (n - 0.45).abs() / 0.55).max(0.0);
                (lin(n.max(0.0005)) / lin(v)).clamp(0.3, 4.0)
            })
            .collect();
        Self { w: sw, h: sh, gain: out }
    }

    /// Una riga della foto grande.
    fn row(&self, y: usize, h: usize, w: usize) -> Vec<f32> {
        let at = |i: usize, n: usize, m: usize| {
            let f = ((i as f32 + 0.5) * m as f32 / n as f32 - 0.5).clamp(0.0, (m - 1) as f32);
            (f as usize, (f as usize + 1).min(m - 1), f.fract())
        };
        let (a, b, fy) = at(y, h, self.h);
        (0..w)
            .map(|x| {
                let (l, r, fx) = at(x, w, self.w);
                let mix = |y: usize| self.gain[y * self.w + l] * (1.0 - fx) + self.gain[y * self.w + r] * fx;
                mix(a) * (1.0 - fy) + mix(b) * fy
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 240;
    const H: usize = 160;

    /// Una scena finta: grigi, cielo, prato, pelle e un muro rosso, con un po'
    /// di chiaroscuro. `f` rovina la luce.
    fn scene(f: impl Fn(V3) -> V3) -> Vec<u8> {
        let tones = [[0.5, 0.5, 0.5], [0.85, 0.85, 0.84], [0.30, 0.45, 0.70], [0.16, 0.26, 0.08], [0.55, 0.33, 0.24], [0.12, 0.12, 0.12], [0.35, 0.06, 0.05], [0.25, 0.25, 0.25]];
        let mut v = Vec::with_capacity(W * H * 4);
        for y in 0..H {
            for x in 0..W {
                let c: V3 = tones[(x / 30) % 8];
                let k = 0.15 + 0.85 * ((y / 8) as f32 / 20.0);
                v.extend(f(c.map(|q| q * k)).map(|q| (enc(q.clamp(0.0, 1.0)) * 255.0 + 0.5) as u8));
                v.push(200);
            }
        }
        v
    }

    fn fixed(px: &[u8], dose: f32) -> (Plan, Vec<u8>) {
        let p = Plan::of(px, W, H, 4);
        let mut out = px.to_vec();
        p.apply(&mut out, W, H, 4, dose);
        (p, out)
    }

    /// Differenza media di colore dal vero.
    fn away(a: &[u8], b: &[u8]) -> f32 {
        let l = |p: &[u8]| lab([p[0], p[1], p[2]].map(|v| lin(f32::from(v) / 255.0)));
        let n = a.len() / 4;
        a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0.iter()).map(|(a, b)| { let (a, b) = (l(a), l(b)); ((a[0] - b[0]).powi(2) + 4.0 * ((a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2))).sqrt() }).sum::<f32>() / n as f32 * 100.0
    }

    #[test]
    fn a_good_photo_hardly_changes() {
        let good = scene(|c| c);
        let (p, out) = fixed(&good, 1.0);
        assert!(away(&out, &good) < 4.0, "{} {p:?}", away(&out, &good));
        assert!(out.as_chunks::<4>().0.iter().all(|q| q[3] == 200), "la trasparenza non si tocca");
    }

    #[test]
    fn dark_yellow_and_hazy_photos_get_closer_to_the_truth() {
        let good = scene(|c| c);
        for (what, bad, most) in [
            ("buia", scene(|c| c.map(|v| v * 0.3)), 0.5),
            ("gialla", scene(|c| [c[0] * 1.1, c[1] * 0.93, c[2] * 0.5]), 0.6),
            ("velata", scene(|c| c.map(|v| v * 0.7 + 0.08)), 0.8),
        ] {
            let (p, out) = fixed(&bad, 1.0);
            let (was, now) = (away(&bad, &good), away(&out, &good));
            assert!(now < was * most, "{what}: {was} → {now} {p:?}");
        }
    }

    #[test]
    fn black_and_white_stays_black_and_white() {
        let bw = scene(|c| [dot(c, LUMA) * 0.4; 3]);
        let (p, out) = fixed(&bw, 1.35);
        assert!(p.bw && p.gain == [1.0; 3]);
        assert!(out.as_chunks::<4>().0.iter().all(|q| q[0].abs_diff(q[1]) <= 1 && q[1].abs_diff(q[2]) <= 1));
        assert!(out != bw);
    }

    #[test]
    fn the_dose_counts() {
        let good = scene(|c| c);
        let bad = scene(|c| c.map(|v| v * 0.3));
        let d = [0.6, 1.0, 1.35].map(|x| away(&fixed(&bad, x).1, &bad));
        assert!(d[0] < d[1] && d[1] < d[2], "{d:?}");
        assert!(away(&fixed(&good, 1.35).1, &good) < 6.0);
    }

    #[test]
    fn a_sunset_keeps_its_colour() {
        // Il cielo basso arancione, il resto scuro e neutro.
        let mut v = Vec::new();
        for y in 0..H {
            for x in 0..W {
                let k = 0.6 + 0.4 * (x as f32 / W as f32);
                let c = if y < H / 2 { [0.9 * k, 0.42 * k, 0.12 * k] } else { [0.05 * k, 0.05 * k, 0.055 * k] };
                v.extend(c.map(|q: f32| (enc(q) * 255.0) as u8));
                v.push(255);
            }
        }
        let (p, out) = fixed(&v, 1.0);
        let q = &out[(20 * W + 100) * 4..][..3];
        assert!(q[0] > q[1] + 40 && q[1] > q[2] + 30, "{q:?} {p:?}");
    }

    #[test]
    fn odd_sizes_do_not_break_it() {
        for (w, h) in [(1, 1), (1, 50), (50, 1), (3, 2), (17, 33)] {
            for fill in [0u8, 128, 255] {
                let mut px = vec![fill; w * h * 3];
                let p = Plan::of(&px, w, h, 3);
                assert!(p.sane(), "{w}×{h} {fill}: {p:?}");
                p.apply(&mut px, w, h, 3, 1.0);
                assert!(px.iter().all(|v| v.abs_diff(fill) < 60), "{w}×{h} {fill}");
            }
        }
        Plan::of(&[], 0, 0, 3).apply(&mut [], 0, 0, 3, 1.0);
    }

    #[test]
    fn a_plan_survives_the_trip_and_nonsense_is_refused() {
        let p = Plan::of(&scene(|c| c.map(|v| v * 0.4)), W, H, 4);
        let q: Plan = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(p, q);
        assert!(p.sane() && !Plan { ev: f32::NAN, ..p.clone() }.sane() && !Plan { gain: [9.0, 1.0, 1.0], ..p }.sane());
    }
}
