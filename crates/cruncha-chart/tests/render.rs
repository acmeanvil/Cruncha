// SPDX-License-Identifier: GPL-3.0-or-later
//! A chart's SVG for reports (ADR-0050 §3): the same chart gives the same bytes, held by a
//! golden file (`CRUNCHA_UPDATE_GOLDEN=1` writes it again), with a closed set of elements and
//! every text escaped.

use cruncha_chart::{Axis, Chart, PRINT, Series, render};

fn shear_and_test_points() -> Chart {
    Chart {
        x: Axis { label: "x".into(), unit: "m".into(), log: false },
        y: Axis { label: String::new(), unit: "kN".into(), log: false },
        series: vec![
            Series { label: "V".into(), points: vec![[0.0, 20.0], [2.0, 20.0], [2.000000001, -10.0], [6.0, -10.0]], markers: false, ..Default::default() },
            Series { label: "M <test>".into(), points: vec![[1.0, 12.0], [3.0, 30.0], [5.0, 8.0]], markers: true, ..Default::default() },
        ],
        from_zero: false,
        y_range: None,
        var: "x".into(),
    }
}

#[test]
fn a_chart_draws_as_its_golden_svg() {
    let c = shear_and_test_points();
    let svg = render(&c, &PRINT);
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/chart.svg");
    if std::env::var_os("CRUNCHA_UPDATE_GOLDEN").is_some() {
        std::fs::write(&golden, &svg).unwrap();
    }
    assert_eq!(svg, std::fs::read_to_string(&golden).expect("the golden file (CRUNCHA_UPDATE_GOLDEN=1 writes it)"));
    assert_eq!(render(&c, &PRINT), svg, "the same bytes twice");
}

#[test]
fn the_svg_is_a_closed_set_of_elements_with_its_text_escaped() {
    let svg = render(&shear_and_test_points(), &PRINT);
    let mut rest = svg.as_str();
    while let Some(i) = rest.find('<') {
        rest = &rest[i + 1..];
        let tag: String = rest.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        assert!(["svg", "rect", "defs", "clipPath", "line", "text", "path", "circle"].contains(&tag.as_str()), "element {tag:?}");
    }
    assert!(svg.contains("M &lt;test&gt;") && !svg.contains("<test>"));
    for bad in ["href", "script", " on"] {
        assert!(!svg.contains(bad), "{bad}");
    }
    // The jump at x = 2 is a vertical segment: both sides at one x, to the pixel.
    // x = 2 m is at 64 + 2/6 × 520 = 237.333 px.
    assert_eq!(svg.matches("L237.333 ").count(), 2, "{svg}");
}
