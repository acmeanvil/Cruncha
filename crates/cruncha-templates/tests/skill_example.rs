// SPDX-License-Identifier: GPL-3.0-or-later
//! The template example in `skills/cruncha-templates/SKILL.md` (the format, as agents learn it)
//! is a whole template: it parses, validates, meets the library's rules (an independent case,
//! every output expected) and passes its worked examples, so the skill can't drift from the
//! format (ADR-0032 pattern 6).

#[test]
fn the_skills_example_template_is_valid_and_passes() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../skills/cruncha-templates/SKILL.md");
    let skill = std::fs::read_to_string(path).unwrap();
    let start = skill.find("````markdown\n").expect("the skill has a ````markdown example") + "````markdown\n".len();
    let len = skill[start..].find("\n````").expect("the example is closed");
    let t = cruncha_templates::parse(&skill[start..start + len]).expect("the example parses");
    // Its figure (ADR-0049) is checked with it: every label one of its names.
    assert!(t.manifest.figure.is_some(), "the example shows a [figure]");
    let mut problems = cruncha_templates::validate(&t);
    problems.extend(cruncha_templates::library_problems(&t));
    assert!(problems.is_empty(), "{problems:#?}");
    let reports = cruncha_templates::run_tests(&t);
    assert_eq!(reports.len(), 2);
    for r in reports {
        assert!(r.passed && r.skipped.is_none(), "{}:\n{}", r.name, r.lines.join("\n"));
    }
}
