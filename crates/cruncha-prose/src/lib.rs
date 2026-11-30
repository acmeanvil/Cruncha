// SPDX-License-Identifier: GPL-3.0-or-later

//! Prose cells. A prose cell's `source` is the ProseMirror JSON of one top-level editor block
//! (app/src/lib/editor/schema.ts): a paragraph, a heading, a bulleted or numbered list, a
//! block quote, a horizontal rule, a page break or an image. This crate reads that JSON into a [`Block`] tree (for
//! reports and the agents' text mirror), writes it back in exactly the form the editor writes
//! it (so a cell written here doesn't look edited when the editor opens it), and converts
//! Markdown both ways: agents propose prose as Markdown, the mirror shows it as Markdown,
//! pasted Markdown becomes cells, and templates (ADR-0014) are Markdown files.
//!
//! The tree is deliberately small: what the editor's schema can hold. Markdown it can't hold
//! degrades to text: an image becomes its alt text (except an image block, ADR-0031:
//! `![caption](cruncha-asset:<sha256>){…}` alone in a top-level paragraph), raw HTML its source (except `<sub>`,
//! `<sup>` and `<br>`), a heading inside a list or quote bold text, and a fenced code block
//! that isn't a cell (not at the top level, or not `calc`, `python`, `rust` or `tex`) a
//! paragraph in code type.

use std::collections::BTreeMap;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use serde_json::Value;

/// One top-level prose block, or a block inside a list item or a quote.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// Only at the top level (the editor allows headings nowhere else).
    Heading { level: u8, content: Vec<Inline> },
    Paragraph(Vec<Inline>),
    /// Each item is a paragraph followed by any other blocks.
    BulletList(Vec<Vec<Block>>),
    OrderedList { start: u64, items: Vec<Vec<Block>> },
    Quote(Vec<Block>),
    /// Only at the top level.
    Rule,
    /// A new page in reports (ADR-0028); only at the top level.
    PageBreak,
    /// An image (ADR-0031); at the top level or in an image row.
    Image(Box<Image>),
    /// Two or three images side by side (ADR-0031 §11, item 11); only at the top level. Each
    /// image's `width` is its share of the row.
    ImageRow(Vec<Image>),
}

/// An image block's attributes (ADR-0031 §1, §11), in the order the editor's schema declares
/// them, which is the order its JSON has. The pixels are an asset (`asset`, a SHA-256); every
/// edit is an attribute here, so editing never copies the image.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    /// SHA-256 of the original's bytes: its file in the container's `assets/`.
    pub asset: String,
    pub mime: String,
    /// The original's pixel size.
    pub px: [u32; 2],
    /// Quarter turns clockwise (0–3), applied first; then `flip` (a horizontal mirror).
    pub orient: u8,
    pub flip: bool,
    /// Free rotation in degrees, after `orient`; not built yet (§11), kept.
    pub angle: f64,
    /// `[x, y, w, h]` in pixels of the oriented, rotated image; `None`: all of it.
    pub crop: Option<[u32; 4]>,
    /// Printed width as a fraction of the text width (0.1–1).
    pub width: f64,
    /// Printed resolution; `None`: the document's.
    pub dpi: Option<u32>,
    pub caption: String,
    pub alt: String,
    /// The file name it was imported from (never a path).
    pub origin: String,
    /// The pixel size before an import reduction (§3).
    pub reduced: Option<[u32; 2]>,
    /// Annotations (§11), as JSON text; `[]`: none. Not interpreted yet, written back as read.
    pub overlay: String,
    /// Brightness/contrast (§11), as JSON text; `null`: none.
    pub adjust: String,
}

impl Default for Image {
    fn default() -> Self {
        Image {
            asset: String::new(),
            mime: String::new(),
            px: [0, 0],
            orient: 0,
            flip: false,
            angle: 0.0,
            crop: None,
            width: 1.0,
            dpi: None,
            caption: String::new(),
            alt: String::new(),
            origin: String::new(),
            reduced: None,
            overlay: "[]".into(),
            adjust: "null".into(),
        }
    }
}

/// An image row's children, as written.
#[derive(serde::Deserialize, Default)]
struct RawRow {
    #[serde(default)]
    content: Vec<Box<serde_json::value::RawValue>>,
}

/// An image block's `overlay` and `adjust`, exactly as written (other attributes are read
/// leniently from the parsed JSON, so one mistyped attribute never loses the image).
#[derive(serde::Deserialize, Default)]
struct RawParts {
    #[serde(default)]
    attrs: Option<RawAttrs>,
}

#[derive(serde::Deserialize, Default)]
struct RawAttrs {
    #[serde(default)]
    overlay: Option<Box<serde_json::value::RawValue>>,
    #[serde(default)]
    adjust: Option<Box<serde_json::value::RawValue>>,
}

impl Image {
    /// From the node's parsed JSON `v` and, when the source text is at hand, its raw parts.
    fn from_value(v: &Value, raw: Option<RawParts>) -> Image {
        let d = Image::default();
        let a = &v["attrs"];
        let s = |k: &str| a[k].as_str().unwrap_or_default().to_owned();
        let u = |x: &Value| x.as_u64().and_then(|n| u32::try_from(n).ok());
        let pair = |k: &str| match a[k].as_array().map(|v| v.iter().map(u).collect::<Option<Vec<_>>>()) {
            Some(Some(v)) if v.len() == 2 => Some([v[0], v[1]]),
            _ => None,
        };
        let crop = match a["crop"].as_array().map(|v| v.iter().map(u).collect::<Option<Vec<_>>>()) {
            Some(Some(v)) if v.len() == 4 => Some([v[0], v[1], v[2], v[3]]),
            _ => None,
        };
        let raw = raw.and_then(|r| r.attrs).unwrap_or_default();
        // Without the source text (an image inside another node), re-serialize: same content.
        let text = |r: Option<Box<serde_json::value::RawValue>>, k: &str, default: String| match r {
            Some(r) => r.get().to_owned(),
            None if !a[k].is_null() => a[k].to_string(),
            None => default,
        };
        Image {
            asset: s("asset"),
            mime: s("mime"),
            px: pair("px").unwrap_or(d.px),
            orient: a["orient"].as_i64().map_or(0, |o| o.rem_euclid(4) as u8),
            flip: a["flip"].as_bool().unwrap_or(false),
            angle: a["angle"].as_f64().filter(|x| x.is_finite()).unwrap_or(0.0),
            crop,
            width: a["width"].as_f64().filter(|w| w.is_finite()).map_or(d.width, |w| w.clamp(0.1, 1.0)),
            dpi: u(&a["dpi"]),
            caption: s("caption"),
            alt: s("alt"),
            origin: s("origin"),
            reduced: pair("reduced"),
            overlay: text(raw.overlay, "overlay", d.overlay),
            adjust: text(raw.adjust, "adjust", d.adjust),
        }
    }

    /// The attributes as the editor's `toJSON` writes them: every one, in schema order.
    fn attrs_json(&self) -> String {
        let arr = |v: &[u32]| format!("[{}]", v.iter().map(u32::to_string).collect::<Vec<_>>().join(","));
        let opt = |v: Option<String>| v.unwrap_or_else(|| "null".into());
        format!(
            "{{\"asset\":{},\"mime\":{},\"px\":{},\"orient\":{},\"flip\":{},\"angle\":{},\"crop\":{},\"width\":{},\"dpi\":{},\"caption\":{},\"alt\":{},\"origin\":{},\"reduced\":{},\"overlay\":{},\"adjust\":{}}}",
            q(&self.asset),
            q(&self.mime),
            arr(&self.px),
            self.orient,
            self.flip,
            js_number(self.angle),
            opt(self.crop.map(|c| arr(&c))),
            js_number(self.width),
            opt(self.dpi.map(|d| d.to_string())),
            q(&self.caption),
            q(&self.alt),
            q(&self.origin),
            opt(self.reduced.map(|r| arr(&r))),
            self.overlay,
            self.adjust,
        )
    }
}

/// A number as JavaScript's `JSON.stringify` writes it, for the values images use: integers
/// without a fraction (`0`, not `0.0`), others in shortest form (`0.75`).
fn js_number(x: f64) -> String {
    if !x.is_finite() {
        return "null".into();
    }
    if x.fract() == 0.0 && x.abs() < 1e15 {
        return format!("{}", x as i64);
    }
    format!("{x}")
}

/// The asset hashes a block uses (its images, at any depth), in order, without repeats. The
/// backend stores them as the cell's `assets` (ADR-0031), so they survive a prune.
pub fn assets(b: &Block) -> Vec<String> {
    fn walk(b: &Block, out: &mut Vec<String>) {
        match b {
            Block::Image(i) => {
                if !i.asset.is_empty() && !out.contains(&i.asset) {
                    out.push(i.asset.clone());
                }
            }
            Block::ImageRow(images) => {
                for i in images {
                    if !i.asset.is_empty() && !out.contains(&i.asset) {
                        out.push(i.asset.clone());
                    }
                }
            }
            Block::BulletList(items) | Block::OrderedList { items, .. } => items.iter().flatten().for_each(|b| walk(b, out)),
            Block::Quote(bs) => bs.iter().for_each(|b| walk(b, out)),
            Block::Heading { .. } | Block::Paragraph(_) | Block::Rule | Block::PageBreak => {}
        }
    }
    let mut out = Vec::new();
    walk(b, &mut out);
    out
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text { text: String, marks: Marks },
    Break,
}

/// The marks on a run of text. `link` is an `http`, `https` or `mailto` URL.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marks {
    pub strong: bool,
    pub em: bool,
    pub code: bool,
    pub sub: bool,
    pub sup: bool,
    pub link: Option<String>,
}

/// What a piece of Markdown becomes: prose blocks and the cells fenced in it.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Prose(Block),
    /// A fenced `python`, `rust` or `tex` block: a code cell of that kind.
    Code { lang: String, source: String, attrs: BTreeMap<String, String> },
    /// One line of a fenced `calc` block: a calc cell. A fence's attributes go with its first
    /// calc. In a group (several calcs in one fence), a line starting with `>` is the
    /// description of the calc after it.
    Calc { source: String, attrs: BTreeMap<String, String> },
}

/// A calc fence's statements: one per line, except that a data frame literal (` `` `… ` `` `)
/// keeps its lines (tab-separated rows) until it closes, and `function …` keeps its lines to
/// its matching `end`. A `>` line (a description) is returned as it is.
/// The statements of a `calc` fence, one per cell: lines, a function to its `end`, a data
/// frame literal to its closing backticks; `>` lines are descriptions.
pub fn calc_statements(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut open: Option<String> = None;
    let mut depth = 0usize;
    for raw in text.lines() {
        let line = raw.trim_end();
        if let Some(mut cur) = open.take() {
            cur.push('\n');
            cur.push_str(if depth > 0 { line } else { raw });
            let in_literal = cur.matches("``").count() % 2 == 1;
            if depth > 0 {
                let word = line.split_whitespace().next().unwrap_or("");
                match word {
                    "if" | "while" | "for" => depth += 1,
                    "end" => depth -= 1,
                    _ => {}
                }
            }
            if in_literal || depth > 0 {
                open = Some(cur);
            } else {
                out.push(cur);
            }
            continue;
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("function ") {
            depth = 1;
            open = Some(line.to_owned());
        } else if line.matches("``").count() % 2 == 1 {
            open = Some(line.to_owned());
        } else {
            out.push(line.to_owned());
        }
    }
    out.extend(open);
    out
}

/// A page break's Markdown line (ADR-0028), as pandoc and most Markdown-to-PDF tools read it.
pub const PAGE_BREAK: &str = "\\pagebreak";

/// A fence's info string: its language and `{key="value" key2=value2}` attributes
/// (```` ```calc {description="Radial depth"} ````, ADR-0014).
pub fn fence_info(info: &str) -> (String, BTreeMap<String, String>) {
    let info = info.trim();
    let (lang, rest) = match info.find(|c: char| c.is_whitespace() || c == '{') {
        Some(i) => (&info[..i], info[i..].trim()),
        None => (info, ""),
    };
    let mut attrs = BTreeMap::new();
    let body = rest.strip_prefix('{').and_then(|r| r.strip_suffix('}')).unwrap_or("");
    let mut chars = body.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace() || *c == ',').is_some() {}
        let key: String = std::iter::from_fn(|| chars.next_if(|c| !c.is_whitespace() && *c != '=')).collect();
        if key.is_empty() {
            break;
        }
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        if chars.next_if_eq(&'=').is_none() {
            attrs.insert(key, String::new());
            continue;
        }
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        let value: String = if chars.next_if_eq(&'"').is_some() {
            // A quote closes the value only before the end or the next `key=`: CommonMark has
            // already undone a hand-typed `\"` in the info string, so a bare quote inside the
            // value is the author's (`{description="the "B" exposure"}`).
            let mut v = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '"' if closes(chars.clone().collect::<String>().as_str()) => break,
                    '\\' => v.extend(chars.next()),
                    c => v.push(c),
                }
            }
            v
        } else {
            std::iter::from_fn(|| chars.next_if(|c| !c.is_whitespace() && *c != ',')).collect()
        };
        attrs.insert(key, value);
    }
    (lang.to_ascii_lowercase(), attrs)
}

/// Whether a quote followed by `rest` closes an attribute value: `rest` is empty, or the next
/// attribute (`, key=…`, ` key=…`, ` flag`) follows.
fn closes(rest: &str) -> bool {
    let r = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    if r.is_empty() {
        return true;
    }
    if r.len() == rest.len() {
        return false; // `"` directly followed by text: part of the value
    }
    let key: String = r.chars().take_while(|c| !c.is_whitespace() && *c != '=' && *c != '"').collect();
    !key.is_empty() && {
        let after = r[key.len()..].trim_start();
        after.is_empty() || after.starts_with('=') || r[key.len()..].starts_with(char::is_whitespace)
    }
}

/// A link target the editor and reports will follow: `http`, `https` or `mailto` only.
pub fn safe_href(href: &str) -> Option<String> {
    let h = href.trim();
    let lower = h.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:"))
        .then(|| h.to_owned())
}

// ---------------------------------------------------------------------------------------
// Stored JSON

/// A prose cell's source as a tree. Never fails: text that isn't JSON is a plain paragraph,
/// and node types this version doesn't know keep their text.
pub fn parse_json(source: &str) -> Block {
    match serde_json::from_str::<Value>(source) {
        // An image's overlay and adjustments keep their exact text.
        Ok(v) if v["type"] == "image" => Block::Image(Box::new(Image::from_value(&v, serde_json::from_str(source).ok()))),
        // A row's images keep their overlays' exact text too.
        Ok(v) if v["type"] == "image_row" => {
            let raw: Vec<Box<serde_json::value::RawValue>> = serde_json::from_str::<RawRow>(source).map(|r| r.content).unwrap_or_default();
            Block::ImageRow(
                children(&v)
                    .enumerate()
                    .filter(|(_, c)| c["type"] == "image")
                    .map(|(n, c)| Image::from_value(c, raw.get(n).and_then(|r| serde_json::from_str(r.get()).ok())))
                    .collect(),
            )
        }
        Ok(v) if v.is_object() => block_of(&v, true),
        _ => Block::Paragraph(plain(source)),
    }
}

fn plain(text: &str) -> Vec<Inline> {
    if text.is_empty() { vec![] } else { vec![Inline::Text { text: text.to_owned(), marks: Marks::default() }] }
}

fn children(v: &Value) -> impl Iterator<Item = &Value> {
    v["content"].as_array().into_iter().flatten()
}

fn block_of(v: &Value, top: bool) -> Block {
    match v["type"].as_str().unwrap_or_default() {
        "heading" if top => {
            let level = v["attrs"]["level"].as_u64().unwrap_or(1).clamp(1, 6) as u8;
            Block::Heading { level, content: inlines_of(v) }
        }
        "bullet_list" => Block::BulletList(children(v).map(item_of).collect()),
        "ordered_list" => Block::OrderedList {
            start: v["attrs"]["order"].as_u64().unwrap_or(1),
            items: children(v).map(item_of).collect(),
        },
        "blockquote" => Block::Quote(children(v).map(|c| block_of(c, false)).collect()),
        "horizontal_rule" if top => Block::Rule,
        "page_break" if top => Block::PageBreak,
        "image" if top => Block::Image(Box::new(Image::from_value(v, None))),
        "image_row" if top => Block::ImageRow(children(v).filter(|c| c["type"] == "image").map(|c| Image::from_value(c, None)).collect()),
        "paragraph" | "heading" => Block::Paragraph(inlines_of(v)),
        _ => Block::Paragraph(plain(&text_of(v))),
    }
}

fn item_of(v: &Value) -> Vec<Block> {
    children(v).map(|c| block_of(c, false)).collect()
}

fn text_of(v: &Value) -> String {
    match v["text"].as_str() {
        Some(t) => t.to_owned(),
        None => children(v).map(text_of).collect::<Vec<_>>().join(" "),
    }
}

fn inlines_of(v: &Value) -> Vec<Inline> {
    let mut out = Vec::new();
    for n in children(v) {
        match n["type"].as_str() {
            Some("text") => {
                let mut marks = Marks::default();
                for m in n["marks"].as_array().into_iter().flatten() {
                    match m["type"].as_str() {
                        Some("strong") => marks.strong = true,
                        Some("em") => marks.em = true,
                        Some("code") => marks.code = true,
                        Some("sub") => marks.sub = true,
                        Some("sup") => marks.sup = true,
                        Some("link") => marks.link = m["attrs"]["href"].as_str().and_then(safe_href),
                        _ => {}
                    }
                }
                push_text(&mut out, n["text"].as_str().unwrap_or_default(), &marks);
            }
            Some("hard_break") => out.push(Inline::Break),
            _ => {}
        }
    }
    out
}

/// Appends text, merged with the previous run when the marks agree (as ProseMirror does).
fn push_text(out: &mut Vec<Inline>, text: &str, marks: &Marks) {
    if text.is_empty() {
        return;
    }
    if let Some(Inline::Text { text: t, marks: m }) = out.last_mut()
        && m == marks
    {
        t.push_str(text);
        return;
    }
    out.push(Inline::Text { text: text.to_owned(), marks: marks.clone() });
}

/// The tree as the editor stores it: ProseMirror's `toJSON` with the cell attributes left out
/// (app/src/lib/editor/cells.ts `nodeToContent`), keys in its order, marks in schema order.
pub fn to_json(b: &Block) -> String {
    let mut s = String::new();
    write_block(&mut s, b);
    s
}

fn q(s: &str) -> String {
    serde_json::to_string(s).expect("a string serializes")
}

fn node(s: &mut String, ty: &str, attrs: Option<String>, content: impl FnOnce(&mut String) -> bool) {
    s.push_str(&format!("{{\"type\":{}", q(ty)));
    if let Some(a) = attrs {
        s.push_str(&format!(",\"attrs\":{a}"));
    }
    let start = s.len();
    s.push_str(",\"content\":[");
    if content(s) {
        s.push(']');
    } else {
        s.truncate(start);
    }
    s.push('}');
}

fn write_list(s: &mut String, items: &[Vec<Block>]) -> bool {
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        node(s, "list_item", None, |s| write_blocks(s, item));
    }
    !items.is_empty()
}

fn write_blocks(s: &mut String, blocks: &[Block]) -> bool {
    for (i, b) in blocks.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        write_block(s, b);
    }
    !blocks.is_empty()
}

fn write_block(s: &mut String, b: &Block) {
    match b {
        Block::Heading { level, content } => {
            node(s, "heading", Some(format!("{{\"level\":{level}}}")), |s| write_inlines(s, content))
        }
        Block::Paragraph(content) => node(s, "paragraph", None, |s| write_inlines(s, content)),
        Block::BulletList(items) => node(s, "bullet_list", None, |s| write_list(s, items)),
        Block::OrderedList { start, items } => {
            node(s, "ordered_list", Some(format!("{{\"order\":{start}}}")), |s| write_list(s, items))
        }
        Block::Quote(blocks) => node(s, "blockquote", None, |s| write_blocks(s, blocks)),
        Block::Rule => node(s, "horizontal_rule", None, |_| false),
        Block::PageBreak => node(s, "page_break", None, |_| false),
        Block::Image(i) => node(s, "image", Some(i.attrs_json()), |_| false),
        Block::ImageRow(images) => node(s, "image_row", None, |s| {
            for (n, i) in images.iter().enumerate() {
                if n > 0 {
                    s.push(',');
                }
                node(s, "image", Some(i.attrs_json()), |_| false);
            }
            !images.is_empty()
        }),
    }
}

fn write_inlines(s: &mut String, content: &[Inline]) -> bool {
    let mut first = true;
    for n in content {
        match n {
            Inline::Text { text, .. } if text.is_empty() => continue,
            _ if !first => s.push(','),
            _ => {}
        }
        first = false;
        match n {
            Inline::Break => s.push_str("{\"type\":\"hard_break\"}"),
            Inline::Text { text, marks } => {
                s.push_str("{\"type\":\"text\"");
                let mut ms = Vec::new();
                for (on, name) in [(marks.strong, "strong"), (marks.em, "em"), (marks.code, "code"), (marks.sub, "sub"), (marks.sup, "sup")] {
                    if on {
                        ms.push(format!("{{\"type\":\"{name}\"}}"));
                    }
                }
                if let Some(h) = &marks.link {
                    ms.push(format!("{{\"type\":\"link\",\"attrs\":{{\"href\":{}}}}}", q(h)));
                }
                if !ms.is_empty() {
                    s.push_str(&format!(",\"marks\":[{}]", ms.join(",")));
                }
                s.push_str(&format!(",\"text\":{}}}", q(text)));
            }
        }
    }
    !first
}

// ---------------------------------------------------------------------------------------
// Markdown in

enum Frame {
    Root,
    Quote(Vec<Block>),
    List { start: Option<u64>, items: Vec<Vec<Block>> },
    Item(Vec<Block>),
    /// `implicit`: the text of a tight list item, which has no paragraph events.
    Para { content: Vec<Inline>, implicit: bool },
    Heading { level: u8, content: Vec<Inline> },
    Code { lang: String, attrs: BTreeMap<String, String>, text: String },
    Html(String),
}

struct Builder {
    stack: Vec<Frame>,
    pieces: Vec<Piece>,
    strong: usize,
    em: usize,
    sub: bool,
    sup: bool,
    links: Vec<Option<String>>,
    /// Asset images (ADR-0031) in the paragraph being read.
    images: Vec<ImageCapture>,
}

/// An `![caption](cruncha-asset:…)` being read. It becomes an image block if it's the whole
/// of a top-level paragraph (apart from its `{…}` attributes); otherwise the paragraph keeps
/// its text, as for any other image.
struct ImageCapture {
    asset: String,
    caption: String,
    inside: bool,
    after: String,
    /// Text came before it in the paragraph.
    lead: bool,
}

impl Builder {
    fn marks(&self) -> Marks {
        Marks {
            strong: self.strong > 0,
            em: self.em > 0,
            code: false,
            sub: self.sub,
            sup: self.sup,
            link: self.links.last().cloned().flatten(),
        }
    }

    fn at_root(&self) -> bool {
        matches!(self.stack.last(), Some(Frame::Root))
    }

    fn close_implicit(&mut self) {
        if let Some(Frame::Para { implicit: true, .. }) = self.stack.last()
            && let Some(Frame::Para { content, .. }) = self.stack.pop()
        {
            self.push_block(Block::Paragraph(content));
        }
    }

    fn push_block(&mut self, b: Block) {
        self.close_implicit();
        match self.stack.last_mut() {
            Some(Frame::Root) | None => self.pieces.push(Piece::Prose(b)),
            Some(Frame::Quote(v)) | Some(Frame::Item(v)) => v.push(b),
            // Lists hold items only; anything else between items joins the last one.
            Some(Frame::List { items, .. }) => match items.last_mut() {
                Some(v) => v.push(b),
                None => items.push(vec![b]),
            },
            _ => {}
        }
    }

    fn inline(&mut self, n: Inline) {
        match self.stack.last_mut() {
            Some(Frame::Para { content, .. }) | Some(Frame::Heading { content, .. }) => match n {
                Inline::Text { text, marks } => push_text(content, &text, &marks),
                Inline::Break => content.push(Inline::Break),
            },
            Some(Frame::Code { text, .. }) | Some(Frame::Html(text)) => {
                if let Inline::Text { text: t, .. } = n {
                    text.push_str(&t);
                }
            }
            _ => {
                self.stack.push(Frame::Para { content: vec![], implicit: true });
                self.inline(n);
            }
        }
    }

    fn text(&mut self, t: &str) {
        if let Some(img) = self.images.last_mut() {
            if img.inside {
                img.caption.push_str(t);
                return;
            }
            img.after.push_str(t);
        }
        let marks = self.marks();
        self.inline(Inline::Text { text: t.to_owned(), marks });
    }

    fn event(&mut self, e: Event) {
        match e {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(t) | Event::Html(t) => self.text(&t),
            Event::Code(t) => {
                let mut marks = self.marks();
                marks.code = true;
                self.inline(Inline::Text { text: t.to_string(), marks });
            }
            Event::InlineMath(t) | Event::DisplayMath(t) => self.text(&t),
            Event::InlineHtml(t) => match t.trim().to_ascii_lowercase().replace(' ', "").as_str() {
                "<sub>" => self.sub = true,
                "</sub>" => self.sub = false,
                "<sup>" => self.sup = true,
                "</sup>" => self.sup = false,
                "<br>" | "<br/>" => self.inline(Inline::Break),
                _ => self.text(&t),
            },
            Event::SoftBreak => self.text(" "),
            Event::HardBreak => {
                if matches!(self.stack.last(), Some(Frame::Heading { .. })) {
                    self.text(" ");
                } else {
                    self.inline(Inline::Break);
                }
            }
            Event::Rule => {
                self.close_implicit();
                if self.at_root() {
                    self.push_block(Block::Rule);
                }
            }
            Event::TaskListMarker(done) => self.text(if done { "[x] " } else { "[ ] " }),
            Event::FootnoteReference(t) => self.text(&format!("[^{t}]")),
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph => {
                self.close_implicit();
                self.stack.push(Frame::Para { content: vec![], implicit: false });
            }
            Tag::Heading { level, .. } => {
                self.close_implicit();
                self.stack.push(Frame::Heading { level: level as u8, content: vec![] });
            }
            Tag::BlockQuote(_) => {
                self.close_implicit();
                self.stack.push(Frame::Quote(vec![]));
            }
            Tag::List(start) => {
                self.close_implicit();
                self.stack.push(Frame::List { start, items: vec![] });
            }
            Tag::Item => self.stack.push(Frame::Item(vec![])),
            Tag::CodeBlock(kind) => {
                self.close_implicit();
                let (lang, attrs) = match kind {
                    CodeBlockKind::Fenced(info) => fence_info(&info),
                    CodeBlockKind::Indented => (String::new(), BTreeMap::new()),
                };
                self.stack.push(Frame::Code { lang, attrs, text: String::new() });
            }
            Tag::HtmlBlock => {
                self.close_implicit();
                self.stack.push(Frame::Html(String::new()));
            }
            Tag::Emphasis => self.em += 1,
            Tag::Strong => self.strong += 1,
            Tag::Link { dest_url, .. } => self.links.push(safe_href(&dest_url)),
            Tag::Image { dest_url, .. } => {
                if let Some(asset) = dest_url.strip_prefix(ASSET_SCHEME)
                    && let Some(Frame::Para { content, implicit: false }) = self.stack.last()
                {
                    let lead = self.images.is_empty() && !content.is_empty();
                    self.images.push(ImageCapture { asset: asset.to_owned(), caption: String::new(), inside: true, after: String::new(), lead });
                }
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Image => {
                if let Some(img) = self.images.last_mut()
                    && img.inside
                {
                    // Kept as text too, in case the paragraph isn't an image block after all.
                    img.inside = false;
                    let (caption, marks) = (img.caption.clone(), self.marks());
                    self.inline(Inline::Text { text: caption, marks });
                }
            }
            TagEnd::Paragraph => {
                let images = std::mem::take(&mut self.images);
                if let Some(Frame::Para { content, .. }) = self.stack.pop() {
                    // A paragraph of nothing but one image is an image block; of two or three,
                    // an image row (each image's `{…}` may follow it).
                    if self.at_root()
                        && (1..=3).contains(&images.len())
                        && !images[0].lead
                        && let Some(mut blocks) = images.iter().map(|i| image_from_markdown(&i.asset, &i.caption, &i.after)).collect::<Option<Vec<_>>>()
                    {
                        self.push_block(if blocks.len() == 1 { Block::Image(Box::new(blocks.remove(0))) } else { Block::ImageRow(blocks) });
                        return;
                    }
                    // A line holding only `\pagebreak` is a page break (ADR-0028).
                    let page = self.at_root()
                        && matches!(content.as_slice(), [Inline::Text { text, marks }] if text.trim() == PAGE_BREAK && *marks == Marks::default());
                    self.push_block(if page { Block::PageBreak } else { Block::Paragraph(content) });
                }
            }
            TagEnd::Heading(_) => {
                if let Some(Frame::Heading { level, content }) = self.stack.pop() {
                    if self.at_root() {
                        self.push_block(Block::Heading { level, content });
                    } else {
                        let bold = content
                            .into_iter()
                            .map(|n| match n {
                                Inline::Text { text, mut marks } => {
                                    marks.strong = true;
                                    Inline::Text { text, marks }
                                }
                                b => b,
                            })
                            .collect();
                        self.push_block(Block::Paragraph(bold));
                    }
                }
            }
            TagEnd::BlockQuote(_) => {
                self.close_implicit();
                if let Some(Frame::Quote(v)) = self.stack.pop() {
                    self.push_block(Block::Quote(if v.is_empty() { vec![Block::Paragraph(vec![])] } else { v }));
                }
            }
            TagEnd::List(_) => {
                self.close_implicit();
                if let Some(Frame::List { start, items }) = self.stack.pop() {
                    self.push_block(match start {
                        Some(start) => Block::OrderedList { start, items },
                        None => Block::BulletList(items),
                    });
                }
            }
            TagEnd::Item => {
                self.close_implicit();
                if let Some(Frame::Item(mut v)) = self.stack.pop() {
                    // A list item starts with a paragraph (the editor's schema).
                    if !matches!(v.first(), Some(Block::Paragraph(_))) {
                        v.insert(0, Block::Paragraph(vec![]));
                    }
                    if let Some(Frame::List { items, .. }) = self.stack.last_mut() {
                        items.push(v);
                    }
                }
            }
            TagEnd::CodeBlock => {
                if let Some(Frame::Code { lang, attrs, text }) = self.stack.pop() {
                    let text = text.strip_suffix('\n').unwrap_or(&text).to_owned();
                    let lang = match lang.as_str() {
                        "py" => "python",
                        "rs" => "rust",
                        l => l,
                    };
                    match lang {
                        "python" | "rust" | "tex" if self.at_root() => {
                            self.pieces.push(Piece::Code { lang: lang.to_owned(), source: text, attrs })
                        }
                        "calc" if self.at_root() => {
                            let mut attrs = Some(attrs);
                            let mut description: Option<String> = None;
                            for source in calc_statements(&text) {
                                if let Some(d) = source.strip_prefix('>') {
                                    description = Some(d.trim().to_owned());
                                    continue;
                                }
                                let mut attrs = attrs.take().unwrap_or_default();
                                if let Some(d) = description.take() {
                                    attrs.insert("description".to_owned(), d);
                                }
                                self.pieces.push(Piece::Calc { source, attrs });
                            }
                        }
                        _ => {
                            let marks = Marks { code: true, ..Marks::default() };
                            let block = Block::Paragraph(lines(&text, &marks));
                            self.push_block(block);
                        }
                    }
                }
            }
            TagEnd::HtmlBlock => {
                if let Some(Frame::Html(text)) = self.stack.pop() {
                    let text = text.trim();
                    if !text.is_empty() {
                        self.push_block(Block::Paragraph(lines(text, &Marks::default())));
                    }
                }
            }
            TagEnd::Emphasis => self.em = self.em.saturating_sub(1),
            TagEnd::Strong => self.strong = self.strong.saturating_sub(1),
            TagEnd::Link => {
                self.links.pop();
            }
            _ => {}
        }
    }
}

/// Lines of text as runs separated by hard breaks.
fn lines(text: &str, marks: &Marks) -> Vec<Inline> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if i > 0 {
            out.push(Inline::Break);
        }
        push_text(&mut out, line, marks);
    }
    out
}

/// Markdown (CommonMark: a single line break is a space) as prose blocks and fenced cells.
pub fn from_markdown(md: &str) -> Vec<Piece> {
    let mut b = Builder { stack: vec![Frame::Root], pieces: vec![], strong: 0, em: 0, sub: false, sup: false, links: vec![], images: vec![] };
    for e in Parser::new_ext(md, Options::empty()) {
        b.event(e);
    }
    b.close_implicit();
    b.pieces
}

// ---------------------------------------------------------------------------------------
// Markdown out

/// A block as Markdown that [`from_markdown`] reads back as the same block.
pub fn to_markdown(b: &Block) -> String {
    match b {
        Block::Heading { level, content } => {
            let text: Vec<Inline> = content
                .iter()
                .map(|n| match n {
                    Inline::Break => Inline::Text { text: " ".into(), marks: Marks::default() },
                    t => t.clone(),
                })
                .collect();
            format!("{} {}", "#".repeat(*level as usize), inline_markdown(&text))
        }
        Block::Paragraph(content) => paragraph_markdown(content),
        Block::BulletList(items) => list_markdown(items, |_| "- ".to_owned()),
        Block::OrderedList { start, items } => list_markdown(items, |i| format!("{}. ", start + i as u64)),
        Block::Quote(blocks) => blocks_markdown(blocks)
            .lines()
            .map(|l| if l.is_empty() { ">".to_owned() } else { format!("> {l}") })
            .collect::<Vec<_>>()
            .join("\n"),
        Block::Rule => "---".to_owned(),
        Block::PageBreak => PAGE_BREAK.to_owned(),
        Block::Image(i) => image_markdown(i),
        // One line: the images side by side.
        Block::ImageRow(images) => images.iter().map(image_markdown).collect::<Vec<_>>().join(" "),
    }
}

/// The URL scheme of an image's asset in Markdown: `![caption](cruncha-asset:<sha256>)`.
pub const ASSET_SCHEME: &str = "cruncha-asset:";

/// `![caption](cruncha-asset:<hash>){mime=… px=WxH …}`: pandoc's attribute syntax, with the
/// attributes that differ from their defaults (and `mime` and `px`, which layout needs).
fn image_markdown(i: &Image) -> String {
    let d = Image::default();
    let mut attrs: Vec<(&str, String)> = vec![("mime", i.mime.clone()), ("px", format!("{}x{}", i.px[0], i.px[1]))];
    if i.orient != 0 {
        attrs.push(("orient", i.orient.to_string()));
    }
    if i.flip {
        attrs.push(("flip", String::new()));
    }
    if i.angle != 0.0 {
        attrs.push(("angle", js_number(i.angle)));
    }
    if let Some(c) = i.crop {
        attrs.push(("crop", format!("{},{},{},{}", c[0], c[1], c[2], c[3])));
    }
    if i.width != d.width {
        attrs.push(("width", format!("{}%", js_number((i.width * 1e4).round() / 100.0))));
    }
    if let Some(dpi) = i.dpi {
        attrs.push(("dpi", dpi.to_string()));
    }
    for (k, v, def) in [("alt", &i.alt, &d.alt), ("origin", &i.origin, &d.origin), ("overlay", &i.overlay, &d.overlay), ("adjust", &i.adjust, &d.adjust)] {
        if v != def {
            attrs.push((k, v.clone()));
        }
    }
    if let Some(r) = i.reduced {
        attrs.push(("reduced", format!("{}x{}", r[0], r[1])));
    }
    let attrs: Vec<String> = attrs
        .into_iter()
        .map(|(k, v)| {
            if v.is_empty() && k == "flip" {
                k.to_owned()
            } else if v.is_empty() || v.contains(|c: char| c.is_whitespace() || ",\"\\{}=".contains(c)) {
                format!("{k}=\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))
            } else {
                format!("{k}={v}")
            }
        })
        .collect();
    let caption = i.caption.replace(['\n', '\r'], " ");
    format!("![{}]({ASSET_SCHEME}{}){}", escape(&caption), i.asset, escape(&format!("{{{}}}", attrs.join(" "))))
}

/// An image block from its Markdown parts: the asset, the caption (the image's text) and the
/// `{…}` that follows it (empty, or attributes as [`image_markdown`] writes them).
fn image_from_markdown(asset: &str, caption: &str, after: &str) -> Option<Image> {
    let after = after.trim();
    if !after.is_empty() && !(after.starts_with('{') && after.ends_with('}')) {
        return None;
    }
    let (_, a) = fence_info(&format!("x {after}"));
    let d = Image::default();
    let dims = |k: &str| {
        a.get(k).and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some([w.trim().parse().ok()?, h.trim().parse().ok()?])
        })
    };
    let json = |k: &str, def: &str| {
        a.get(k)
            .filter(|v| serde_json::from_str::<Value>(v).is_ok())
            .cloned()
            .unwrap_or_else(|| def.to_owned())
    };
    let crop = a.get("crop").and_then(|v| {
        let n: Vec<u32> = v.split(',').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
        (n.len() == 4).then(|| [n[0], n[1], n[2], n[3]])
    });
    let width = a.get("width").and_then(|v| match v.strip_suffix('%') {
        Some(p) => p.trim().parse::<f64>().ok().map(|p| p / 100.0),
        None => v.parse::<f64>().ok(),
    });
    Some(Image {
        asset: asset.to_owned(),
        mime: a.get("mime").cloned().unwrap_or_default(),
        px: dims("px").unwrap_or(d.px),
        orient: a.get("orient").and_then(|o| o.parse::<i64>().ok()).map_or(0, |o| o.rem_euclid(4) as u8),
        flip: a.get("flip").is_some_and(|v| v.is_empty() || v == "true"),
        angle: a.get("angle").and_then(|v| v.parse::<f64>().ok()).filter(|x| x.is_finite()).unwrap_or(0.0),
        crop,
        width: width.filter(|w| w.is_finite()).map_or(d.width, |w| w.clamp(0.1, 1.0)),
        dpi: a.get("dpi").and_then(|v| v.parse().ok()),
        caption: caption.trim().to_owned(),
        alt: a.get("alt").cloned().unwrap_or_default(),
        origin: a.get("origin").cloned().unwrap_or_default(),
        reduced: dims("reduced"),
        overlay: json("overlay", &d.overlay),
        adjust: json("adjust", &d.adjust),
    })
}

fn blocks_markdown(blocks: &[Block]) -> String {
    blocks.iter().map(to_markdown).collect::<Vec<_>>().join("\n\n")
}

fn list_markdown(items: &[Vec<Block>], marker: impl Fn(usize) -> String) -> String {
    let tight = items.iter().all(|i| i.len() <= 1);
    let out: Vec<String> = items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let m = marker(i);
            let pad = " ".repeat(m.len());
            let body = blocks_markdown(item);
            let mut s = String::new();
            for (j, line) in body.split('\n').enumerate() {
                if j == 0 {
                    s.push_str(&m);
                } else {
                    s.push('\n');
                    if !line.is_empty() {
                        s.push_str(&pad);
                    }
                }
                s.push_str(line);
            }
            s.trim_end().to_owned()
        })
        .collect();
    out.join(if tight { "\n" } else { "\n\n" })
}

fn paragraph_markdown(content: &[Inline]) -> String {
    let text = inline_markdown(content);
    // A line that would start a block (`# `, `- `, `1. `, `> `, a rule or an underline) is
    // escaped so it stays text.
    text.split('\n')
        .map(|line| {
            let t = line.trim_start();
            let lead = &line[..line.len() - t.len()];
            let bytes = t.as_bytes();
            let digits = bytes.iter().take_while(|c| c.is_ascii_digit()).count();
            let starts_block = (t.starts_with('#') && t.trim_start_matches('#').chars().next().is_none_or(char::is_whitespace))
                || t.starts_with('>')
                || ((t.starts_with("- ") || t.starts_with("+ ")) || t == "-" || t == "+")
                || (!t.is_empty() && t.chars().all(|c| c == '-' || c == '=' || c == ' '));
            if starts_block {
                format!("{lead}\\{t}")
            } else if digits > 0 && digits <= 9 && matches!(bytes.get(digits), Some(b'.') | Some(b')'))
                && bytes.get(digits + 1).is_none_or(|c| *c == b' ')
            {
                format!("{lead}{}\\{}", &t[..digits], &t[digits..])
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn escape(text: &str) -> String {
    let mut s = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '*' | '_' | '`' | '[' | ']' | '<' | '&') {
            s.push('\\');
        }
        s.push(c);
    }
    s
}

fn code_span(text: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in text.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat(longest + 1);
    let pad = if text.starts_with('`') || text.ends_with('`') || (text.starts_with(' ') && text.ends_with(' ') && !text.trim().is_empty()) {
        " "
    } else {
        ""
    };
    format!("{fence}{pad}{text}{pad}{fence}")
}

#[derive(Clone, PartialEq)]
enum Open {
    Link(String),
    Strong,
    Em,
    Sub,
    Sup,
}

fn opener(m: &Open) -> String {
    match m {
        Open::Link(_) => "[".into(),
        Open::Strong => "**".into(),
        Open::Em => "*".into(),
        Open::Sub => "<sub>".into(),
        Open::Sup => "<sup>".into(),
    }
}

fn closer(m: &Open) -> String {
    match m {
        Open::Link(h) => format!("]({})", h.replace(' ', "%20").replace('(', "%28").replace(')', "%29")),
        Open::Strong => "**".into(),
        Open::Em => "*".into(),
        Open::Sub => "</sub>".into(),
        Open::Sup => "</sup>".into(),
    }
}

fn wanted(m: &Marks) -> Vec<Open> {
    let mut v = Vec::new();
    if let Some(h) = &m.link {
        v.push(Open::Link(h.clone()));
    }
    if m.strong {
        v.push(Open::Strong);
    }
    if m.em {
        v.push(Open::Em);
    }
    if m.sub {
        v.push(Open::Sub);
    }
    if m.sup {
        v.push(Open::Sup);
    }
    v
}

/// Closes marks, keeping trailing whitespace outside the delimiters (CommonMark won't close
/// emphasis after a space).
fn close_to(out: &mut String, open: &mut Vec<Open>, keep: usize) {
    if open.len() <= keep {
        return;
    }
    let trimmed = out.trim_end_matches([' ', '\t']).len();
    let ws = out[trimmed..].to_owned();
    out.truncate(trimmed);
    while open.len() > keep {
        let m = open.pop().expect("non-empty");
        out.push_str(&closer(&m));
    }
    out.push_str(&ws);
}

fn inline_markdown(content: &[Inline]) -> String {
    let mut out = String::new();
    let mut open: Vec<Open> = Vec::new();
    for n in content {
        match n {
            Inline::Break => {
                close_to(&mut out, &mut open, 0);
                out.push_str("\\\n");
            }
            Inline::Text { text, marks } => {
                let want = wanted(marks);
                let keep = open.iter().zip(&want).take_while(|(a, b)| a == b).count();
                close_to(&mut out, &mut open, keep);
                let body = if marks.code { code_span(text) } else { escape(text) };
                // Leading whitespace goes before the new openers.
                let (lead, body) = if want.len() > open.len() {
                    let t = body.trim_start_matches([' ', '\t']);
                    (body[..body.len() - t.len()].to_owned(), t.to_owned())
                } else {
                    (String::new(), body)
                };
                out.push_str(&lead);
                for m in &want[open.len()..] {
                    out.push_str(&opener(m));
                }
                open = want;
                out.push_str(&body);
            }
        }
    }
    close_to(&mut out, &mut open, 0);
    out
}

/// The block's text without marks (for the outline and search).
pub fn plain_text(b: &Block) -> String {
    let inl = |c: &[Inline]| {
        c.iter()
            .map(|n| match n {
                Inline::Text { text, .. } => text.as_str(),
                Inline::Break => "\n",
            })
            .collect::<String>()
    };
    match b {
        Block::Heading { content, .. } | Block::Paragraph(content) => inl(content),
        Block::BulletList(items) | Block::OrderedList { items, .. } => {
            items.iter().map(|i| i.iter().map(plain_text).collect::<Vec<_>>().join("\n")).collect::<Vec<_>>().join("\n")
        }
        Block::Quote(bs) => bs.iter().map(plain_text).collect::<Vec<_>>().join("\n"),
        Block::Rule | Block::PageBreak => String::new(),
        Block::Image(i) => i.caption.clone(),
        Block::ImageRow(images) => images.iter().map(|i| i.caption.as_str()).filter(|c| !c.is_empty()).collect::<Vec<_>>().join(" · "),
    }
}
