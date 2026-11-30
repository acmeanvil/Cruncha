// SPDX-License-Identifier: GPL-3.0-or-later
//! REP-11: the table of contents never leaves a few lines on a page of their own. Contents that
//! fit after the cover's summary stay there; ones that don't start the next sheet whole.

use cruncha_report::{Block, Provenance, Report, Run, Status, text_layer};

fn report(problems: usize, headings: usize) -> Report {
    let mut blocks = Vec::new();
    for h in 0..headings {
        blocks.push(Block::Heading { level: 1, text: vec![Run { text: format!("Section {h}"), ..Default::default() }] });
        if h == 0 {
            for p in 0..problems {
                blocks.push(Block::Calc {
                    id: format!("c{p}"),
                    math: format!("x_{p} = 1"),
                    description: String::new(),
                    status: Status::NotCalculated { reason: format!("reason {p}") },
                    text: String::new(),
                    check: false,
                    math_short: String::new(),
                    math_error: None,
                });
            }
        }
    }
    Report {
        blocks,
        provenance: Provenance {
            document_name: "contents.cruncha".into(),
            document_id: "01TEST".into(),
            version: 1,
            committed_at: "2026-11-29T10:00:00Z".into(),
            content_hash: "0".repeat(64),
            cruncha_version: "0.0.1".into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// The page each of `needles` is first on.
fn pages_of(pages: &[String], needles: &[&str]) -> Vec<usize> {
    needles.iter().map(|n| pages.iter().position(|p| p.contains(n)).unwrap_or_else(|| panic!("{n} isn't printed"))).collect()
}

#[test]
fn contents_that_fit_stay_on_the_cover() {
    let pages = text_layer(&report(2, 5), vec![]).unwrap();
    assert_eq!(pages_of(&pages, &["Contents", "Section 4"]), [0, 0]);
}

#[test]
fn contents_that_dont_fit_start_the_next_sheet_whole() {
    // Summaries of growing length: at some point 12 entries no longer fit under it, and before
    // REP-11 the contents' title stayed on the cover with the rest on the next page.
    let mut moved = 0;
    for problems in (10..=34).step_by(2) {
        let pages = text_layer(&report(problems, 12), vec![]).unwrap();
        let [contents, first, last] = pages_of(&pages, &["Contents", "Section 0", "Section 11"])[..] else { unreachable!() };
        assert_eq!((first, last), (contents, contents), "{problems} problems: the contents are on one page");
        moved += usize::from(contents > 0);
    }
    assert!(moved > 0, "some summary was long enough to move the contents");
}
