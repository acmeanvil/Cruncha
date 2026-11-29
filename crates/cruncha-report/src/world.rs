// SPDX-License-Identifier: GPL-3.0-or-later

//! A Typst `World` that holds everything in memory: the template, the report as JSON, and its
//! images. There is no file system, network or package access, so evaluating a report's
//! content can't reach anything outside it. "Today" is the version's commit date, so the same
//! version always gives the same PDF.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Coverage, Font, FontBook, FontInfo};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_kit::fonts::FontStore;

/// The report's own fonts (SIL OFL 1.1, `fonts/LICENSE-Inter-OFL.txt`): Inter in four styles.
/// The default house style uses them, so the same version prints the same on any computer.
pub const BUNDLED_FONTS: [&[u8]; 4] = [
    include_bytes!("../fonts/Inter-Regular.ttf"),
    include_bytes!("../fonts/Inter-Italic.ttf"),
    include_bytes!("../fonts/Inter-Bold.ttf"),
    include_bytes!("../fonts/Inter-BoldItalic.ttf"),
];

/// Fonts for scripts the base fonts (Inter and Typst's) lack (ADR-0041; SIL OFL 1.1, each with
/// its `fonts/LICENSE-*-OFL.txt`, pinned in `fonts/SHA256SUMS`): Noto Sans Thai, regular and
/// bold, and the monochrome Noto Emoji (variable weight). They are only ever a fallback: the
/// report's book lists them as covering just the characters no base font has, so text the base
/// fonts can set is set exactly as before.
pub const SCRIPT_FONTS: [&[u8]; 3] = [
    include_bytes!("../fonts/NotoSansThai-Regular.ttf"),
    include_bytes!("../fonts/NotoSansThai-Bold.ttf"),
    include_bytes!("../fonts/NotoEmoji-wght.ttf"),
];

/// A set of code points (a bit per code point).
#[derive(Clone)]
struct CharSet(Vec<u64>);

impl CharSet {
    fn new() -> Self {
        CharSet(vec![0; 0x11_0000 / 64])
    }
    fn contains(&self, c: u32) -> bool {
        self.0.get(c as usize / 64).is_some_and(|w| w & (1 << (c % 64)) != 0)
    }
    fn insert(&mut self, c: u32) {
        if let Some(w) = self.0.get_mut(c as usize / 64) {
            *w |= 1 << (c % 64);
        }
    }
}

/// `info` as a fallback: covering only what `taken` doesn't.
fn fallback_info(info: &FontInfo, taken: &CharSet) -> FontInfo {
    let mut info = info.clone();
    info.coverage = Coverage::from_vec(info.coverage.iter().filter(|&c| !taken.contains(c)).collect());
    info
}

/// Every font a report may use: the bundled ones first (so they win over a system copy of the
/// same family), then Typst's (math, code), then the script fallbacks, then the system's.
/// Scanned once per process.
pub(crate) struct Fonts {
    store: FontStore,
    /// How many of `store`'s fonts are built in (bundled, Typst's, script fallbacks): every
    /// report has them.
    own: usize,
    /// Each font's family, lowercase, by index in `store`.
    families: Vec<String>,
    /// What the built-in fonts cover, script fallbacks included: what a font from a file
    /// ([`ExtraFonts`]) is never used for.
    covered: CharSet,
}

impl Fonts {
    pub(crate) fn families(&self) -> usize {
        let mut f = self.families.clone();
        f.sort();
        f.dedup();
        f.len()
    }
}

pub(crate) fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut store = FontStore::new();
        let mut families = Vec::new();
        let mut own: Vec<_> = BUNDLED_FONTS
            .iter()
            .flat_map(|data| {
                Font::iter(Bytes::new(*data)).map(|font| {
                    let info = font.info().clone();
                    (font, info)
                })
            })
            .chain(typst_kit::fonts::embedded())
            .collect();
        let mut covered = CharSet::new();
        for (_, info) in &own {
            info.coverage.iter().for_each(|c| covered.insert(c));
        }
        // Each script font covers only what the base fonts lack.
        let base = covered.clone();
        for data in SCRIPT_FONTS {
            for font in Font::iter(Bytes::new(data)) {
                let info = fallback_info(font.info(), &base);
                info.coverage.iter().for_each(|c| covered.insert(c));
                own.push((font, info));
            }
        }
        let n = own.len();
        families.extend(own.iter().map(|(_, i)| i.family.to_lowercase()));
        store.extend(own);
        let system: Vec<_> = typst_kit::fonts::system().collect();
        families.extend(system.iter().map(|(_, i)| i.family.to_lowercase()));
        store.extend(system);
        Fonts { store, own: n, families, covered }
    })
}

/// Fonts a report may use besides the built-in ones, loaded from files (ADR-0041: the Noto Sans
/// CJK collections the app downloads when a report needs them). Like the script fonts they are
/// only a fallback: the faces of the family `fallback` cover the characters no built-in font
/// has, and the files' other faces cover nothing unless a house style names their family (Han
/// unification: a house style naming `Noto Sans CJK JP` sets Han characters in Japanese forms).
#[derive(Clone, Default)]
pub struct ExtraFonts(Arc<Vec<(Font, FontInfo)>>);

impl std::fmt::Debug for ExtraFonts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtraFonts").field("faces", &self.0.len()).field("families", &self.families()).finish()
    }
}

impl ExtraFonts {
    /// No extra fonts.
    pub fn none() -> Self {
        Self::default()
    }

    /// Every face in `files` (fonts or collections); bytes that aren't a font add nothing.
    pub fn from_data(files: Vec<Vec<u8>>, fallback: &str) -> Self {
        let taken = &fonts().covered;
        let mut out = Vec::new();
        for data in files {
            for font in Font::iter(Bytes::new(data)) {
                let mut info = fallback_info(font.info(), taken);
                if !info.family.eq_ignore_ascii_case(fallback) {
                    info.coverage = Coverage::from_vec(Vec::new());
                }
                out.push((font, info));
            }
        }
        ExtraFonts(Arc::new(out))
    }

    /// The faces' families, in file order, without repeats.
    pub fn families(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (_, i) in self.0.iter() {
            if !out.contains(&i.family) {
                out.push(i.family.clone());
            }
        }
        out
    }

    /// Is `c` set with one of these fonts (no built-in font has it)?
    pub fn covers(&self, c: char) -> bool {
        self.0.iter().any(|(_, i)| i.coverage.contains(u32::from(c)))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Where a font of a report's book comes from.
#[derive(Clone, Copy)]
enum Slot {
    Store(usize),
    Extra(usize),
}

/// The fonts one report sees (REP-3): the built-in ones, the extra ones, and the system's only
/// in the families its house style names. A glyph the built-in fonts lack can't silently come
/// from whatever this computer has installed, so the default style prints the same everywhere.
struct ReportFonts {
    book: LazyHash<FontBook>,
    /// Index in this book → a font in [`fonts`] or in `extra`.
    index: Vec<Slot>,
    extra: ExtraFonts,
}

impl ReportFonts {
    fn new(named: &[String], extra: &ExtraFonts) -> Self {
        let all = fonts();
        let named: Vec<String> = named.iter().map(|n| n.to_lowercase()).collect();
        // Built-in, then the extra fonts, then the named system families.
        let mut index: Vec<Slot> = (0..all.own).map(Slot::Store).collect();
        index.extend((0..extra.0.len()).map(Slot::Extra));
        index.extend((all.own..all.families.len()).filter(|&i| named.contains(&all.families[i])).map(Slot::Store));
        let infos: Vec<FontInfo> = index
            .iter()
            .filter_map(|s| match *s {
                Slot::Store(i) => all.store.book().info(i).cloned(),
                Slot::Extra(i) => Some(extra.0[i].1.clone()),
            })
            .collect();
        ReportFonts { book: LazyHash::new(FontBook::from_infos(infos)), index, extra: extra.clone() }
    }

    fn font(&self, index: usize) -> Option<Font> {
        match *self.index.get(index)? {
            Slot::Store(i) => fonts().store.font(i),
            Slot::Extra(i) => Some(self.extra.0.get(i)?.0.clone()),
        }
    }
}

fn library() -> &'static LazyHash<Library> {
    static LIB: OnceLock<LazyHash<Library>> = OnceLock::new();
    LIB.get_or_init(|| LazyHash::new(Library::default()))
}

/// The id of a file at `path` in the report's (only) root.
fn file_id(path: &str) -> FileId {
    let vpath = VirtualPath::new(path).unwrap_or_else(|_| VirtualPath::new("/invalid").unwrap());
    RootedPath::new(VirtualRoot::Project, vpath).intern()
}

fn not_found(id: FileId) -> FileError {
    FileError::NotFound(id.vpath().get_without_slash().into())
}

pub(crate) struct ReportWorld {
    fonts: ReportFonts,
    main: FileId,
    sources: HashMap<FileId, Source>,
    files: HashMap<FileId, Bytes>,
    today: Option<Datetime>,
}

impl ReportWorld {
    /// `main` is the template; `files` are served at their paths (`/report.json`, `/img/1.png`);
    /// `families` are the system font families it may use besides the built-in ones; `extra`
    /// are fonts loaded from files (ADR-0041).
    pub(crate) fn new(main: &str, files: Vec<(String, Vec<u8>)>, today: Option<(i32, u8, u8)>, families: &[String], extra: &ExtraFonts) -> Self {
        let id = file_id("/main.typ");
        let mut sources = HashMap::new();
        sources.insert(id, Source::new(id, main.to_owned()));
        let files = files
            .into_iter()
            .map(|(path, bytes)| (file_id(&path), Bytes::new(bytes)))
            .collect();
        ReportWorld {
            fonts: ReportFonts::new(families, extra),
            main: id,
            sources,
            files,
            today: today.and_then(|(y, m, d)| Datetime::from_ymd(y, m, d)),
        }
    }
}

impl World for ReportWorld {
    fn library(&self) -> &LazyHash<Library> {
        library()
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.fonts.book
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        self.sources
            .get(&id)
            .cloned()
            .ok_or_else(|| not_found(id))
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if let Some(b) = self.files.get(&id) {
            return Ok(b.clone());
        }
        if let Some(s) = self.sources.get(&id) {
            return Ok(Bytes::from_string(s.text().to_owned()));
        }
        Err(not_found(id))
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        self.today
    }
}
