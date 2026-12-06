// SPDX-License-Identifier: GPL-3.0-or-later
//! Materials libraries (ADR-0051): the built-in library bundled with the app, and the libraries
//! in `<app data>/materials/` (the one `scripts/gen-materials.py` builds from Lacewing's data,
//! and any the user adds). Each is read when asked for and kept while its file is unchanged.
//! A material's picks, or its whole record, become a `TemplateDetail` whose cells go through
//! the template insert path (ADR-0014 §3: names checked, renames, Imported provenance).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use cruncha_templates::materials::{self, Library};
use serde::Serialize;

use crate::library::{TemplateDetail, TemplateSummary, cell_view};

type Result<T> = std::result::Result<T, String>;

/// The file name a library has.
pub const SUFFIX: &str = ".cruncha-materials.json";

/// A library read, with its file's modification time when read.
type Cached = (Option<SystemTime>, Arc<Library>);

/// Where the libraries are, and those read so far.
#[derive(Debug, Default)]
pub struct Materials {
    pub builtin: PathBuf,
    pub dir: PathBuf,
    cache: Mutex<BTreeMap<PathBuf, Cached>>,
}

/// A library as the Materials tab lists it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryView {
    /// `builtin`, or `user:<file name>`.
    pub key: String,
    pub title: String,
    pub version: String,
    pub notes: String,
    /// In `<app data>/materials/`: built on or added to this computer.
    pub on_this_computer: bool,
    pub materials: Vec<MaterialSummary>,
    /// Why the file doesn't read (the list is then empty).
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialSummary {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub group: String,
    pub specification: String,
    pub properties: usize,
    pub curves: usize,
}

/// A material's page: everything it can insert, each with its pick key (`p0`, `c1`, …).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialView {
    pub library: String,
    pub library_title: String,
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub group: String,
    pub specification: String,
    pub notes: String,
    pub items: Vec<ItemView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemView {
    /// What `material_insert` takes: `p3`, `c0`, `f1`, `t2`.
    pub pick: String,
    /// `property`, `curve`, `fit` or `fact`.
    pub kind: &'static str,
    /// The calc name it inserts as (a curve's function, a fit's function), or a fact's label.
    pub name: String,
    pub title: String,
    /// A scalar's value with its unit; a curve's range; a fact's text.
    pub value: String,
    pub basis: String,
    pub source: String,
    pub reference: String,
    /// A curve's points, for its preview; `log` draws it on log scales.
    pub points: Vec<[f64; 2]>,
    pub log: bool,
    pub x_unit: String,
    pub y_unit: String,
}

impl Materials {
    pub fn new(builtin: PathBuf, dir: PathBuf) -> Materials {
        Materials { builtin, dir, cache: Mutex::new(BTreeMap::new()) }
    }

    /// The files: the built-in library, then `<dir>/*.cruncha-materials.json` by name.
    fn files(&self) -> Vec<(String, PathBuf)> {
        let mut out = vec![("builtin".to_owned(), self.builtin.clone())];
        let mut user: Vec<PathBuf> = std::fs::read_dir(&self.dir)
            .map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.to_string_lossy().ends_with(SUFFIX)).collect())
            .unwrap_or_default();
        user.sort();
        out.extend(user.into_iter().filter_map(|p| Some((format!("user:{}", p.file_name()?.to_string_lossy()), p))));
        out
    }

    fn path(&self, key: &str) -> Result<PathBuf> {
        if key == "builtin" {
            return Ok(self.builtin.clone());
        }
        let name = key.strip_prefix("user:").ok_or_else(|| format!("no materials library {key}"))?;
        if name.contains(['/', '\\']) || name.starts_with('.') || !name.ends_with(SUFFIX) {
            return Err(format!("no materials library {key}"));
        }
        Ok(self.dir.join(name))
    }

    /// A library, read again only when its file changed.
    pub fn load(&self, key: &str) -> Result<Arc<Library>> {
        let path = self.path(key)?;
        let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let mut cache = self.cache.lock().unwrap();
        if let Some((m, lib)) = cache.get(&path)
            && *m == modified
        {
            return Ok(lib.clone());
        }
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let lib = Arc::new(materials::parse(&text)?);
        cache.insert(path, (modified, lib.clone()));
        Ok(lib)
    }

    /// Every library with its materials (the Materials tab's list).
    pub fn list(&self) -> Vec<LibraryView> {
        self.files()
            .into_iter()
            .map(|(key, path)| {
                let on = key != "builtin";
                match self.load(&key) {
                    Ok(lib) => LibraryView {
                        key,
                        title: lib.library.title.clone(),
                        version: lib.library.version.clone(),
                        notes: lib.library.notes.clone(),
                        on_this_computer: on,
                        materials: lib
                            .materials
                            .iter()
                            .map(|m| MaterialSummary {
                                id: m.id.clone(),
                                name: m.name.clone(),
                                kind: m.kind.clone(),
                                group: m.group.clone(),
                                specification: m.specification.clone(),
                                properties: m.properties.len(),
                                curves: m.curves.len(),
                            })
                            .collect(),
                        error: None,
                    },
                    Err(e) => LibraryView {
                        key,
                        title: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                        version: String::new(),
                        notes: String::new(),
                        on_this_computer: on,
                        materials: Vec::new(),
                        error: Some(e),
                    },
                }
            })
            .collect()
    }

    /// One material's page.
    pub fn material(&self, key: &str, id: &str) -> Result<MaterialView> {
        let lib = self.load(key)?;
        let m = lib.find(id).ok_or_else(|| format!("{} has no material {id}", lib.library.title))?;
        let src = |i: usize| lib.sources.get(i).map(|s| s.title.clone()).unwrap_or_default();
        let unit = |v: f64, u: &str| {
            let n = cruncha_units::jsnum::to_string(v);
            if u.is_empty() { n } else { format!("{n} {u}") }
        };
        let blank = || ItemView {
            pick: String::new(),
            kind: "property",
            name: String::new(),
            title: String::new(),
            value: String::new(),
            basis: String::new(),
            source: String::new(),
            reference: String::new(),
            points: Vec::new(),
            log: false,
            x_unit: String::new(),
            y_unit: String::new(),
        };
        let mut items = Vec::new();
        for (i, p) in m.properties.iter().enumerate() {
            items.push(ItemView {
                pick: format!("p{i}"),
                name: p.key.clone(),
                title: p.name.clone(),
                value: unit(p.value, &p.unit),
                basis: p.basis.clone(),
                source: src(p.source),
                reference: p.reference.clone(),
                ..blank()
            });
        }
        for (i, c) in m.curves.iter().enumerate() {
            let (a, b) = (c.points.first().map_or(0.0, |p| p[0]), c.points.last().map_or(0.0, |p| p[0]));
            items.push(ItemView {
                pick: format!("c{i}"),
                kind: "curve",
                name: format!("{}({})", c.key, c.x),
                title: c.name.clone(),
                value: format!("{} from {} to {}, {} points", c.x, unit(a, &c.x_unit), unit(b, &c.x_unit), c.points.len()),
                basis: c.basis.clone(),
                source: src(c.source),
                reference: c.reference.clone(),
                points: c.points.clone(),
                log: c.log,
                x_unit: c.x_unit.clone(),
                y_unit: c.y_unit.clone(),
            });
        }
        for (i, f) in m.fits.iter().enumerate() {
            let params: Vec<String> = f.params.iter().map(|p| format!("{} = {}", p.key, unit(p.value, &p.unit))).collect();
            items.push(ItemView {
                pick: format!("f{i}"),
                kind: "fit",
                name: f.function.split(" = ").next().unwrap_or_default().to_owned(),
                title: f.name.clone(),
                value: params.join(", "),
                source: src(f.source),
                reference: f.reference.clone(),
                ..blank()
            });
        }
        for (i, t) in m.facts.iter().enumerate() {
            items.push(ItemView {
                pick: format!("t{i}"),
                kind: "fact",
                name: t.label.clone(),
                title: t.label.clone(),
                value: t.text.clone(),
                source: src(t.source),
                reference: t.reference.clone(),
                ..blank()
            });
        }
        // ADR-0053: its stress–strain models, the Annex 3-D one with a preview of its true curve.
        for (i, x) in m.models.iter().enumerate() {
            let label = materials::ASME3D_CLASSES.iter().find(|(k, _)| *k == x.class).map(|(_, l)| *l).unwrap_or_default();
            let (title, value) = match x.kind.as_str() {
                "asme-3d" => (
                    "ASME VIII-2 Annex 3-D curve, with Ramberg–Osgood fitted beside it".to_owned(),
                    format!(
                        "class {label}{}{}",
                        if x.basis.is_empty() { String::new() } else { format!(" ({})", x.basis) },
                        match materials::model_temperature(m) {
                            Some(t) => format!("; at a temperature T_d (from {}), E, S_y and S_u read off their curves", with_unit_c(t)),
                            None => "; room-temperature E, S_y and S_u".to_owned(),
                        }
                    ),
                ),
                "linear-to-fracture" => ("Linear to fracture".to_owned(), x.basis.clone()),
                _ => ("Elastic only".to_owned(), x.basis.clone()),
            };
            items.push(ItemView {
                pick: format!("m{i}"),
                kind: "model",
                name: "stress–strain".into(),
                title,
                value,
                source: src(x.source),
                reference: x.reference.clone(),
                points: materials::model_preview(&lib, &m.id, i),
                x_unit: String::new(),
                y_unit: "MPa".into(),
                ..blank()
            });
        }
        Ok(MaterialView {
            library: key.to_owned(),
            library_title: lib.library.title.clone(),
            id: m.id.clone(),
            name: m.name.clone(),
            kind: m.kind.clone(),
            group: m.group.clone(),
            specification: m.specification.clone(),
            notes: m.notes.clone(),
            items,
        })
    }

    /// The cells `picks` insert (all of the record when `None`), as a template's detail: its id
    /// is `material.<library>.<material>` and its version the library's, for the provenance.
    pub fn insert(&self, key: &str, id: &str, picks: Option<&[String]>) -> Result<TemplateDetail> {
        let lib = self.load(key)?;
        let m = lib.find(id).ok_or_else(|| format!("{} has no material {id}", lib.library.title))?;
        let cells = materials::material_cells(&lib, id, picks)?;
        let problems = materials::material_problems(&lib, m);
        Ok(TemplateDetail {
            summary: TemplateSummary {
                key: format!("material:{key}:{id}"),
                library: if key == "builtin" { "builtin" } else { "user" },
                path: String::new(),
                id: format!("material.{}.{}", lib.library.id, m.id),
                version: lib.library.version.clone(),
                title: m.name.clone(),
                summary: None,
                category: vec!["Materials".to_owned()],
                tags: Vec::new(),
                inputs: Vec::new(),
                outputs: Vec::new(),
                hidden: false,
                is_table: false,
                is_constants: false,
                figure_labels: Vec::new(),
                error: None,
            },
            from: None,
            license: None,
            references: Vec::new(),
            tests: Vec::new(),
            problems,
            cells: cells.iter().map(cell_view).collect(),
            table: None,
            row: Some(match picks {
                None => "the whole record".to_owned(),
                Some(p) => p.join(", "),
            }),
            constants: None,
            figure: None,
        })
    }

    /// Copy a library file into `<dir>` (Add library…), after reading it. Its name is kept,
    /// with the library suffix; a file of that name is replaced.
    pub fn add(&self, from: &Path) -> Result<String> {
        let text = std::fs::read_to_string(from).map_err(|e| format!("{}: {e}", from.display()))?;
        let file = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let stem = [SUFFIX, ".cicada-materials.json", ".json"].iter().find_map(|s| file.strip_suffix(s)).unwrap_or(&file).to_owned();
        let stem = if stem.is_empty() { "materials".to_owned() } else { stem };
        // A Lacewing Lab / Cicada or Puzzle export is read into a Cruncha library (ADR-0051
        // item 2); a Cruncha library is kept as it is.
        let lib = cruncha_templates::materials_import::import(&text, &stem, &stem)?;
        let text = if lib.format == materials::FORMAT && text.contains("\"cruncha-materials\"") {
            text
        } else {
            serde_json::to_string_pretty(&lib).map_err(|e| e.to_string())?
        };
        let name = format!("{stem}{SUFFIX}");
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        std::fs::write(self.dir.join(&name), text).map_err(|e| e.to_string())?;
        Ok(format!("user:{name}"))
    }
}

/// `20 °C`.
fn with_unit_c(t: f64) -> String {
    format!("{} °C", cruncha_units::jsnum::to_string(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here() -> Materials {
        let dir = std::env::temp_dir().join(format!("cruncha-materials-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Materials::new(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../materials/cruncha.cruncha-materials.json")), dir)
    }

    #[test]
    fn the_builtin_library_lists_and_a_material_inserts_its_picks() {
        let m = here();
        let libs = m.list();
        assert_eq!(libs[0].key, "builtin");
        assert!(libs[0].error.is_none(), "{:?}", libs[0].error);
        let steel = libs[0].materials.iter().find(|x| x.id == "generic-steel-carbon-generic").expect("the generic steel");
        let page = m.material("builtin", &steel.id).unwrap();
        assert_eq!(page.items[0].name, "E");
        assert_eq!(page.items[0].value, "200 GPa");
        let d = m.insert("builtin", &steel.id, Some(&["p0".into(), "p1".into()])).unwrap();
        let calcs: Vec<&str> = d.cells.iter().filter(|c| c.kind == "calc").map(|c| c.source.as_str()).collect();
        assert_eq!(calcs, ["E = 200 GPa", "ν = 0.3", "G = E / (2 × (1 + ν)) = ?? GPa"]);
        assert_eq!(d.summary.id, "material.cruncha.generic-steel-carbon-generic");
        assert!(d.problems.is_empty(), "{:?}", d.problems);
        // A key outside the folder is refused.
        assert!(m.load("user:../x.cruncha-materials.json").is_err());
    }

    #[test]
    fn an_added_library_is_listed_on_this_computer() {
        let m = here();
        let src = std::env::temp_dir().join(format!("cruncha-materials-src-{}.json", std::process::id()));
        std::fs::write(
            &src,
            r#"{"format":"cruncha-materials","version":1,"library":{"id":"mine","title":"Mine","version":"1"},
               "sources":[{"title":"My lab","licence":"own"}],
               "materials":[{"id":"x","name":"X","properties":[{"key":"E","name":"Young's modulus","value":1,"unit":"GPa","source":0}]}]}"#,
        )
        .unwrap();
        let key = m.add(&src).unwrap();
        let libs = m.list();
        let mine = libs.iter().find(|l| l.key == key).unwrap();
        assert!(mine.on_this_computer && mine.title == "Mine" && mine.materials.len() == 1);
        assert!(m.add(Path::new("/nonexistent.json")).is_err());
        let _ = std::fs::remove_file(src);
        let _ = std::fs::remove_dir_all(&m.dir);
    }
}
