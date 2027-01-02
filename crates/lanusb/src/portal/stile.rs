//! LanChoice, il lato del negozio: come si presenta un evento sul tablet,
//! cosa ci può fare il cliente, la copertina, il logo, e la copia di un
//! evento con tutto uguale tranne le foto.

use super::choice::{broken, heavy, sources_of, Source};
use super::guests::{day_of, gone, now, short, Kind, Link, Visitor};
use super::{fail, ApiErr};
use crate::server::{AuthClient, Server};
use crate::thumb::{self, Want};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use lanusb_core::tr;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;

pub const COVER: &str = "cover.jpg";
pub const LOGO: &str = "logo-negozio.png";
const MAX_COVER: usize = 12 << 20;
const MAX_LOGO: usize = 1 << 20;
/// I colori pronti: sul tablet hanno già il contrasto giusto.
const ACCENTS: &[&str] = &["blu", "petrolio", "verde", "prugna", "rosa", "terra", "nero"];
/// Quello che il negozio può togliere dal tablet.
const TOOLS: &[&str] = &["maybe", "bw", "crop", "compare", "note", "copies", "names", "langs"];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    /// Due righe sotto il saluto.
    pub hello: String,
    /// Alla fine, sotto il numero.
    pub bye: String,
    /// Uno di [`ACCENTS`]; vuoto = blu.
    pub accent: String,
    /// «light», «dark», o come il tablet.
    pub theme: String,
    /// Cosa non si può fare, da [`TOOLS`].
    pub off: Vec<String>,
    /// Il contatto: «need» obbligatorio, «none» non si chiede.
    pub contact: String,
    /// Oltre questo numero non si va (0: senza limite).
    pub max: u32,
    /// Secondi prima di liberare il tablet dopo la conferma (0: uno normale).
    pub rest: u32,
    /// Miniature intere, non tagliate in quadrato.
    pub whole: bool,
    /// La lingua con cui si apre; vuota = quella del tablet.
    pub lang: String,
}

impl Style {
    pub fn clean(mut self) -> Self {
        let one = |t: &str, ok: &[&str]| ok.iter().find(|k| **k == t).map(|k| (*k).to_string()).unwrap_or_default();
        self.hello = short(&self.hello, 300);
        self.bye = short(&self.bye, 300);
        self.accent = one(&self.accent, ACCENTS);
        self.theme = one(&self.theme, &["light", "dark"]);
        self.contact = one(&self.contact, &["need", "none"]);
        self.off = TOOLS.iter().filter(|t| self.off.iter().any(|o| o == *t)).map(|t| (*t).to_string()).collect();
        self.max = self.max.min(10_000);
        self.rest = if self.rest == 0 { 0 } else { self.rest.clamp(15, 3600) };
        self.lang = lanusb_core::i18n::Lang::known(&self.lang).map(|l| l.code().into()).unwrap_or_default();
        self
    }

    /// Una conferma con `n` foto rispetta le regole del negozio?
    pub fn check(&self, n: usize, v: &Visitor) -> Result<(), ApiErr> {
        let m = self.max as usize;
        if m > 0 && n > m {
            return Err(fail(StatusCode::BAD_REQUEST, tr!(format!("al massimo {m} foto: ne hai scelte {n}"), format!("{m} photos at most: you chose {n}"))));
        }
        if self.contact == "need" && v.phone.is_empty() && v.email.is_empty() {
            return Err(fail(StatusCode::BAD_REQUEST, tr!("serve un telefono o un’e‑mail", "a phone number or an e‑mail is needed")));
        }
        Ok(())
    }
}

pub fn routes() -> axum::Router<Arc<Server>> {
    use axum::routing::{get, post, put};
    axum::Router::new()
        .route("/api/v1/choice/{id}/style", put(set_style))
        .route("/api/v1/choice/{id}/copy", post(copy))
        .route("/api/v1/choice/{id}/cover", get(cover).put(put_cover).post(aim).delete(no_cover).layer(DefaultBodyLimit::max(MAX_COVER)))
        .route("/api/v1/shop/style", put(set_shop_style))
        .route("/api/v1/shop/logo", get(logo).put(put_logo).delete(no_logo).layer(DefaultBodyLimit::max(MAX_LOGO)))
}

fn event(s: &Server, id: &str) -> Result<Link, ApiErr> {
    s.guests().get(id).filter(|l| l.kind == Kind::Give).ok_or_else(gone)
}

/// Dalla prossima occhiata i tablet lo mostrano così.
async fn set_style(State(s): State<Arc<Server>>, Path(id): Path<String>, Json(b): Json<Style>) -> Result<StatusCode, ApiErr> {
    event(&s, &id)?;
    s.guests().tune(&id, |l| l.style = b.clean()).ok_or_else(gone)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ShopStyle {
    style: Style,
    #[serde(default)]
    idle: String,
}

async fn set_shop_style(State(s): State<Arc<Server>>, Json(b): Json<ShopStyle>) -> Result<StatusCode, ApiErr> {
    s.guests().shop.change(|x| (x.style, x.idle) = (b.style.clean(), short(&b.idle, 160))).map_err(broken)?;
    Ok(StatusCode::NO_CONTENT)
}

// ------------------------------------------------------------- copertina

/// Un'immagine qualsiasi come JPEG per lo schermo, senza i dati dello scatto
/// (dove, quando, con cosa).
fn screen(b: &[u8]) -> Option<Vec<u8>> {
    let ext = if b.starts_with(&[0xFF, 0xD8]) {
        "jpg"
    } else if b.starts_with(b"\x89PNG") {
        "png"
    } else if crate::heif::is_heic(b) {
        "heic"
    } else {
        return None;
    };
    let d = tempfile::tempdir().ok()?;
    let p = d.path().join(format!("c.{ext}"));
    std::fs::write(&p, b).ok()?;
    thumb::make(&p, Want::Screen)
}

#[derive(Deserialize)]
struct CoverQuery {
    /// Una foto dell'evento, invece di un file.
    #[serde(default)]
    from: String,
}

fn stamp() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_millis() as u64)
}

async fn put_cover(State(s): State<Arc<Server>>, Path(id): Path<String>, Query(q): Query<CoverQuery>, b: Bytes) -> Result<Json<serde_json::Value>, ApiErr> {
    let l = event(&s, &id)?;
    heavy(move || {
        let g = s.guests();
        let j = if q.from.is_empty() { screen(&b) } else { g.preview(&l, &q.from, 3, false) };
        let j = j.ok_or_else(|| fail(StatusCode::BAD_REQUEST, tr!("questa immagine non si apre: usa un JPG, un PNG o un HEIC", "this image cannot be opened: use a JPG, a PNG or a HEIC")))?;
        let p = g.dir(&l.id).ok_or_else(gone)?.join(COVER);
        lanusb_core::fsutil::write_atomic(&p, &j).map_err(broken)?;
        let t = stamp();
        g.tune(&l.id, |l| (l.cover, l.focus) = (t, super::guests::middle())).ok_or_else(gone)?;
        Ok(Json(serde_json::json!({ "cover": t })))
    })
    .await?
}

#[derive(Deserialize)]
struct Aim {
    focus: [u8; 2],
}

/// Il punto che si deve vedere sempre, in verticale e in orizzontale.
async fn aim(State(s): State<Arc<Server>>, Path(id): Path<String>, Json(b): Json<Aim>) -> Result<StatusCode, ApiErr> {
    event(&s, &id)?;
    s.guests().tune(&id, |l| l.focus = b.focus.map(|v| v.min(100))).ok_or_else(gone)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn no_cover(State(s): State<Arc<Server>>, Path(id): Path<String>) -> Result<StatusCode, ApiErr> {
    event(&s, &id)?;
    s.guests().tune(&id, |l| l.cover = 0).ok_or_else(gone)?;
    if let Some(d) = s.guests().dir(&id) {
        let _ = std::fs::remove_file(d.join(COVER));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// L'immagine in `p`; l'indirizzo cambia quando cambia lei.
pub async fn image(p: PathBuf, kind: &'static str) -> Result<Response, ApiErr> {
    let b = tokio::fs::read(p).await.map_err(|_| gone())?;
    Ok(([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "private, max-age=43200")], b).into_response())
}

async fn cover(State(s): State<Arc<Server>>, Path(id): Path<String>) -> Result<Response, ApiErr> {
    let l = event(&s, &id)?;
    image(s.guests().dir(&l.id).ok_or_else(gone)?.join(COVER), "image/jpeg").await
}

// ------------------------------------------------------------------ logo

async fn put_logo(State(s): State<Arc<Server>>, b: Bytes) -> Result<StatusCode, ApiErr> {
    // Solo un PNG vero: la finestra lo prepara da qualunque immagine.
    thumb::Mark::open(&b).ok_or_else(|| fail(StatusCode::BAD_REQUEST, tr!("questa immagine non si apre: usa un JPG, un PNG o un HEIC", "this image cannot be opened: use a JPG, a PNG or a HEIC")))?;
    lanusb_core::fsutil::write_atomic(&s.data_dir().join(LOGO), &b).map_err(broken)?;
    s.guests().shop.change(|x| x.logo = stamp()).map_err(broken)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn no_logo(State(s): State<Arc<Server>>) -> Result<StatusCode, ApiErr> {
    s.guests().shop.change(|x| x.logo = 0).map_err(broken)?;
    let _ = std::fs::remove_file(s.data_dir().join(LOGO));
    Ok(StatusCode::NO_CONTENT)
}

async fn logo(State(s): State<Arc<Server>>) -> Result<Response, ApiErr> {
    image(s.data_dir().join(LOGO), "image/png").await
}

// --------------------------------------------------------- un altro uguale

#[derive(Deserialize)]
struct Copy {
    title: String,
    #[serde(default)]
    day: String,
    #[serde(default)]
    hello: Option<String>,
    /// Le cartelle del nuovo; vuoto = le foto si copiano dopo.
    #[serde(default)]
    sources: Vec<Source>,
    /// Anche la copertina: di solito no, le foto sono altre.
    #[serde(default)]
    cover: bool,
}

/// Le stesse regole, prezzi, scritta e aspetto; foto, clienti e scelte no.
pub fn twin(l: &Link, title: &str, day: &str) -> Link {
    let title = short(&title.replace('\n', " "), 80);
    Link {
        id: String::new(),
        title: if title.is_empty() { l.title.clone() } else { title },
        day: day_of(day.trim()),
        // Se durava un mese, dura un mese anche questo.
        expires: l.expires.map(|e| now() + e.saturating_sub(l.created).max(86400)),
        created: 0,
        rev: 0,
        printed: String::new(),
        paused: false,
        mark: false,
        sources: vec![],
        cover: 0,
        ..l.clone()
    }
}

async fn copy(State(s): State<Arc<Server>>, Path(id): Path<String>, who: Option<axum::Extension<AuthClient>>, Json(b): Json<Copy>) -> Result<Json<Link>, ApiErr> {
    let old = event(&s, &id)?;
    let sources = sources_of(&s, b.sources, &[])?;
    let mut l = Link { sources, ..twin(&old, &b.title, &b.day) };
    if let Some(h) = b.hello {
        l.style.hello = h;
        l.style = l.style.clean();
    }
    if let Some(w) = who {
        l.by = w.0.name;
    }
    if b.cover {
        (l.cover, l.focus) = (old.cover, old.focus);
    }
    heavy(move || {
        let g = s.guests();
        let from = g.dir(&old.id).ok_or_else(gone)?;
        let mark = if old.mark { std::fs::read(from.join("mark.png")).ok() } else { None };
        let pic = if l.cover > 0 { std::fs::read(from.join(COVER)).ok() } else { None };
        if pic.is_none() {
            l.cover = 0;
        }
        let l = g.create(l, mark.as_deref()).map_err(broken)?;
        if let (Some(p), Some(d)) = (pic, g.dir(&l.id)) {
            std::fs::write(d.join(COVER), p).map_err(broken)?;
        }
        tracing::info!("LanChoice: «{}» copiato da «{}»", l.title, old.title);
        Ok(Json(l))
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link() -> Link {
        serde_json::from_value(serde_json::json!({ "id": "a", "kind": "give", "title": "Cresima", "by": "", "created": 1000, "expires": 1000 + 30 * 86400, "keep_days": 7, "choose": true, "quota": 40, "extra": 500, "formats": [{ "name": "20×30", "price": 600 }], "mark_text": "Foto Demo", "rev": 7, "paused": true, "cover": 5, "printed": "x", "day": "2026-05-10" })).unwrap()
    }

    #[test]
    fn a_twin_keeps_the_rules_and_loses_the_rest() {
        let mut l = link();
        l.style = Style { max: 80, accent: "verde".into(), ..Default::default() };
        let t = twin(&l, " Cresima\nbis ", "2027-05-09");
        assert_eq!((t.title.as_str(), t.day.as_str(), t.quota, t.extra, &t.formats, &t.style, t.mark_text.as_str(), t.choose), ("Cresima bis", "2027-05-09", 40, Some(500), &l.formats, &l.style, "Foto Demo", true));
        assert_eq!((t.rev, t.paused, t.cover, t.printed.as_str(), t.sources.len()), (0, false, 0, "", 0));
        let left = t.expires.unwrap() - now();
        assert!((29 * 86400..=30 * 86400).contains(&left), "{left}");
        // Senza nome resta quello di prima, un giorno finto sparisce.
        let t = twin(&l, "  ", "domani");
        assert_eq!((t.title.as_str(), t.day.as_str()), ("Cresima", ""));
    }

    #[test]
    fn only_known_choices_stay() {
        let s: Style = serde_json::from_value(serde_json::json!({ "accent": "url(x)", "theme": "dark", "off": ["bw", "boh", "bw", "maybe"], "contact": "need", "max": 99_999_999, "rest": 1, "hello": "x".repeat(900), "lang": "xx" })).unwrap();
        let s = s.clean();
        assert_eq!((s.accent.as_str(), s.theme.as_str(), s.off.join(","), s.max, s.rest, s.hello.len(), s.lang.as_str()), ("", "dark", "maybe,bw".into(), 10_000, 15, 300, ""));
        assert_eq!(s.clone().clean(), s);
        // Una scheda di prima si apre ancora.
        assert_eq!((link().style, link().focus), (Style::default(), [50, 40]));
    }

    #[test]
    fn the_rules_hold_at_the_end() {
        let s = Style { max: 2, contact: "need".into(), ..Default::default() };
        let v = Visitor { email: "a@b.it".into(), ..Default::default() };
        assert!(s.check(2, &v).is_ok() && s.check(3, &v).is_err() && s.check(1, &Visitor::default()).is_err());
        assert!(Style::default().check(5000, &Visitor::default()).is_ok());
    }

    #[test]
    fn a_cover_is_an_image() {
        assert!(screen(b"<svg onload=alert(1)>").is_none() && screen(b"\xFF\xD8rotta").is_none() && screen(b"").is_none());
    }
}
