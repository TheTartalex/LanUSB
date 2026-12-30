//! **Smistamento della coda**: più stampanti che lavorano come una sola. Ogni
//! stampa va a quella con la carta giusta per il formato; se la carta giusta ce
//! l'ha più d'una, a quella con meno lavoro davanti. Chi resta senza niente da
//! fare prende le stampe in attesa delle altre.
//!
//! Le stampanti possono essere di modelli e marche diverse: ogni driver chiama
//! formati e voci a modo suo, quindi la stampa va ridetta ([`refit`]). I colori
//! però non escono identici: con la stessa carta due modelli diversi si dividono
//! le foto solo se lo si chiede, se no uno sostituisce l'altro quando è fermo.
//!
//! Si sposta solo quando si sa che carta c'è: nel dubbio la stampa resta sulla
//! stampante scelta.

use crate::supplies::{Paper, PrinterStatus};
use lanusb_core::autoshare::driver::{Choice, DriverOption, Kind};
use lanusb_core::autoshare::print::{PrintCaps, PrintSettings};

/// Tante copie di una foto si dividono solo da qui in su.
const SPLIT_FROM: u32 = 12;
/// Meno di così non vale la pena di dividerle.
const PART: u32 = 6;

/// La carta montata, per quello che serve a scegliere.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Loaded {
    /// Larghezza del rotolo in mm, o 0 per un nastro.
    pub roll: u32,
    /// Formato del nastro in mm («15×23» → 150 × 230).
    pub ribbon: Option<(u32, u32)>,
    pub finish: Option<&'static str>,
}

/// [`Loaded`] letto da un file.
#[derive(serde::Deserialize)]
struct Wire {
    #[serde(default)]
    roll: u32,
    #[serde(default)]
    ribbon: Option<(u32, u32)>,
    #[serde(default)]
    finish: Option<String>,
}

impl<'de> serde::Deserialize<'de> for Loaded {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let w = <Wire as serde::Deserialize>::deserialize(d)?;
        // Le finiture sono poche e fisse: una mai vista vale «non si sa».
        let finish = w.finish.and_then(|s| ["gloss", "satin", "matte"].into_iter().find(|f| *f == s));
        Ok(Self { roll: w.roll, ribbon: w.ribbon, finish })
    }
}

impl Loaded {
    pub fn of(p: &Paper) -> Option<Self> {
        match p.kind {
            "roll" => Some(Self::roll(p.width_mm?, p.finish)),
            "ribbon" => {
                let (a, b) = p.size.as_deref()?.split_once('×')?;
                let cm = |t: &str| t.trim().parse::<u32>().ok().map(|n| n * 10);
                Some(Self { roll: 0, ribbon: Some((cm(a)?, cm(b)?)), finish: p.finish })
            }
            _ => None,
        }
    }

    pub fn roll(width: u32, finish: Option<&'static str>) -> Self {
        Self { roll: width, ribbon: None, finish }
    }

    /// Una stampa pronta per questa esce uguale dall'altra?
    pub fn same(&self, o: &Self) -> bool {
        self.ribbon == o.ribbon && self.roll.abs_diff(o.roll) <= 2 && (self.finish == o.finish || self.finish.is_none() || o.finish.is_none())
    }

    /// Un formato `w` × `h` mm esce da questa carta? Sul rotolo la prima misura
    /// è la sua larghezza.
    pub fn fits(&self, (w, h): (f64, f64)) -> bool {
        let Some((a, b)) = self.ribbon else { return (w - f64::from(self.roll)).abs() <= 2.5 };
        // Il nastro ha la sua larghezza (13, 15 o 20): un 10×15 non esce da
        // quello del 13×18.
        let wide = [a, b].iter().find_map(|n| [127u32, 152, 203].into_iter().find(|x| x.abs_diff(*n) < 8)).map(f64::from);
        let room = w.min(h) <= f64::from(a.min(b)) + 10.0 && w.max(h) <= f64::from(a.max(b)) + 10.0;
        room && wide.is_none_or(|x| (w - x).abs() < 10.0 || (h - x).abs() < 10.0)
    }
}

/// Una stampante del gruppo, vista al momento di scegliere.
#[derive(Debug, Clone, Default)]
pub struct Seat {
    /// Marca e modello (USB).
    pub model: Option<(u16, u16)>,
    pub loaded: Option<Loaded>,
    /// Il suo driver non ha il formato chiesto.
    pub unfit: bool,
    /// Spenta, scollegata o presa in USB fisico.
    pub away: bool,
    /// Ferma: carta finita, sportello aperto, errore.
    pub blocked: bool,
    /// Stampe che ha già davanti.
    pub load: u32,
}

impl Seat {
    /// Stesso modello: stesso driver, stessi colori.
    pub fn twin(&self, o: &Self) -> bool {
        self.model.is_some() && self.model == o.model
    }
}

/// La stampante è ferma e da sola non riparte?
pub fn blocked(st: &PrinterStatus) -> bool {
    const STOP: [&str; 14] = ["media-empty", "media-needed", "media-jam", "media-mismatch", "marker-supply-empty", "toner-empty", "marker-waste-full", "cover-open", "door-open", "offline", "paused", "scrap-box-missing", "ribbon", "other"];
    st.state.as_deref() == Some("stopped")
        || st.reasons.iter().filter(|r| !r.ends_with("-report") && !r.ends_with("-warning")).any(|r| {
            let r = r.trim_end_matches("-error");
            STOP.contains(&r) || r.starts_with("fault-")
        })
}

/// A chi mandare `copies` copie di un formato: (posizione in `seats`, quante).
/// La prima è la stampante chiesta. `mix`: modelli diversi si dividono le foto.
pub fn choose(seats: &[Seat], size: Option<(f64, f64)>, copies: u32, mix: bool) -> Vec<(usize, u32)> {
    let stay = vec![(0, copies)];
    let Some(me) = seats.first() else { return stay };
    let fits = |s: &Seat| size.zip(s.loaded.as_ref()).map(|(z, l)| l.fits(z));
    let good = fits(me) != Some(false);
    let mut who: Vec<usize> = (0..seats.len())
        .filter(|&i| {
            let s = &seats[i];
            match (&me.loaded, &s.loaded) {
                _ if s.away => false,
                _ if i == 0 => good,
                _ if s.unfit => false,
                // La carta è la stessa di quella chiesta.
                (Some(a), Some(b)) if good => a.same(b) && (mix || s.twin(me) || me.blocked || me.away),
                // Quella chiesta non c'è, o ha un'altra carta: basta che il formato esca.
                _ => (!good || me.away) && fits(s) == Some(true),
            }
        })
        .collect();
    // Meglio la stessa superficie di quella chiesta, e una che non sia ferma.
    let mut prefer = |ok: &dyn Fn(&Seat) -> bool| {
        if who.iter().any(|&i| ok(&seats[i])) {
            who.retain(|&i| ok(&seats[i]));
        }
    };
    if let Some(f) = me.loaded.as_ref().and_then(|l| l.finish) {
        prefer(&|s| s.loaded.as_ref().is_some_and(|l| l.finish == Some(f)));
    }
    prefer(&|s| !s.blocked);
    if !mix {
        // Un modello solo, se si può quello chiesto: le foto di un ordine
        // escono con gli stessi colori.
        prefer(&|s| s.twin(me));
        if let Some(m) = who.first().map(|&i| &seats[i]) {
            who.retain(|&i| std::ptr::eq(&seats[i], m) || seats[i].twin(m));
        }
    }
    let Some(&first) = who.iter().min_by_key(|&&i| seats[i].load) else { return stay };
    if copies < SPLIT_FROM || who.len() < 2 {
        return vec![(first, copies)];
    }
    // Due alla volta: con il nastro doppio escono in coppia.
    let mut got = vec![0u32; seats.len()];
    let mut rest = copies;
    while rest > 0 {
        let n = rest.min(2);
        if let Some(&i) = who.iter().min_by_key(|&&i| seats[i].load + got[i]) {
            got[i] += n;
        }
        rest -= n;
    }
    // Una parte troppo piccola la fa chi ne ha già di più.
    if let Some(&top) = who.iter().max_by_key(|&&i| got[i]) {
        for &i in who.iter().filter(|&&i| i != top) {
            if got[i] < PART {
                got[top] += std::mem::take(&mut got[i]);
            }
        }
    }
    who.into_iter().filter(|&i| got[i] > 0).map(|i| (i, got[i])).collect()
}

/// La misura di un formato, a misura («mm:152x203») o del driver.
pub fn size_of(media: &str, caps: &PrintCaps) -> Option<(f64, f64)> {
    lanusb_core::autoshare::winprint::custom(media)
        .map(|c| (f64::from(c.w) / 10.0, f64::from(c.h) / 10.0))
        .or_else(|| caps.papers.iter().chain(&caps.forms).find(|p| p.name == media).map(|p| (p.w_mm, p.h_mm)))
}

/// Superficie detta dal nome che il driver dà alla carta.
fn finish_of(name: &str) -> Option<&'static str> {
    let t = name.to_lowercase();
    let has = |l: &[&str]| l.iter().any(|x| t.contains(x));
    if has(&["semigloss", "semi-gloss", "semi gloss", "luster", "lustre", "satin", "pearl", "silk", "perla"]) {
        Some("satin")
    } else if has(&["gloss", "lucid", "brillant", "glänz", "brillo"]) {
        Some("gloss")
    } else if has(&["matt", "opac"]) {
        Some("matte")
    } else {
        None
    }
}

/// Formato del driver con più pezzi per foglio («(6x4) x 2»).
fn several(name: &str) -> bool {
    let t = name.trim_end_matches([')', ' ']);
    let Some((head, n)) = t.char_indices().last().map(|(i, _)| t.split_at(i)) else { return false };
    let Some(before) = head.trim_end().strip_suffix(['x', 'X', '×', '*']) else { return false };
    matches!(n, "2" | "3" | "4") && !before.ends_with(|c: char| c.is_ascii_digit())
}

/// La stessa stampa detta come la vuole il driver di un'altra stampante, che
/// monta `have`. None se quel formato non ce l'ha. Delle voci restano quelle che
/// hanno tutte: formato, copie, adatta, bianco e nero; il tipo di carta è quello
/// montato lì, il resto come è impostata lei.
pub fn refit(st: &PrintSettings, from: &PrintCaps, to: &PrintCaps, have: Option<&Loaded>) -> Option<PrintSettings> {
    let media = match st.media.as_deref() {
        None => None,
        Some(m) => Some(paper_for(size_of(m, from)?, m, to)?),
    };
    let mut out = PrintSettings { media, preset: None, media_type: None, options: Default::default(), ..st.clone() };
    let grey = |o: &DriverOption, id: &str| {
        let t = id.to_lowercase();
        o.kind == Kind::Color && (t.contains("mono") || t.contains("gray") || t.contains("grey") || (o.key == "dm:color" && t == "1"))
    };
    if from.options.iter().any(|o| st.options.get(&o.key).is_some_and(|id| grey(o, id))) {
        for o in &to.options {
            if let Some(c) = o.choices.iter().find(|c| grey(o, &c.id)) {
                out.options.insert(o.key.clone(), c.id.clone());
            }
        }
    }
    if let Some(f) = have.and_then(|h| h.finish) {
        if let Some(o) = to.options.iter().find(|o| matches!(o.kind, Kind::Media | Kind::Finish)) {
            let good: Vec<&Choice> = o.choices.iter().filter(|c| finish_of(&c.name) == Some(f)).collect();
            // Più di una, e nessuna è quella impostata: non si tira a indovinare.
            if let ([c], true) = (&good[..], good.iter().all(|c| o.current.as_ref() != Some(&c.id))) {
                out.options.insert(o.key.clone(), c.id.clone());
            }
        }
    }
    Some(out)
}

/// Il formato `w` × `h` mm come lo chiama il driver `to`.
fn paper_for((w, h): (f64, f64), asked: &str, to: &PrintCaps) -> Option<String> {
    let own = asked.starts_with("mm:");
    if !to.known && to.papers.is_empty() {
        return own.then(|| asked.to_string());
    }
    // Sul rotolo la prima misura è la sua larghezza; gli altri girano la foto.
    let off = |a: f64, b: f64| {
        let d = |x: f64, y: f64| (a - x).abs().max((b - y).abs());
        if to.roll { d(w, h) } else { d(w, h).min(d(h, w)) }
    };
    let shape = |a: f64, b: f64| ((a.min(b) / a.max(b)) / (w.min(h) / w.max(h)) - 1.0).abs() < 0.04;
    let near = to.papers.iter().filter(|p| p.w_mm > 0.0 && p.h_mm > 0.0 && !several(&p.name)).min_by(|a, b| off(a.w_mm, a.h_mm).total_cmp(&off(b.w_mm, b.h_mm))).map(|p| (p, off(p.w_mm, p.h_mm)));
    if let Some((p, _)) = near.filter(|n| n.1 <= 1.5) {
        return Some(p.name.clone());
    }
    let fits = to.custom && to.limits.is_none_or(|l| w >= l[0] - 1.0 && w <= l[2] + 1.0 && h >= l[1] - 1.0 && h <= l[3] + 1.0);
    let made = || fits.then(|| if own { asked.to_string() } else { format!("mm:{}x{}", w.round(), h.round()) });
    if to.roll {
        return made();
    }
    // Quelli del driver sono un poco più grandi, per l'abbondanza.
    near.filter(|(p, n)| *n < 7.0 && shape(p.w_mm, p.h_mm)).map(|(p, _)| p.name.clone()).or_else(made)
}

/// Pagine di un TIFF: le coppie sul nastro doppio partono in un file solo.
pub fn pages(b: &[u8]) -> u32 {
    let le = match b.get(..4) {
        Some(b"II*\0") => true,
        Some(b"MM\0*") => false,
        _ => return 1,
    };
    let num = |at: usize, n: usize| -> Option<usize> {
        let v = b.get(at..at.checked_add(n)?)?;
        let add = |a: usize, x: &u8| a << 8 | usize::from(*x);
        Some(if le { v.iter().rev().fold(0, add) } else { v.iter().fold(0, add) })
    };
    let (mut at, mut n) = (num(4, 4), 0);
    while let Some(p) = at.filter(|p| *p > 0 && n < 1000) {
        let Some(tags) = num(p, 2) else { break };
        n += 1;
        at = num(p + 2 + tags * 12, 4);
    }
    n.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roll(w: u32, load: u32) -> Seat {
        Seat { model: Some((1, 1)), loaded: Some(Loaded::roll(w, Some("gloss"))), load, ..Default::default() }
    }

    #[test]
    fn each_size_goes_to_the_printer_with_its_paper() {
        // Due D800: una con il 10, una con il 15.
        let s = [roll(102, 0), roll(152, 9)];
        assert_eq!(choose(&s, Some((102.0, 152.0)), 3, false), [(0, 3)]);
        assert_eq!(choose(&s, Some((152.0, 203.0)), 3, false), [(1, 3)], "anche se ha più lavoro");
        // Nessuna ha il 20: resta dov'era, e lo dice la pagina.
        assert_eq!(choose(&s, Some((203.0, 305.0)), 40, false), [(0, 40)]);
        // Senza un formato chiesto resta sulla sua carta.
        assert_eq!(choose(&s, None, 50, false), [(0, 50)]);
    }

    #[test]
    fn with_the_same_paper_the_work_is_shared() {
        let s = [roll(152, 5), roll(152, 2), roll(102, 0)];
        let z = Some((152.4, 101.6));
        assert_eq!(choose(&s, z, 1, false), [(1, 1)]);
        assert_eq!(choose(&s, None, 1, false), [(1, 1)]);
        assert_eq!(choose(&s, z, 11, false), [(1, 11)]);
        // 40 copie: finiscono insieme, 5 + 18 e 2 + 22.
        let v = choose(&s, z, 40, false);
        assert_eq!(v.iter().map(|x| x.1).sum::<u32>(), 40);
        assert_eq!(v.len(), 2);
        assert!((5 + v[0].1).abs_diff(2 + v[1].1) <= 2 && v.iter().all(|x| x.1 % 2 == 0), "{v:?}");
        // Una ha già tanto da fare: le fa tutte l'altra.
        assert_eq!(choose(&[roll(152, 30), roll(152, 0)], z, 12, false), [(1, 12)]);
    }

    #[test]
    fn stopped_and_missing_printers_are_avoided() {
        let z = Some((152.0, 203.0));
        let stop = |s: Seat| Seat { blocked: true, ..s };
        let away = |s: Seat| Seat { away: true, ..s };
        assert_eq!(choose(&[stop(roll(152, 0)), roll(152, 9)], z, 1, false), [(1, 1)]);
        assert_eq!(choose(&[stop(roll(152, 0)), stop(roll(152, 9))], z, 1, false), [(0, 1)]);
        assert_eq!(choose(&[away(roll(152, 0)), roll(152, 9)], z, 1, false), [(1, 1)]);
        // Presa in USB fisico, e non si sa che carta ha: basta il formato.
        assert_eq!(choose(&[away(Seat::default()), roll(152, 0)], z, 1, false), [(1, 1)]);
        assert_eq!(choose(&[away(Seat::default()), roll(152, 0)], None, 1, false), [(0, 1)]);
        // Una che non dice la carta non riceve niente.
        assert_eq!(choose(&[roll(152, 5), Seat::default()], z, 40, false), [(0, 40)]);
        assert_eq!(choose(&[Seat::default(), roll(152, 0)], z, 1, false), [(0, 1)]);
        assert_eq!(choose(&[], z, 1, false), [(0, 1)]);
    }

    #[test]
    fn the_surface_counts() {
        let satin = Seat { model: Some((1, 1)), loaded: Some(Loaded::roll(152, Some("satin"))), ..Default::default() };
        let z = Some((152.0, 102.0));
        assert_eq!(choose(&[roll(152, 9), satin.clone()], z, 1, false), [(0, 1)], "lucida e satinata non sono uguali");
        assert_eq!(choose(&[roll(102, 0), satin.clone()], z, 1, false), [(1, 1)], "ma è l'unica che ha il 15");
        assert_eq!(choose(&[roll(102, 0), satin, roll(152, 7)], z, 1, false), [(2, 1)]);
    }

    #[test]
    fn different_models_share_only_if_asked() {
        let other = |s: Seat| Seat { model: Some((2, 7)), ..s };
        let z = Some((152.0, 203.0));
        // D800 con il 10 e Fuji con il 15: ognuna i suoi formati.
        let s = [roll(102, 0), other(roll(152, 9))];
        assert_eq!(choose(&s, z, 30, false), [(1, 30)]);
        assert_eq!(choose(&s, Some((102.0, 152.0)), 30, false), [(0, 30)]);
        // Stessa carta: resta sulla sua, a meno che non si voglia dividere.
        let s = [roll(152, 9), other(roll(152, 0))];
        assert_eq!(choose(&s, z, 40, false), [(0, 40)]);
        assert_eq!(choose(&s, z, 40, true).len(), 2);
        // Ferma: la sostituisce l'altra, ma prima una uguale.
        let stop = Seat { blocked: true, ..roll(152, 0) };
        assert_eq!(choose(&[stop.clone(), other(roll(152, 0))], z, 40, false), [(1, 40)]);
        assert_eq!(choose(&[stop.clone(), other(roll(152, 0)), roll(152, 50)], z, 40, false), [(2, 40)]);
        // Il formato non c'è nel suo driver.
        assert_eq!(choose(&[stop, Seat { unfit: true, ..other(roll(152, 0)) }], z, 4, false), [(0, 4)]);
        // Chi la sostituisce è di un modello solo.
        assert_eq!(choose(&[roll(102, 0), other(roll(152, 5)), roll(152, 9), other(roll(152, 5))], z, 40, false), [(2, 40)]);
        assert_eq!(choose(&[roll(102, 0), other(roll(152, 5)), Seat { model: Some((3, 3)), ..roll(152, 0) }], z, 40, false), [(1, 40)]);
    }

    #[test]
    fn a_print_is_said_again_for_another_driver() {
        use lanusb_core::autoshare::print::Paper as Size;
        let size = |name: &str, w_mm: f64, h_mm: f64| Size { name: name.into(), w_mm, h_mm };
        let pick = |key: &str, kind: Kind, l: &[(&str, &str)]| DriverOption { key: key.into(), name: key.into(), kind, choices: l.iter().map(|(id, name)| Choice { id: (*id).into(), name: (*name).into() }).collect(), current: Some(l[0].0.into()) };
        let epson = PrintCaps {
            known: true,
            roll: true,
            custom: true,
            limits: Some([89.0, 89.0, 210.0, 1000.0]),
            papers: vec![size("15.2x20.3cm", 152.0, 203.0)],
            options: vec![pick("m", Kind::Media, &[("G", "Epson Glossy"), ("L", "Epson Luster")]), pick("c", Kind::Color, &[("psk:Color", "Colore"), ("psk:Monochrome", "Grigi")]), pick("q", Kind::Quality, &[("s", "Standard"), ("h", "Alta")])],
            ..Default::default()
        };
        let fuji = PrintCaps { papers: vec![size("152x203", 152.4, 203.2)], options: vec![pick("Paper", Kind::Media, &[("1", "Glossy"), ("2", "Silk")]), pick("dm:color", Kind::Color, &[("2", "Colore"), ("1", "Mono")])], ..epson.clone() };
        let dnp = PrintCaps { known: true, papers: vec![size("(6x4)", 156.1, 105.0), size("(6x4) x 2", 156.1, 208.0), size("(6x8)", 156.1, 208.0)], ..Default::default() };
        let st = |media: &str, o: &[(&str, &str)]| PrintSettings { copies: 3, media: Some(media.into()), media_type: Some(4), options: o.iter().map(|(a, b)| ((*a).to_string(), (*b).to_string())).collect(), ..Default::default() };
        let satin = Loaded::roll(152, Some("satin"));
        let r = refit(&st("15.2x20.3cm", &[("m", "G"), ("q", "h"), ("c", "psk:Monochrome")]), &epson, &fuji, Some(&satin)).unwrap();
        assert_eq!((r.media.as_deref(), r.copies, r.media_type), (Some("152x203"), 3, None));
        assert_eq!(r.options.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>(), [("Paper", "2"), ("dm:color", "1")]);
        // Sul rotolo 15×10 e 10×15 non sono la stessa cosa.
        assert_eq!(refit(&st("mm:152x102", &[]), &epson, &fuji, None).unwrap().media.as_deref(), Some("mm:152x102"));
        assert_eq!(refit(&st("mm:152x203", &[]), &epson, &dnp, None).unwrap().media.as_deref(), Some("(6x8)"));
        assert_eq!(refit(&st("mm:102x152", &[]), &epson, &dnp, None).unwrap().media.as_deref(), Some("(6x4)"));
        assert_eq!(refit(&st("(6x4)", &[]), &dnp, &epson, None).unwrap().media.as_deref(), Some("mm:156x105"));
        assert!(refit(&st("mm:203x305", &[]), &epson, &dnp, None).is_none(), "non c'è");
        assert!(refit(&st("boh", &[]), &epson, &dnp, None).is_none(), "non si sa quanto è grande");
        assert!(several("(6x4) x 2") && !several("6x4x2") && !several("(6x4)") && !several("10x12") && !several("6x4"));
    }

    #[test]
    fn ribbons() {
        let p = |t: &str| Loaded::of(&Paper { kind: "ribbon", size: Some(t.into()), ..Default::default() }).unwrap();
        let (big, mid) = (p("15×23"), p("13×18"));
        assert!(big.fits((156.1, 105.0)) && big.fits((156.1, 232.0)) && !big.fits((127.0, 178.0)));
        assert!(mid.fits((127.0, 178.0)) && !mid.fits((156.1, 105.0)));
        assert!(!big.same(&mid) && big.same(&p("15×23")) && !big.same(&Loaded::roll(152, None)));
        assert!(Loaded::of(&Paper { kind: "roll", ..Default::default() }).is_none());
    }

    #[test]
    fn what_stops_a_printer() {
        let st = |r: &str| PrinterStatus { reasons: vec![r.into()], ..Default::default() };
        for r in ["media-empty-error", "media-needed-error", "fault-21301-error", "offline", "paused"] {
            assert!(blocked(&st(r)), "{r}");
        }
        for r in ["marker-supply-low-warning", "media-low-warning", "marker-waste-almost-full-warning", "media-empty-report"] {
            assert!(!blocked(&st(r)), "{r}");
        }
        assert!(blocked(&PrinterStatus { state: Some("stopped".into()), ..Default::default() }));
    }

    #[test]
    fn tiff_pages() {
        // Due pagine senza voci, la seconda subito dopo la prima.
        let two = [&b"II*\0"[..], &8u32.to_le_bytes(), &[0, 0], &14u32.to_le_bytes(), &[0, 0], &[0; 4]].concat();
        assert_eq!((pages(&two), pages(b"\xff\xd8\xff\xe0"), pages(b"II*\0"), pages(b"")), (2, 1, 1, 1));
    }
}
