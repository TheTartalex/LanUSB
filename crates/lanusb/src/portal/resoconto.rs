//! Il resoconto di uno o più eventi di LanChoice: quante foto, in quali
//! formati, quanto fa e quanto tempo ci hanno messo i clienti. Alla finestra
//! come JSON, al negozio come Excel o PDF: i conti si fanno solo qui.

use super::choice::heavy;
use super::excel::{book, Sheet, Val};
use super::guests::{gone, now, Kind, Link, Visitor};
use super::registro::{cut, money, width, Doc, Op, Pen, BLUE, DIM, H, INK, LINE, M, SOFT, W};
use super::ApiErr;
use crate::logfile::local_minute;
use crate::server::Server;
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::Json;
use lanusb_core::tr;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

/// Le foto più scelte di un evento.
const TOP: usize = 12;
/// Meno di 5 minuti, 15, 30, un'ora, oltre.
const STEPS: [u32; 4] = [300, 900, 1800, 3600];

/// Un formato ordinato, sommato.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
struct Size {
    name: String,
    photos: u32,
    copies: u32,
    /// Centesimi.
    amount: u64,
    priced: bool,
    currency: String,
}

/// La scelta di un cliente, con il conto fatto.
#[derive(Debug, Clone, Default, Serialize)]
struct Person {
    event: usize,
    id: String,
    name: String,
    number: u32,
    done: bool,
    picks: u32,
    maybe: u32,
    dropped: u32,
    /// Foto guardate e giudicate.
    seen: u32,
    extra: u32,
    copies: u32,
    bw: u32,
    cropped: u32,
    notes: u32,
    sizes: Vec<Size>,
    /// Coppie di prodotti combinati, e quanto hanno risparmiato.
    pairs: u32,
    saved: u64,
    /// Centesimi; `priced` dice se aveva un prezzo.
    total: u64,
    priced: bool,
    currency: String,
    spent: u32,
    sittings: u32,
    began: u64,
    ended: u64,
}

fn person(event: usize, l: &Link, v: &Visitor) -> Person {
    let cur = v.prices.as_ref().map_or(&l.currency, |p| &p.currency);
    let currency = if cur.is_empty() { "€".to_string() } else { cur.clone() };
    let mut sizes: Vec<Size> = Vec::new();
    for o in v.order.iter().filter(|o| v.picks.contains(&o.file)) {
        let at = sizes.iter().position(|s| s.name == o.format).unwrap_or_else(|| {
            sizes.push(Size { name: o.format.clone(), currency: currency.clone(), ..Default::default() });
            sizes.len() - 1
        });
        let s = &mut sizes[at];
        s.photos += 1;
        s.copies += o.copies;
        s.amount += u64::from(o.price.unwrap_or(0)) * u64::from(o.copies);
        s.priced |= o.price.is_some();
    }
    let deals = v.deals.iter().filter(|d| v.picks.contains(&d.file));
    let (pairs, saved) = deals.fold((0, 0), |s, d| (s.0 + d.n, s.1 + u64::from(d.off) * u64::from(d.n)));
    let extra = u64::from(v.extra) * u64::from(v.extra_price.unwrap_or(0));
    Person {
        event,
        id: v.id.clone(),
        name: if v.name.is_empty() { v.folders.join(", ") } else { v.name.clone() },
        number: v.number,
        done: v.done,
        picks: v.picks.len() as u32,
        maybe: v.maybe.len() as u32,
        dropped: v.dropped.len() as u32,
        seen: (v.picks.len() + v.maybe.len() + v.no.len()) as u32,
        extra: v.extra,
        copies: sizes.iter().map(|s| s.copies).sum(),
        bw: v.edits.values().filter(|e| e.bw).count() as u32,
        cropped: v.edits.values().filter(|e| e.crop.is_some()).count() as u32,
        notes: v.notes.len() as u32,
        pairs,
        saved,
        total: (sizes.iter().map(|s| s.amount).sum::<u64>() + extra).saturating_sub(saved),
        priced: sizes.iter().any(|s| s.priced) || (v.extra > 0 && v.extra_price.is_some()),
        sizes,
        currency,
        spent: v.spent,
        sittings: v.sittings,
        began: v.began,
        ended: if v.ended > 0 { v.ended } else if v.done { v.at } else { 0 },
    }
}

/// Quanto ci hanno messo quelli di cui si sa.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
struct Times {
    known: usize,
    mean: u32,
    /// Metà dei clienti ci mette meno.
    half: u32,
    min: u32,
    max: u32,
    /// Secondi per ogni foto guardata.
    each: f32,
    sittings: f32,
    steps: [u32; 5],
}

fn times(p: &[&Person]) -> Times {
    let p: Vec<_> = p.iter().filter(|p| p.spent > 0).collect();
    if p.is_empty() {
        return Times::default();
    }
    let mut t: Vec<u32> = p.iter().map(|p| p.spent).collect();
    t.sort_unstable();
    let (n, sum) = (t.len(), t.iter().map(|x| u64::from(*x)).sum::<u64>());
    let mut steps = [0; 5];
    for x in &t {
        steps[STEPS.iter().position(|s| x < s).unwrap_or(4)] += 1;
    }
    let seen: u32 = p.iter().map(|p| p.seen).sum();
    Times { known: n, mean: (sum / n as u64) as u32, half: (t[(n - 1) / 2] + t[n / 2]) / 2, min: t[0], max: t[n - 1], each: if seen > 0 { sum as f32 / seen as f32 } else { 0.0 }, sittings: p.iter().map(|p| p.sittings as f32).sum::<f32>() / n as f32, steps }
}

/// I conti di un gruppo di clienti.
#[derive(Debug, Clone, Default, Serialize)]
struct Sum {
    customers: usize,
    done: usize,
    picks: u32,
    maybe: u32,
    dropped: u32,
    extra: u32,
    copies: u32,
    bw: u32,
    cropped: u32,
    notes: u32,
    pairs: u32,
    sizes: Vec<Size>,
    /// Per valuta: totale in centesimi e da quanti clienti.
    money: Vec<(String, u64, u32)>,
    time: Times,
}

/// `open`: conta anche chi non ha ancora confermato.
fn sum(all: &[&Person], open: bool) -> Sum {
    let p: Vec<&Person> = all.iter().copied().filter(|p| open || p.done).collect();
    let add = |f: fn(&Person) -> u32| p.iter().map(|p| f(p)).sum::<u32>();
    let mut sizes: Vec<Size> = Vec::new();
    let mut money: Vec<(String, u64, u32)> = Vec::new();
    for x in &p {
        for s in &x.sizes {
            match sizes.iter_mut().find(|k| k.name == s.name && k.currency == s.currency) {
                Some(k) => (k.photos, k.copies, k.amount, k.priced) = (k.photos + s.photos, k.copies + s.copies, k.amount + s.amount, k.priced || s.priced),
                None => sizes.push(s.clone()),
            }
        }
        if x.priced {
            match money.iter_mut().find(|m| m.0 == x.currency) {
                Some(m) => (m.1, m.2) = (m.1 + x.total, m.2 + 1),
                None => money.push((x.currency.clone(), x.total, 1)),
            }
        }
    }
    sizes.sort_by(|a, b| b.copies.cmp(&a.copies).then_with(|| a.name.cmp(&b.name)));
    Sum {
        customers: all.len(),
        done: all.iter().filter(|p| p.done).count(),
        picks: add(|p| p.picks),
        maybe: add(|p| p.maybe),
        dropped: add(|p| p.dropped),
        extra: add(|p| p.extra),
        copies: add(|p| p.copies),
        bw: add(|p| p.bw),
        cropped: add(|p| p.cropped),
        notes: add(|p| p.notes),
        pairs: add(|p| p.pairs),
        sizes,
        money,
        time: times(&p),
    }
}

#[derive(Debug, Clone, Serialize)]
struct Event {
    id: String,
    title: String,
    day: String,
    created: u64,
    /// Foto da scegliere, e cartelle di clienti non ancora passati.
    photos: usize,
    waiting: usize,
    top: Vec<(String, u32)>,
    sum: Sum,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    at: u64,
    open: bool,
    /// Il nome del negozio.
    #[serde(skip)]
    shop: String,
    events: Vec<Event>,
    people: Vec<Person>,
    total: Sum,
}

/// Le foto scelte da più clienti, dalla più scelta.
fn top<'a>(v: impl Iterator<Item = &'a Visitor>) -> Vec<(String, u32)> {
    let mut n: BTreeMap<&str, u32> = BTreeMap::new();
    for p in v.flat_map(|v| &v.picks) {
        *n.entry(p).or_default() += 1;
    }
    let mut t: Vec<(String, u32)> = n.into_iter().filter(|x| x.1 > 1).map(|(f, n)| (f.to_string(), n)).collect();
    t.sort_by_key(|x| std::cmp::Reverse(x.1));
    t.truncate(TOP);
    t
}

fn report(data: Vec<(Link, Vec<Visitor>, usize, usize)>, shop: String, open: bool) -> Report {
    let (mut events, mut people) = (Vec::new(), Vec::new());
    for (i, (l, who, photos, waiting)) in data.into_iter().enumerate() {
        // Mandato su un tablet e mai toccato: non è un cliente.
        let who: Vec<Visitor> = who.into_iter().filter(|v| v.done || v.picks.len() + v.maybe.len() + v.no.len() > 0).collect();
        let mut mine: Vec<Person> = who.iter().map(|v| person(i, &l, v)).collect();
        mine.sort_by_key(|p| (!p.done, p.ended, p.began));
        let sum = sum(&mine.iter().collect::<Vec<_>>(), open);
        events.push(Event { id: l.id, title: l.title, day: l.day, created: l.created, photos, waiting, top: top(who.iter().filter(|v| open || v.done)), sum });
        people.extend(mine);
    }
    let total = sum(&people.iter().collect::<Vec<_>>(), open);
    Report { at: now(), open, shop, events, people, total }
}

// ------------------------------------------------------------- parole

/// «1 h 05 min», «12 min», «45 s».
fn lasts(s: u32) -> String {
    match s {
        0 => "—".into(),
        1..=59 => format!("{s} s"),
        60..=3599 => format!("{} min", (s + 30) / 60),
        _ => format!("{} h {:02} min", s / 3600, s % 3600 / 60),
    }
}

fn steps() -> [String; 5] {
    [tr!("meno di 5 min", "under 5 min").into(), "5–15 min".into(), "15–30 min".into(), "30–60 min".into(), tr!("più di un’ora", "over an hour").into()]
}

fn coins(m: &[(String, u64, u32)]) -> String {
    if m.is_empty() { "—".into() } else { m.iter().map(|m| money(u32::try_from(m.1).unwrap_or(u32::MAX), &m.0)).collect::<Vec<_>>().join(" + ") }
}

/// Quanto spende in media un cliente.
fn mean(m: &[(String, u64, u32)]) -> Vec<(String, u64, u32)> {
    m.iter().map(|m| (m.0.clone(), m.1 / u64::from(m.2.max(1)), 1)).collect()
}

/// Il giorno dell'evento come lo scrive il negozio.
fn day(d: &str) -> String {
    match (lanusb_core::i18n::lang(), d.get(..4), d.get(5..7), d.get(8..10)) {
        (lanusb_core::i18n::Lang::En, ..) => d.into(),
        (_, Some(y), Some(m), Some(g)) => format!("{g}/{m}/{y}"),
        _ => d.into(),
    }
}

/// Senza nome: il numero d'ordine, o niente.
fn called(p: &Person) -> String {
    if p.name.is_empty() { tr!("senza nome", "no name").into() } else { p.name.clone() }
}

// -------------------------------------------------------------- Excel

fn xlsx(r: &Report) -> Vec<u8> {
    let b = |t: &str| Val::Bold(t.into());
    let t = |t: &str| Val::Text(t.into());
    let n = |n: u32| Val::Int(n.into());
    let time = |s: u32| if s == 0 { Val::None } else { Val::Time(s.into()) };
    let cents = |m: &[(String, u64, u32)]| match m {
        [] => Val::None,
        [m] => Val::Money(m.1 as i64),
        _ => Val::Text(coins(m)),
    };
    let cur = |m: &[(String, u64, u32)]| if let [m] = m { Val::Text(m.0.clone()) } else { Val::None };
    let line = |name: Val, d: &str, photos: usize, s: &Sum, wait: usize| vec![name, t(&day(d)), Val::Int(photos as u64), Val::Int(s.customers as u64), Val::Int(s.done as u64), Val::Int(wait as u64), n(s.picks), n(s.maybe), n(s.dropped), n(s.extra), n(s.copies), cents(&s.money), cents(&mean(&s.money)), cur(&s.money), time(s.time.mean), time(s.time.half), time(s.time.min), time(s.time.max), n(s.cropped), n(s.bw), n(s.notes)];
    let mut rows = vec![[tr!("Evento", "Event"), tr!("Data", "Date"), tr!("Foto da scegliere", "Photos to choose from"), tr!("Clienti", "Customers"), tr!("Hanno confermato", "Confirmed"), tr!("Devono ancora venire", "Still to come"), tr!("Foto scelte", "Photos chosen"), tr!("In forse", "Maybe"), tr!("Scelte e poi tolte", "Chosen then removed"), tr!("Foto in più", "Extra photos"), tr!("Copie", "Copies"), tr!("Totale", "Total"), tr!("Media a cliente", "Average per customer"), tr!("Valuta", "Currency"), tr!("Tempo medio", "Average time"), tr!("Metà entro", "Half within"), tr!("Il più veloce", "Fastest"), tr!("Il più lento", "Slowest"), tr!("Ritagliate", "Cropped"), tr!("In bianco e nero", "Black and white"), tr!("Con una richiesta", "With a request")].map(b).to_vec()];
    rows.extend(r.events.iter().map(|e| line(t(&e.title), &e.day, e.photos, &e.sum, e.waiting)));
    if r.events.len() > 1 {
        rows.push(line(b(tr!("Totale", "Total")), "", r.events.iter().map(|e| e.photos).sum(), &r.total, r.events.iter().map(|e| e.waiting).sum()));
    }
    let mut out = vec![Sheet { name: tr!("Eventi", "Events").into(), wide: [&[34, 12][..], &[16; 19][..]].concat(), rows }];

    let mut rows = vec![[tr!("Evento", "Event"), tr!("Formato", "Format"), tr!("Foto", "Photos"), tr!("Copie", "Copies"), tr!("Importo", "Amount"), tr!("Valuta", "Currency")].map(b).to_vec()];
    let size = |e: Val, s: &Size| vec![e, t(&s.name), n(s.photos), n(s.copies), if s.priced { Val::Money(s.amount as i64) } else { Val::None }, t(&s.currency)];
    rows.extend(r.events.iter().flat_map(|e| e.sum.sizes.iter().map(|s| size(t(&e.title), s))));
    if r.events.len() > 1 {
        rows.extend(r.total.sizes.iter().map(|s| size(b(tr!("Totale", "Total")), s)));
    }
    out.push(Sheet { name: tr!("Formati", "Formats").into(), wide: vec![34, 28, 10, 10, 12, 8], rows });

    let mut rows = vec![[tr!("Evento", "Event"), tr!("Cliente", "Customer"), tr!("Ordine", "Order"), tr!("Ha confermato", "Confirmed"), tr!("Foto scelte", "Photos chosen"), tr!("In forse", "Maybe"), tr!("Scelte e poi tolte", "Chosen then removed"), tr!("Foto in più", "Extra photos"), tr!("Copie", "Copies"), tr!("Formati", "Formats"), tr!("Totale", "Total"), tr!("Valuta", "Currency"), tr!("Tempo di scelta", "Time to choose"), tr!("Volte", "Sittings"), tr!("Inizio", "Start"), tr!("Conferma", "Confirmation")].map(b).to_vec()];
    rows.extend(r.people.iter().map(|p| {
        let when = |at: u64| if at == 0 { Val::None } else { Val::Text(local_minute(at)) };
        let sizes = p.sizes.iter().map(|s| format!("{} ×{}", s.name, s.copies)).collect::<Vec<_>>().join(", ");
        vec![t(&r.events[p.event].title), t(&called(p)), if p.number > 0 { n(p.number) } else { Val::None }, t(if p.done { tr!("sì", "yes") } else { "no" }), n(p.picks), n(p.maybe), n(p.dropped), n(p.extra), n(p.copies), t(&sizes), if p.priced { Val::Money(p.total as i64) } else { Val::None }, t(&p.currency), time(p.spent), if p.sittings > 0 { n(p.sittings) } else { Val::None }, when(p.began), when(p.ended)]
    }));
    out.push(Sheet { name: tr!("Clienti", "Customers").into(), wide: vec![34, 26, 9, 14, 12, 10, 16, 12, 9, 36, 12, 8, 14, 8, 18, 18], rows });

    let tops: Vec<_> = r.events.iter().flat_map(|e| e.top.iter().map(|(f, k)| vec![t(&e.title), t(f.split_once('/').map_or(f, |x| x.1)), n(*k)])).collect();
    if !tops.is_empty() {
        let head = [tr!("Evento", "Event"), tr!("Foto", "Photo"), tr!("Clienti", "Customers")].map(b).to_vec();
        out.push(Sheet { name: tr!("Foto più scelte", "Most chosen photos").into(), wide: vec![34, 40, 10], rows: [vec![head], tops].concat() });
    }
    book(&out)
}

// ---------------------------------------------------------------- PDF

fn title(r: &Report) -> String {
    if let [e] = r.events.as_slice() { e.title.clone() } else { let n = r.events.len(); tr!(format!("{n} eventi"), format!("{n} events")) }
}

/// Barre orizzontali: nome, barra, quanti, e se serve un importo.
fn bars(p: &mut Pen, rows: &[(String, u32, String)]) {
    let most = rows.iter().map(|r| r.1).max().unwrap_or(0).max(1) as f32;
    let (x, w) = (M + 170.0, W - 2.0 * M - 170.0 - 130.0);
    for (name, n, more) in rows {
        p.room(17.0);
        p.text(M, p.y + 10.0, 10.0, false, INK, &cut(name, 10.0, false, 160.0));
        if *n > 0 {
            p.op(Op::Fill { x, y: p.y + 3.0, w: (w * *n as f32 / most).max(2.0), h: 8.0, color: BLUE });
        }
        p.right(W - M - 82.0, p.y + 10.0, 10.0, true, INK, &n.to_string());
        p.right(W - M, p.y + 10.0, 10.0, false, DIM, more);
        p.y += 17.0;
    }
}

fn heading(p: &mut Pen, t: &str) {
    p.y += 14.0;
    // Un titolo non resta da solo in fondo alla pagina.
    p.room(52.0);
    p.text(M, p.y + 10.0, 11.5, true, INK, t);
    p.y += 20.0;
}

/// I conti di un evento, o di tutti.
fn part(p: &mut Pen, s: &Sum, photos: usize, waiting: usize) {
    let of = |a: usize, b: usize| if a == b { a.to_string() } else { tr!(format!("{a} di {b}"), format!("{a} of {b}")) };
    let tiles = [(of(s.done, s.customers), tr!("clienti che hanno confermato", "customers who confirmed")), (s.picks.to_string(), tr!("foto scelte", "photos chosen")), (if s.money.is_empty() { s.copies.to_string() } else { coins(&s.money) }, if s.money.is_empty() { tr!("copie da stampare", "copies to print") } else { tr!("totale", "total") }), (lasts(s.time.mean), tr!("tempo medio", "average time"))];
    const GAP: f32 = 8.0;
    let w = (W - 2.0 * M - 3.0 * GAP) / 4.0;
    p.room(56.0);
    for (i, (big, small)) in tiles.iter().enumerate() {
        let x = M + i as f32 * (w + GAP);
        p.op(Op::Fill { x, y: p.y, w, h: 48.0, color: SOFT });
        let size = if width(big, 17.0, true) > w - 20.0 { 11.0 } else { 17.0 };
        p.text(x + 10.0, p.y + 23.0, size, true, INK, &cut(big, size, true, w - 20.0));
        p.text(x + 10.0, p.y + 38.0, 8.0, false, DIM, &cut(small, 8.0, false, w - 16.0));
    }
    p.y += 62.0;
    let mut more: Vec<String> = Vec::new();
    let mut say = |n: usize, t: &str| if n > 0 { more.push(format!("{t}: {n}")) };
    say(photos, tr!("foto da scegliere", "photos to choose from"));
    say(waiting, tr!("clienti ancora da vedere", "customers still to come"));
    say(s.extra as usize, tr!("foto in più", "extra photos"));
    say(s.maybe as usize, tr!("rimaste in forse", "left as maybe"));
    say(s.dropped as usize, tr!("scelte e poi tolte", "chosen then removed"));
    say(s.cropped as usize, tr!("ritagliate", "cropped"));
    say(s.bw as usize, tr!("in bianco e nero", "black and white"));
    say(s.notes as usize, tr!("con una richiesta", "with a request"));
    if !s.money.is_empty() {
        more.push(format!("{}: {}", tr!("media a cliente", "average per customer"), coins(&mean(&s.money))));
    }
    // A capo tra una voce e l'altra.
    let mut line = String::new();
    for x in more {
        let next = if line.is_empty() { x.clone() } else { format!("{line}  ·  {x}") };
        if width(&next, 9.5, false) > W - 2.0 * M {
            p.room(13.0);
            p.text(M, p.y + 8.0, 9.5, false, DIM, &line);
            p.y += 13.0;
            line = x;
        } else {
            line = next;
        }
    }
    p.text(M, p.y + 8.0, 9.5, false, DIM, &line);
    p.y += 13.0;
    if !s.sizes.is_empty() {
        heading(p, tr!("Copie per formato", "Copies per format"));
        bars(p, &s.sizes.iter().map(|k| (k.name.clone(), k.copies, if k.priced { money(u32::try_from(k.amount).unwrap_or(u32::MAX), &k.currency) } else { String::new() })).collect::<Vec<_>>());
    }
    if s.time.known > 0 {
        heading(p, tr!("Tempo per scegliere", "Time to choose"));
        let k = &s.time;
        let t = if k.known > 1 { let (h, a, b) = (lasts(k.half), lasts(k.min), lasts(k.max)); tr!(format!("metà dei clienti entro {h}, da {a} a {b}"), format!("half of the customers within {h}, from {a} to {b}")) } else { lasts(k.mean) };
        let each = format!("{:.0} s", k.each);
        p.text(M, p.y + 8.0, 9.5, false, DIM, &format!("{t}  ·  {}", tr!(format!("{each} a foto"), format!("{each} per photo"))));
        p.y += 18.0;
        if k.known > 1 {
            bars(p, &steps().into_iter().zip(k.steps).map(|(t, n)| (t, n, String::new())).collect::<Vec<_>>());
        }
    }
}

fn table(p: &mut Pen, people: &[&Person]) {
    if people.is_empty() {
        return;
    }
    heading(p, tr!("Clienti", "Customers"));
    let at = [M + 300.0, M + 345.0, M + 430.0, W - M];
    let head = |p: &mut Pen| {
        for (x, t) in at.iter().zip([tr!("Foto", "Photos"), tr!("Copie", "Copies"), tr!("Totale", "Total"), tr!("Tempo", "Time")]) {
            p.right(*x, p.y + 8.0, 8.5, true, DIM, t);
        }
        p.y += 14.0;
    };
    head(p);
    for c in people {
        if p.y + 16.0 > H - M - 26.0 {
            p.page();
            head(p);
        }
        let name = if c.number > 0 { format!("{}  ·  {}", called(c), c.number) } else { called(c) };
        let name = if c.done { name } else { format!("{name}  ({})", tr!("non ha finito", "not finished")) };
        p.text(M, p.y + 9.0, 10.0, false, INK, &cut(&name, 10.0, false, 255.0));
        let cells = [c.picks.to_string(), if c.copies > 0 { c.copies.to_string() } else { "—".into() }, if c.priced { money(u32::try_from(c.total).unwrap_or(u32::MAX), &c.currency) } else { "—".into() }, lasts(c.spent)];
        for (x, t) in at.iter().zip(&cells) {
            p.right(*x, p.y + 9.0, 10.0, false, INK, t);
        }
        p.op(Op::Fill { x: M, y: p.y + 13.5, w: W - 2.0 * M, h: 0.5, color: LINE });
        p.y += 16.0;
    }
}

fn lay(r: &Report) -> Doc {
    let mut doc = Doc::default();
    let mut p = Pen { doc: &mut doc, y: M };
    p.page();
    p.text(M, M + 10.0, 10.0, false, DIM, &cut(&r.shop, 10.0, false, 320.0));
    p.right(W - M, M + 10.0, 9.5, false, DIM, &local_minute(r.at));
    p.text(M, M + 34.0, 18.0, true, INK, &cut(&title(r), 18.0, true, W - 2.0 * M));
    p.y = M + 44.0;
    if let [e] = r.events.as_slice() {
        if !e.day.is_empty() {
            p.text(M, p.y + 8.0, 10.0, false, DIM, &day(&e.day));
            p.y += 16.0;
        }
    }
    p.op(Op::Fill { x: M, y: p.y, w: W - 2.0 * M, h: 1.2, color: BLUE });
    p.y += 14.0;
    if r.open {
        p.text(M, p.y + 8.0, 9.5, false, DIM, tr!("C’è anche chi non ha ancora confermato.", "It also counts those who have not confirmed yet."));
        p.y += 18.0;
    }
    part(&mut p, &r.total, r.events.iter().map(|e| e.photos).sum(), r.events.iter().map(|e| e.waiting).sum());
    for (i, e) in r.events.iter().enumerate() {
        let mine: Vec<&Person> = r.people.iter().filter(|c| c.event == i).collect();
        if r.events.len() > 1 {
            p.y += 22.0;
            p.room(150.0);
            p.op(Op::Fill { x: M, y: p.y, w: W - 2.0 * M, h: 1.2, color: BLUE });
            p.text(M, p.y + 20.0, 14.0, true, INK, &cut(&e.title, 14.0, true, W - 2.0 * M - 90.0));
            p.right(W - M, p.y + 20.0, 9.5, false, DIM, &day(&e.day));
            p.y += 32.0;
            part(&mut p, &e.sum, e.photos, e.waiting);
        }
        table(&mut p, &mine);
    }
    let n = doc.pages.len();
    for (i, pg) in doc.pages.iter_mut().enumerate() {
        let i = i + 1;
        let t = tr!(format!("pagina {i} di {n}"), format!("page {i} of {n}"));
        pg.push(Op::Text { x: W - M - width(&t, 8.5, false), y: H - M + 6.0, size: 8.5, bold: false, color: DIM, text: t });
    }
    doc
}

// ------------------------------------------------------------- dai PC

pub fn routes() -> axum::Router<Arc<Server>> {
    axum::Router::new().route("/api/v1/choice/report", axum::routing::get(get))
}

#[derive(Deserialize)]
struct Ask {
    /// Gli eventi, separati da virgole; vuoto = tutti.
    #[serde(default)]
    ids: String,
    /// Anche chi non ha finito.
    #[serde(default)]
    open: u8,
    #[serde(default, rename = "as")]
    kind: String,
}

async fn get(State(s): State<Arc<Server>>, Query(q): Query<Ask>) -> Result<Response, ApiErr> {
    heavy(move || {
        let g = s.guests();
        let mut seen = HashSet::new();
        let links: Vec<Link> = if q.ids.is_empty() { g.list() } else { q.ids.split(',').filter(|i| seen.insert(*i)).filter_map(|i| g.get(i)).collect() };
        let data: Vec<_> = links
            .into_iter()
            .filter(|l| l.kind == Kind::Give && !l.booth)
            .map(|l| {
                let (who, people) = (g.visitors(&l.id), g.people(&l, false));
                let met: HashSet<&String> = who.iter().flat_map(|v| &v.folders).collect();
                let waiting = people.iter().filter(|p| !met.contains(&p.0)).count();
                let photos = g.view(&l, &[], false).files.len() + people.iter().map(|p| p.1).sum::<usize>();
                (l, who, photos, waiting)
            })
            .collect();
        if data.is_empty() {
            return Err(gone());
        }
        let shop = g.shop.get().heading.lines().next().unwrap_or_default().trim().to_string();
        let r = report(data, if shop.is_empty() { s.name() } else { shop }, q.open == 1);
        let file = |ext: &str| {
            let t: String = title(&r).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
            format!("attachment; filename=\"LanChoice-{}.{ext}\"", t.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-"))
        };
        Ok(match q.kind.as_str() {
            "xlsx" => ([(header::CONTENT_TYPE, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_string()), (header::CONTENT_DISPOSITION, file("xlsx"))], xlsx(&r)).into_response(),
            "pdf" => ([(header::CONTENT_TYPE, "application/pdf".to_string()), (header::CONTENT_DISPOSITION, file("pdf"))], lay(&r).pdf(&format!("LanChoice: {}", title(&r)))).into_response(),
            _ => Json(serde_json::to_value(&r).unwrap_or_default()).into_response(),
        })
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(title: &str) -> Link {
        serde_json::from_value(serde_json::json!({ "id": "a", "kind": "give", "title": title, "by": "", "created": 0, "expires": null, "keep_days": 7, "day": "2026-05-10" })).unwrap()
    }

    fn who(name: &str, done: bool, spent: u32, lines: serde_json::Value) -> Visitor {
        serde_json::from_value(serde_json::json!({ "id": "1", "name": name, "at": 50, "done": done, "number": if done { 321 } else { 0 }, "picks": ["a", "b"], "no": ["c", "d"], "order": lines, "spent": spent, "sittings": 1, "began": 10 })).unwrap()
    }

    fn sample() -> Report {
        let a = vec![
            who("Anna Demo", true, 600, serde_json::json!([{ "file": "a", "format": "10×15", "copies": 3, "price": 50 }, { "file": "b", "format": "10×15", "copies": 1, "price": 50 }, { "file": "b", "format": "20×30", "copies": 1, "price": 600 }, { "file": "tolta", "format": "20×30", "copies": 9, "price": 600 }])),
            Visitor { extra: 2, extra_price: Some(500), deals: vec![super::super::combinati::Deal { file: "a".into(), a: "10×15".into(), b: "File".into(), n: 1, off: 100 }], ..who("Bruno Demo", true, 1200, serde_json::json!([])) },
            who("", false, 90, serde_json::json!([{ "file": "a", "format": "10×15", "copies": 50, "price": 50 }])),
            // Mai cominciato.
            Visitor { name: "Carla Demo".into(), ..Default::default() },
        ];
        let b = vec![Visitor { spent: 0, ..who("Rossi <&> Demo", true, 0, serde_json::json!([{ "file": "a", "format": "10×15", "copies": 2, "price": null }])) }];
        report(vec![(link("Cresima Demo"), a, 120, 3), (link("Matrimonio Demo"), b, 80, 0)], "Foto Demo".into(), false)
    }

    #[test]
    fn the_sums_are_right() {
        let r = sample();
        let (a, t) = (&r.events[0].sum, &r.total);
        assert_eq!((a.customers, a.done, a.picks, a.copies, a.extra, a.pairs), (3, 2, 4, 5, 2, 1));
        assert_eq!(a.sizes.iter().map(|s| (s.name.as_str(), s.photos, s.copies, s.amount)).collect::<Vec<_>>(), [("10×15", 2, 4, 200), ("20×30", 1, 1, 600)]);
        // 8,00 di Anna, 10,00 meno 1,00 di Bruno.
        assert_eq!(a.money, [("€".to_string(), 1700, 2)]);
        assert_eq!((a.time.known, a.time.mean, a.time.half, a.time.min, a.time.max, a.time.steps), (2, 900, 900, 600, 1200, [0, 1, 1, 0, 0]));
        assert!((a.time.each - 225.0).abs() < 0.1);
        // Chi non ha un tempo non conta nella media, ma nelle copie sì.
        assert_eq!((t.customers, t.done, t.copies, t.time.known, t.sizes[0].copies), (4, 3, 7, 2, 6));
        assert!(!r.people[3].priced && r.people[2].name.is_empty());
        assert_eq!(r.events[0].top, [("a".to_string(), 2), ("b".to_string(), 2)]);
        // Con chi non ha finito.
        let p: Vec<&Person> = r.people.iter().collect();
        assert_eq!((sum(&p, true).copies, sum(&[], true).time), (57, Times::default()));
    }

    #[test]
    fn words_for_times() {
        assert_eq!([0, 45, 60, 629, 3599, 3900].map(lasts), ["—", "45 s", "1 min", "10 min", "60 min", "1 h 05 min"]);
    }

    #[test]
    fn excel_and_pdf_are_whole() {
        let r = sample();
        let x = xlsx(&r);
        assert!(x.starts_with(b"PK\x03\x04") && x.len() > 3000);
        let p = lay(&r);
        let all: String = p.pages.iter().flatten().filter_map(|o| if let Op::Text { text, .. } = o { Some(format!("{text}\n")) } else { None }).collect();
        for w in ["Cresima Demo", "Matrimonio Demo", "Anna Demo", "10×15", "Rossi <&> Demo", "15 min"] {
            assert!(all.contains(w), "{w}: {all}");
        }
        assert!(p.pdf("x").starts_with(b"%PDF"));
        // Tanti clienti: pagine nuove, niente fuori dal foglio.
        let many: Vec<Visitor> = (0..200).map(|i| who(&format!("Cliente {i} con un nome molto lungo che non ci sta proprio nella riga"), i % 3 > 0, 60 * i, serde_json::json!([{ "file": "a", "format": "Un formato dal nome lunghissimo, su carta lucida", "copies": i, "price": 99_999_999 }]))).collect();
        let d = lay(&report(vec![(link(&"Evento ".repeat(40)), many, 1, 1)], "x".repeat(300), true));
        assert!(d.pages.len() > 3);
        for o in d.pages.iter().flatten() {
            if let Op::Text { x, y, size, bold, text, .. } = o {
                assert!(*x > 0.0 && x + width(text, *size, *bold) < W && *y < H - 20.0, "{x} {y} {text}");
            }
        }
    }
}
