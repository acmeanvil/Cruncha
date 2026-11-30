// SPDX-License-Identifier: GPL-3.0-or-later
//! The report's fonts (ADR-0041): the bundled files are the pinned ones; Thai and emoji print
//! with the bundled Noto fonts; CJK prints with a font from a file when one is given (a tiny
//! fixture stands in for the downloaded Noto Sans CJK) and is a warning without it; and a
//! report without those scripts is byte for byte what it was before the script fonts came.

use cruncha_report::{Block, ExtraFonts, Provenance, Report, Run, Status, render, render_in, text_layer_in};
use sha2::{Digest, Sha256};

fn hex(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn run(text: &str) -> Run {
    Run { text: text.into(), ..Default::default() }
}

fn report(blocks: Vec<Block>) -> Report {
    Report {
        blocks,
        provenance: Provenance {
            document_name: "fonts.cruncha".into(),
            document_id: "01TEST".into(),
            version: 4,
            committed_at: "2026-11-29T10:00:00Z".into(),
            content_hash: "0".repeat(64),
            cruncha_version: "0.0.1".into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn para(text: &str) -> Block {
    Block::Paragraph { text: vec![run(text)] }
}

const FIXTURE: &[u8] = include_bytes!("fixtures/cjk-fixture.ttf");

#[test]
fn fonts_are_the_pinned_files() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/fonts");
    let sums = std::fs::read_to_string(format!("{dir}/SHA256SUMS")).unwrap();
    let mut n = 0;
    for line in sums.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let (want, file) = line.split_once("  ").unwrap();
        let got = hex(&std::fs::read(format!("{dir}/{file}")).unwrap());
        assert_eq!(got, want, "{file} isn't the pinned file");
        n += 1;
    }
    // Every font file in the folder is pinned, and has its licence beside it.
    let fonts: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|f| f.ends_with(".ttf") || f.ends_with(".otf"))
        .collect();
    assert_eq!(fonts.len(), n, "a font in fonts/ isn't in SHA256SUMS: {fonts:?}");
    for family in ["Inter", "NotoSansThai", "NotoEmoji", "NotoSansCJK"] {
        let lic = std::fs::read_to_string(format!("{dir}/LICENSE-{family}-OFL.txt")).unwrap();
        assert!(lic.contains("SIL OPEN FONT LICENSE Version 1.1") && lic.contains("Copyright"), "{family}'s licence");
    }
}

/// Everything here is set by Inter and Typst's own fonts: the PDF must stay the bytes it was
/// before ADR-0041 (the hash was taken from the code before the script fonts were added, at
/// 77fbd99). Without contents, whose layout REP-11 changed in the same package; with them, the
/// hash before REP-11 was 1528b926ccb489a6e28a6d7c2d5ed4621f8494847cfd0e26c25755f75801d010 and
/// the fonts alone didn't change it.
#[test]
fn a_report_without_new_scripts_is_unchanged() {
    let mut r = report(vec![
        Block::Heading { level: 1, text: vec![run("Design basis")] },
        para("Ærøskøbing façade naïve — “quotes” ‘and’ … © ® ™ € £ ¥ § ¶ † ‡ • ‰ ′ ″"),
        para("Greek σ τ φ Ω, Cyrillic Прочность, Hebrew שלום, Arabic خرسانة, Devanagari इस्पात"),
        para("Math and units ≤ ≥ ± × ÷ ° µ ² ³ √ ∑ ∞ ≈ ≠ ∂ ∫, arrows → ← ↑ ↓ ⇒ ↔, boxes ■ □ ▲ ●"),
        Block::Paragraph { text: vec![Run { text: "bold".into(), bold: true, ..Default::default() }, run(" and "), Run { text: "italic".into(), italic: true, ..Default::default() }, run(" and "), Run { text: "code ≤ →".into(), code: true, ..Default::default() }] },
        Block::Calc {
            id: "c1".into(),
            math: "sigma_\"max\" = M / S = (24 \"kN·m\") / (180 \"cm\"^3) = 133.3 \"MPa\"".into(),
            description: "Bending stress ≤ 0.6 f_y".into(),
            status: Status::Ok,
            text: String::new(),
            check: false,
            math_short: String::new(),
            math_error: None,
        },
        Block::Code {
            id: "py1".into(),
            lang: "python".into(),
            source: "M = 24 * ureg.kN * ureg.m  # → σ ≤ f\nprint(M)".into(),
            status: Status::Ok,
            outputs: vec![],
            defines: vec![("M".into(), "24 kN·m".into())],
            provenance: None,
        },
    ]);
    r.options.table_of_contents = false;
    let r1 = render(&r, vec![]).unwrap();
    assert!(r1.warnings.is_empty(), "{:?}", r1.warnings);
    assert_eq!(hex(&r1.pdf), "2f2cf1ef7c5b66172aa5d6d29f30fb94d82fe350a53f3ffb9bd8c1d117437849", "the PDF changed");
    // The downloaded CJK fonts, present, change nothing either.
    let cjk = ExtraFonts::from_data(vec![FIXTURE.to_vec()], "Cruncha Test CJK");
    assert_eq!(render_in(cruncha_report::CALC_PACKAGE, &r, vec![], &cjk).unwrap().pdf, r1.pdf);
}

#[test]
fn thai_and_emoji_print_with_the_bundled_fonts() {
    let r = report(vec![para("เหล็กโครงสร้าง ✅ 😀 🏗️ 👍🏽"), Block::Paragraph { text: vec![Run { text: "เหล็ก 😀".into(), bold: true, ..Default::default() }] }]);
    let out = render(&r, vec![]).unwrap();
    assert!(out.warnings.is_empty() && out.missing.is_empty(), "{:?}", out.warnings);
    let text = text_layer_in(&r, vec![], &ExtraFonts::none()).unwrap().join("\n");
    assert!(text.contains("เหล็ก") && text.contains('😀'), "{text}");
}

#[test]
fn cjk_prints_with_a_font_from_a_file_and_warns_without_it() {
    let r = report(vec![para("Steel 钢结构, 鉄骨かな, 강구조, 東京")]);
    let without = render(&r, vec![]).unwrap();
    for c in ['钢', 'か', '강', '東'] {
        assert!(without.missing.contains(&c), "{c} should be missing: {:?}", without.missing);
    }
    assert!(without.warnings.iter().any(|w| w.starts_with("no font in the report has")));

    let extra = ExtraFonts::from_data(vec![FIXTURE.to_vec()], "Cruncha Test CJK");
    assert_eq!(extra.families(), ["Cruncha Test CJK"]);
    assert!(extra.covers('钢') && !extra.covers('S'), "it covers only what the built-in fonts lack");
    let with = render_in(cruncha_report::CALC_PACKAGE, &r, vec![], &extra).unwrap();
    assert!(with.missing.is_empty() && with.warnings.is_empty(), "{:?}", with.warnings);
    assert_ne!(with.pdf, without.pdf);
    let again = render_in(cruncha_report::CALC_PACKAGE, &r, vec![], &extra).unwrap();
    assert_eq!(with.pdf, again.pdf, "same fonts, same PDF");

    // A face of another family covers nothing unless the house style names it.
    let other = ExtraFonts::from_data(vec![FIXTURE.to_vec()], "Noto Sans CJK SC");
    assert!(!other.covers('钢'));
    assert!(!render_in(cruncha_report::CALC_PACKAGE, &r, vec![], &other).unwrap().missing.is_empty());
    let mut named = r.clone();
    named.style.fonts.push("Cruncha Test CJK".into());
    assert!(render_in(cruncha_report::CALC_PACKAGE, &named, vec![], &other).unwrap().missing.is_empty());

    // To look at: a page with Thai, emoji and CJK, without and with the CJK font.
    if let Ok(dir) = std::env::var("CRUNCHA_REPORT_OUT") {
        let page = report(vec![
            Block::Heading { level: 1, text: vec![run("Scripts")] },
            para("Thai: เหล็กโครงสร้าง (structural steel)"),
            para("Emoji: ✅ 😀 🏗️ 👍🏽 ⚠️"),
            para("CJK: 钢结构 (Chinese), 鉄骨かな (Japanese), 강구조 (Korean), 東京"),
            Block::Paragraph { text: vec![Run { text: "Bold: เหล็ก 😀 钢结构".into(), bold: true, ..Default::default() }] },
        ]);
        let mut sets = vec![("without", ExtraFonts::none()), ("with", extra.clone())];
        // `CRUNCHA_REAL_CJK=<dir>` holding the downloaded Noto Sans CJK collections: draw with them too.
        if let Ok(real) = std::env::var("CRUNCHA_REAL_CJK") {
            let files = ["NotoSansCJK-Regular.ttc", "NotoSansCJK-Bold.ttc"].map(|f| std::fs::read(format!("{real}/{f}")).unwrap());
            sets.push(("real", ExtraFonts::from_data(files.to_vec(), "Noto Sans CJK SC")));
        }
        for (name, fonts) in sets {
            let pages = cruncha_report::render_png_in(cruncha_report::CALC_PACKAGE, &page, vec![], 110.0, &fonts).unwrap();
            std::fs::write(format!("{dir}/scripts-{name}-cjk.png"), &pages[pages.len() - 2]).unwrap();
        }
    }

    // Latin text is unchanged by the extra fonts.
    let latin = report(vec![para("Steel ≤ 5 kN → σ")]);
    assert_eq!(render(&latin, vec![]).unwrap().pdf, render_in(cruncha_report::CALC_PACKAGE, &latin, vec![], &extra).unwrap().pdf);
}

#[test]
fn bytes_that_are_not_a_font_add_nothing() {
    assert!(ExtraFonts::from_data(vec![b"not a font".to_vec()], "X").is_empty());
}
