//! Le voci che ogni driver di stampa mette a disposizione: qualità, bianco e
//! nero, finitura, taglio, profilo… Su Windows arrivano dal documento
//! PrintCapabilities (lo stesso della finestra di stampa del sistema), su CUPS
//! da `lpoptions -l`. Qui si leggono e si preparano; le chiamate di sistema
//! stanno in `winprint`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A che cosa serve una voce: l'interfaccia la mette al posto giusto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Velocità contro qualità.
    Quality,
    Resolution,
    Color,
    Media,
    Finish,
    Cut,
    Borderless,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub id: String,
    pub name: String,
}

/// Una voce del driver con le sue scelte; `key` e `id` tornano in
/// [`super::print::PrintSettings::options`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriverOption {
    pub key: String,
    pub name: String,
    pub kind: Kind,
    pub choices: Vec<Choice>,
    /// Quella impostata adesso sulla stampante.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
}

/// Dal nome interno e da quello mostrato.
pub fn kind_of(key: &str, name: &str) -> Kind {
    let t = format!("{key} {name}").to_lowercase();
    let has = |l: &[&str]| l.iter().any(|x| t.contains(x));
    if has(&["borderless", "senza bordi", "senza margini"]) {
        Kind::Borderless
    } else if has(&["resolution", "risoluzione"]) {
        Kind::Resolution
    } else if has(&["overcoat", "finish", "laminat", "finitura", "surface"]) {
        Kind::Finish
    } else if has(&["mediatype", "media type", "tipo di carta", "tipo carta", "paper type"]) {
        Kind::Media
    } else if has(&["cutter", "cutting", "2inch", "2-inch", "taglio", "taglia ", "autocut", "trim"]) || t.split([' ', ':', '_', '-']).any(|w| w == "cut") {
        Kind::Cut
    } else if has(&["outputcolor", "colormodel", "colormode", "color mode", "grayscale", "bianco e nero", "scala di grigi"]) {
        Kind::Color
    } else if has(&["quality", "qualit", "printspeed", "print speed", "velocit"]) {
        Kind::Quality
    } else {
        Kind::Other
    }
}

/// «PageOutputQuality» → «Page Output Quality», se il driver non dà un nome.
fn words(key: &str) -> String {
    let mut out = String::new();
    let mut low = false;
    for c in key.rsplit(':').next().unwrap_or(key).chars() {
        if c.is_uppercase() && low {
            out.push(' ');
        }
        low = c.is_lowercase() || c.is_ascii_digit();
        out.push(if c == '_' { ' ' } else { c });
    }
    out
}

/// `lpoptions -l`: «Chiave/Nome: scelta *attuale scelta». Le misure della
/// carta si scelgono altrove.
pub fn from_lpoptions(out: &str) -> Vec<DriverOption> {
    let mut l = Vec::new();
    for line in out.lines() {
        let Some((head, rest)) = line.split_once(':') else { continue };
        let (key, name) = head.split_once('/').unwrap_or((head, ""));
        if key.is_empty() || key.contains(' ') || matches!(key, "PageSize" | "PageRegion" | "media" | "ImageableArea" | "PaperDimension") {
            continue;
        }
        let mut current = None;
        let choices: Vec<Choice> = rest
            .split_whitespace()
            // «Custom.REAL» chiede un numero: non è una scelta.
            .filter(|c| !c.trim_start_matches('*').starts_with("Custom."))
            .map(|c| {
                let id = c.trim_start_matches('*').to_string();
                if c.starts_with('*') {
                    current = Some(id.clone());
                }
                Choice { name: words(&id), id }
            })
            .collect();
        if choices.len() > 1 {
            let name = if name.trim().is_empty() { words(key) } else { name.trim().to_string() };
            l.push(DriverOption { key: key.to_string(), kind: kind_of(key, &name), name, choices, current });
        }
    }
    l
}

// ------------------------------------------------------------ PrintCapabilities

#[derive(Debug, Default, Clone)]
struct Node {
    tag: String,
    attrs: Vec<(String, String)>,
    text: String,
    kids: Vec<Node>,
}

fn unescape(t: &str) -> String {
    if !t.contains('&') {
        return t.to_string();
    }
    let mut out = String::new();
    let mut rest = t;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|e| *e < 12) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let e = &rest[1..end];
        let c = match e {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => e.strip_prefix("#x").map(|h| u32::from_str_radix(h, 16)).or_else(|| e.strip_prefix('#').map(str::parse)).and_then(Result::ok).and_then(char::from_u32),
        };
        out.extend(c);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

fn escape(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

impl Node {
    /// Quanto basta per i documenti di stampa: elementi, attributi e testo.
    fn parse(xml: &str) -> Option<Node> {
        let mut stack = vec![Node::default()];
        let mut rest = xml;
        while let Some(i) = rest.find('<') {
            stack.last_mut()?.text.push_str(&unescape(rest[..i].trim()));
            rest = &rest[i..];
            if let Some(r) = rest.strip_prefix("<!--") {
                rest = &r[r.find("-->")? + 3..];
                continue;
            }
            // Un «>» può stare dentro un valore tra virgolette.
            let mut quote = None;
            let end = rest.char_indices().find(|(_, c)| {
                match quote {
                    Some(q) if *c == q => quote = None,
                    None if *c == '"' || *c == '\'' => quote = Some(*c),
                    None if *c == '>' => return true,
                    _ => {}
                }
                false
            })?;
            let inside = &rest[1..end.0];
            rest = &rest[end.0 + 1..];
            if inside.starts_with(['?', '!']) {
                continue;
            }
            if inside.starts_with('/') {
                let n = stack.pop()?;
                stack.last_mut()?.kids.push(n);
                continue;
            }
            if stack.len() > 64 {
                return None;
            }
            let alone = inside.ends_with('/');
            let inside = inside.trim_end_matches('/');
            let cut = inside.find(char::is_whitespace).unwrap_or(inside.len());
            let mut n = Node { tag: inside[..cut].to_string(), ..Node::default() };
            let mut a = inside[cut..].trim_start();
            while let Some((k, v)) = a.split_once('=') {
                let v = v.trim_start();
                let q = v.chars().next().filter(|c| *c == '"' || *c == '\'')?;
                let e = v[1..].find(q)?;
                n.attrs.push((k.trim().to_string(), unescape(&v[1..=e])));
                a = v[e + 2..].trim_start();
            }
            if alone {
                stack.last_mut()?.kids.push(n);
            } else {
                stack.push(n);
            }
        }
        (stack.len() == 1).then(|| stack.pop())??.kids.pop()
    }

    fn is(&self, local: &str) -> bool {
        self.tag.rsplit(':').next() == Some(local)
    }

    fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == k).map(|a| a.1.as_str())
    }

    fn kids<'a>(&'a self, local: &'a str) -> impl Iterator<Item = &'a Node> {
        self.kids.iter().filter(move |k| k.is(local))
    }

    /// Il testo del `Value` di una proprietà.
    fn value(&self) -> &str {
        self.kids("Value").next().map_or("", |v| v.text.as_str())
    }

    fn display(&self) -> Option<&str> {
        self.kids("Property").find(|p| p.attr("name").is_some_and(|n| n.ends_with(":DisplayName"))).map(Node::value).filter(|t| !t.is_empty())
    }

    fn write(&self, out: &mut String) {
        out.push('<');
        out.push_str(&self.tag);
        for (k, v) in &self.attrs {
            out.push_str(&format!(" {k}=\"{}\"", escape(v)));
        }
        out.push('>');
        out.push_str(&escape(&self.text));
        self.kids.iter().for_each(|k| k.write(out));
        out.push_str(&format!("</{}>", self.tag));
    }

    /// Nome di una scelta; quelle senza nome (le risoluzioni) si riconoscono
    /// dai valori.
    fn id(&self) -> Option<String> {
        if let Some(n) = self.attr("name") {
            return Some(n.to_string());
        }
        let v: Vec<&str> = self.kids("ScoredProperty").map(Node::value).filter(|v| !v.is_empty()).collect();
        (!v.is_empty()).then(|| v.join("x"))
    }

    fn features<'a>(&'a self, out: &mut Vec<&'a Node>) {
        for f in self.kids("Feature") {
            out.push(f);
            f.features(out);
        }
    }
}

/// Voci che LanUSB decide da sé: misura, verso, pagine per foglio, copie.
const OURS: &[&str] = &["PageMediaSize", "PageOrientation", "PageScaling", "PagePoster", "PageMirrorImage", "PageDevmodeSnapshot"];

fn skipped(key: &str) -> bool {
    let l = key.rsplit(':').next().unwrap_or(key);
    OURS.contains(&l) || l.contains("NUp") || l.ends_with("Collate")
}

/// Voci del driver dal documento PrintCapabilities; `ticket` è il PrintTicket
/// con le impostazioni di adesso.
pub fn from_capabilities(xml: &str, ticket: Option<&str>) -> Vec<DriverOption> {
    let Some(root) = Node::parse(xml) else { return Vec::new() };
    let now = ticket.and_then(Node::parse);
    let (mut all, mut set) = (Vec::new(), Vec::new());
    root.features(&mut all);
    if let Some(n) = &now {
        n.features(&mut set);
    }
    let mut out: Vec<DriverOption> = Vec::new();
    for f in all {
        let Some(key) = f.attr("name").filter(|k| !skipped(k)) else { continue };
        let many = f.kids("Property").any(|p| p.attr("name").is_some_and(|n| n.ends_with(":SelectionType")) && p.value().ends_with("PickMany"));
        if many || out.iter().any(|o| o.key == key) {
            continue;
        }
        // Le scelte che chiedono un numero a parte non si offrono.
        let choices: Vec<Choice> = f
            .kids("Option")
            .filter(|o| !o.kids("ScoredProperty").any(|s| s.kids("ParameterRef").next().is_some()))
            .filter_map(|o| o.id().map(|id| Choice { name: o.display().map_or_else(|| words(&id), str::to_string), id }))
            .collect();
        if choices.len() < 2 {
            continue;
        }
        let name = f.display().map_or_else(|| words(key), str::to_string);
        let current = set.iter().find(|s| s.attr("name") == Some(key)).and_then(|s| s.kids("Option").next()).and_then(Node::id).filter(|c| choices.iter().any(|x| x.id == *c));
        out.push(DriverOption { key: key.to_string(), kind: kind_of(key, &name), name, choices, current });
    }
    out
}

/// Il PrintTicket con le sole scelte fatte, da unire a quello della
/// stampante. Passano solo voci e scelte che il driver ha davvero.
pub fn delta_ticket(xml: &str, picks: &BTreeMap<String, String>) -> Option<String> {
    let root = Node::parse(xml)?;
    let mut all = Vec::new();
    root.features(&mut all);
    let mut body = String::new();
    for f in all {
        let Some(key) = f.attr("name").filter(|k| !skipped(k)) else { continue };
        let Some(o) = picks.get(key).and_then(|want| f.kids("Option").find(|o| o.id().as_deref() == Some(want.as_str()))) else { continue };
        let attrs = o.attr("name").map(|n| vec![("name".to_string(), n.to_string())]).unwrap_or_default();
        let option = Node { tag: o.tag.clone(), attrs, text: String::new(), kids: o.kids("ScoredProperty").cloned().collect() };
        Node { tag: f.tag.clone(), attrs: vec![("name".into(), key.to_string())], text: String::new(), kids: vec![option] }.write(&mut body);
    }
    if body.is_empty() {
        return None;
    }
    let pre = root.tag.split_once(':').map(|(p, _)| format!("{p}:")).unwrap_or_default();
    let ns: String = root.attrs.iter().filter(|a| a.0.starts_with("xmlns")).map(|(k, v)| format!(" {k}=\"{}\"", escape(v))).collect();
    Some(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><{pre}PrintTicket{ns} version=\"1\">{body}</{pre}PrintTicket>"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPS: &str = r#"<?xml version="1.0"?>
<psf:PrintCapabilities xmlns:psf="http://schemas.microsoft.com/windows/2003/08/printing/printschemaframework" xmlns:psk="urn:k" xmlns:xsi="urn:i" xmlns:xsd="urn:x" xmlns:ns0000="urn:marca" version="1">
 <!-- a > b -->
 <psf:Feature name="psk:PageOutputQuality"><psf:Property name="psf:SelectionType"><psf:Value xsi:type="xsd:QName">psk:PickOne</psf:Value></psf:Property>
  <psf:Property name="psk:DisplayName"><psf:Value xsi:type="xsd:string">Qualit&#224; &amp; velocit&#xE0;</psf:Value></psf:Property>
  <psf:Option name="ns0000:Fast" constrained="psk:None"><psf:Property name="psk:DisplayName"><psf:Value xsi:type="xsd:string">Alta velocità</psf:Value></psf:Property></psf:Option>
  <psf:Option name="psk:High"/></psf:Feature>
 <psf:Feature name="psk:PageResolution">
  <psf:Option><psf:ScoredProperty name="psk:ResolutionX"><psf:Value xsi:type="xsd:integer">300</psf:Value></psf:ScoredProperty><psf:ScoredProperty name="psk:ResolutionY"><psf:Value xsi:type="xsd:integer">300</psf:Value></psf:ScoredProperty></psf:Option>
  <psf:Option><psf:ScoredProperty name="psk:ResolutionX"><psf:Value xsi:type="xsd:integer">300</psf:Value></psf:ScoredProperty><psf:ScoredProperty name="psk:ResolutionY"><psf:Value xsi:type="xsd:integer">600</psf:Value></psf:ScoredProperty></psf:Option></psf:Feature>
 <psf:Feature name="psk:PageMediaSize"><psf:Option name="psk:A"/><psf:Option name="psk:B"/></psf:Feature>
 <psf:Feature name="ns0000:Overcoat"><psf:Option name="ns0000:Glossy"/><psf:Option name="ns0000:FineMatte"/></psf:Feature>
 <psf:Feature name="ns0000:Only"><psf:Option name="ns0000:One"/></psf:Feature>
</psf:PrintCapabilities>"#;

    #[test]
    fn windows_driver_options() {
        let now = r#"<psf:PrintTicket xmlns:psf="a"><psf:Feature name="ns0000:Overcoat"><psf:Option name="ns0000:FineMatte"/></psf:Feature></psf:PrintTicket>"#;
        let l = from_capabilities(CAPS, Some(now));
        assert_eq!(l.iter().map(|o| (o.key.as_str(), o.kind)).collect::<Vec<_>>(), [("psk:PageOutputQuality", Kind::Quality), ("psk:PageResolution", Kind::Resolution), ("ns0000:Overcoat", Kind::Finish)]);
        assert_eq!(l[0].name, "Qualità & velocità");
        assert_eq!(l[0].choices[0], Choice { id: "ns0000:Fast".into(), name: "Alta velocità".into() });
        assert_eq!(l[1].choices[1].id, "300x600");
        assert_eq!((l[2].choices[1].name.as_str(), l[2].current.as_deref()), ("Fine Matte", Some("ns0000:FineMatte")));
        assert!(from_capabilities("<rotto", None).is_empty() && from_capabilities("", None).is_empty());
    }

    #[test]
    fn only_real_choices_reach_the_driver() {
        let pick = |l: &[(&str, &str)]| delta_ticket(CAPS, &l.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect());
        let t = pick(&[("psk:PageResolution", "300x600"), ("ns0000:Overcoat", "ns0000:Glossy"), ("psk:PageMediaSize", "psk:A"), ("altro", "x")]).unwrap();
        assert!(t.contains("<psf:Option name=\"ns0000:Glossy\">") && t.contains(">600<") && t.contains("xmlns:ns0000=\"urn:marca\""), "{t}");
        assert!(!t.contains("MediaSize") && !t.contains("altro"));
        assert!(Node::parse(&t).is_some());
        assert_eq!(pick(&[("ns0000:Overcoat", "\"/><x>")]), None);
    }

    #[test]
    fn cups_driver_options() {
        let l = from_lpoptions("PageSize/Media Size: *w288h432 w432h576\nLaminate/Overcoat Pattern: *Glossy Matte\nColorModel/Color Model: Gray *RGB\nCutter/2 Inch Cut: *Normal 2Inch\nGamma/Gamma: *None Custom.REAL\nStpQuality/Print Quality: *Standard High\n");
        assert_eq!(l.iter().map(|o| (o.key.as_str(), o.kind, o.current.as_deref().unwrap())).collect::<Vec<_>>(), [("Laminate", Kind::Finish, "Glossy"), ("ColorModel", Kind::Color, "RGB"), ("Cutter", Kind::Cut, "Normal"), ("StpQuality", Kind::Quality, "Standard")]);
    }
}
