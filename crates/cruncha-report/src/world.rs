// SPDX-License-Identifier: GPL-3.0-or-later

//! A Typst `World` that holds everything in memory: the template, the report as JSON, and its
//! images. There is no file system, network or package access, so evaluating a report's
//! content can't reach anything outside it. "Today" is the version's commit date, so the same
//! version always gives the same PDF.

use std::collections::HashMap;
use std::sync::OnceLock;

use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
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

/// Every font a report may use: the bundled ones first (so they win over a system copy of the
/// same family), then Typst's (math, code), then the system's. Scanned once per process.
pub(crate) struct Fonts {
    store: FontStore,
    /// How many of `store`'s fonts are built in (bundled and Typst's): every report has them.
    own: usize,
    /// Each font's family, lowercase, by index in `store`.
    families: Vec<String>,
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
        let bundled: Vec<_> = BUNDLED_FONTS
            .iter()
            .flat_map(|data| {
                Font::iter(Bytes::new(*data)).map(|font| {
                    let info = font.info().clone();
                    (font, info)
                })
            })
            .chain(typst_kit::fonts::embedded())
            .collect();
        let own = bundled.len();
        families.extend(bundled.iter().map(|(_, i)| i.family.to_lowercase()));
        store.extend(bundled);
        let system: Vec<_> = typst_kit::fonts::system().collect();
        families.extend(system.iter().map(|(_, i)| i.family.to_lowercase()));
        store.extend(system);
        Fonts { store, own, families }
    })
}

/// The fonts one report sees (REP-3): the built-in ones, and the system's only in the families
/// its house style names. A glyph the built-in fonts lack can't silently come from whatever
/// this computer has installed, so the default style prints the same everywhere.
struct ReportFonts {
    book: LazyHash<FontBook>,
    /// Index in this book → index in [`fonts`].
    index: Vec<usize>,
}

impl ReportFonts {
    fn new(named: &[String]) -> Self {
        let all = fonts();
        let named: Vec<String> = named.iter().map(|n| n.to_lowercase()).collect();
        let index: Vec<usize> = (0..all.families.len())
            .filter(|&i| i < all.own || named.contains(&all.families[i]))
            .collect();
        let infos = index.iter().filter_map(|&i| all.store.book().info(i).cloned());
        ReportFonts { book: LazyHash::new(FontBook::from_infos(infos)), index }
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
    /// `families` are the system font families it may use besides the built-in ones.
    pub(crate) fn new(main: &str, files: Vec<(String, Vec<u8>)>, today: Option<(i32, u8, u8)>, families: &[String]) -> Self {
        let id = file_id("/main.typ");
        let mut sources = HashMap::new();
        sources.insert(id, Source::new(id, main.to_owned()));
        let files = files
            .into_iter()
            .map(|(path, bytes)| (file_id(&path), Bytes::new(bytes)))
            .collect();
        ReportWorld {
            fonts: ReportFonts::new(families),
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
        fonts().store.font(*self.fonts.index.get(index)?)
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        self.today
    }
}
