// SPDX-License-Identifier: GPL-3.0-or-later

//! Regular expressions for find and replace (ADR-0045; added after the first version at the
//! owner's request). The page sends the texts it would search (a paragraph, a calc's source, a
//! caption: one string each) and gets back where the pattern matches in each.
//!
//! The matching is done here, with the `regex` crate, because its time is linear in the text:
//! a pattern such as `(a+)+$` can't hang the window, as it could in the page's own engine.
//! The price is that it has no look-around and no back-references.
//!
//! A match never runs from one text into the next, `^` and `$` are the ends of a line of its
//! text, and an empty match (`x*` where there is no x) is not a match. Offsets are in UTF-16
//! code units, which is how the page counts.

use regex::RegexBuilder;
use serde::Serialize;

/// The most matches returned (for all texts together): a pattern like `.` in a long document
/// would otherwise send one per character.
pub const MAX_MATCHES: usize = 20_000;

/// One match in a text.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found {
    /// UTF-16 offsets in the text: `[start, end)`.
    pub start: usize,
    pub end: usize,
    /// What it becomes: the replacement with its groups filled in (`$1`, `${name}`, `$0` the
    /// whole match, `$$` a dollar). None when no replacement was asked for.
    pub replacement: Option<String>,
}

/// What the page gets back.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundAll {
    /// The matches in each text, in the order given.
    pub matches: Vec<Vec<Found>>,
    /// More than [`MAX_MATCHES`] matched: the rest were left out.
    pub truncated: bool,
}

/// Why a pattern doesn't read, in one line (the crate's message has a drawing of the pattern
/// with a caret, which a one-line bar can't show).
fn reason(e: regex::Error) -> String {
    let text = e.to_string();
    let line = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let line = line.strip_prefix("error: ").unwrap_or(line);
    let hint = if line.contains("look-around") || line.contains("backreference") {
        " (look-ahead, look-behind and back-references aren't supported)"
    } else {
        ""
    };
    format!("The pattern doesn't read: {line}{hint}")
}

/// Where `pattern` matches in each of `texts`.
pub fn find_regex(pattern: &str, match_case: bool, whole_word: bool, texts: &[String], replacement: Option<&str>) -> Result<FoundAll, String> {
    if pattern.is_empty() {
        return Ok(FoundAll { matches: vec![Vec::new(); texts.len()], truncated: false });
    }
    let wrapped = if whole_word { format!(r"\b(?:{pattern})\b") } else { pattern.to_owned() };
    let re = RegexBuilder::new(&wrapped).case_insensitive(!match_case).multi_line(true).build().map_err(reason)?;
    let mut total = 0usize;
    let mut truncated = false;
    let mut out = Vec::with_capacity(texts.len());
    for text in texts {
        let mut found = Vec::new();
        // Byte offsets to UTF-16 ones, in one pass: matches come in order.
        let (mut byte, mut units) = (0usize, 0usize);
        let mut to_units = |at: usize| {
            units += text[byte..at].encode_utf16().count();
            byte = at;
            units
        };
        if !truncated {
            for caps in re.captures_iter(text) {
                let m = caps.get(0).expect("group 0 is the match");
                if m.is_empty() {
                    continue;
                }
                if total == MAX_MATCHES {
                    truncated = true;
                    break;
                }
                total += 1;
                let (start, end) = (to_units(m.start()), to_units(m.end()));
                let replacement = replacement.map(|r| {
                    let mut s = String::new();
                    caps.expand(r, &mut s);
                    s
                });
                found.push(Found { start, end, replacement });
            }
        }
        out.push(found);
    }
    Ok(FoundAll { matches: out, truncated })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(pattern: &str, text: &str) -> Vec<(usize, usize)> {
        let r = find_regex(pattern, true, false, &[text.to_owned()], None).unwrap();
        r.matches[0].iter().map(|m| (m.start, m.end)).collect()
    }
    /// The matched text, cut by UTF-16 offsets as the page cuts it.
    fn cut(text: &str, m: &Found) -> String {
        let u: Vec<u16> = text.encode_utf16().collect();
        String::from_utf16(&u[m.start..m.end]).unwrap()
    }

    #[test]
    fn matches_come_with_utf16_offsets() {
        assert_eq!(spans(r"\d+", "M12 and M8"), [(1, 3), (9, 10)]);
        // Greek and subscript digits are one unit each, an emoji two.
        let text = "σ_y ≤ 250 MPa 😀 and σ_u = 400 MPa";
        let r = find_regex(r"σ_\w", true, false, &[text.to_owned()], None).unwrap();
        assert_eq!(r.matches[0].iter().map(|m| cut(text, m)).collect::<Vec<_>>(), ["σ_y", "σ_u"]);
        let r = find_regex(r"\d+ MPa", true, false, &[text.to_owned()], None).unwrap();
        assert_eq!(r.matches[0].iter().map(|m| cut(text, m)).collect::<Vec<_>>(), ["250 MPa", "400 MPa"]);
        assert_eq!(r.matches[0][1].start, text.encode_utf16().count() - 7);
    }

    #[test]
    fn case_whole_words_lines_and_empty_matches() {
        let one = |p: &str, case: bool, word: bool, t: &str| find_regex(p, case, word, &[t.to_owned()], None).unwrap().matches[0].len();
        assert_eq!(one("span", false, false, "Span span SPAN spans"), 4);
        assert_eq!(one("span", true, false, "Span span SPAN spans"), 2);
        assert_eq!(one("span", true, true, "Span span SPAN spans"), 1);
        // An alternation as a whole word binds as a whole.
        assert_eq!(one("in|mm", true, true, "in inch mm mmHg"), 2);
        // ^ and $ are the ends of a line of the text.
        assert_eq!(spans(r"^\w+", "one two\nthree four"), [(0, 3), (8, 13)]);
        assert_eq!(spans(r"\w+$", "one two\nthree four"), [(4, 7), (14, 18)]);
        // An empty match is no match.
        assert_eq!(spans("x*", "axxb"), [(1, 3)]);
        assert_eq!(spans("", "anything"), []);
    }

    #[test]
    fn a_match_stays_in_its_text() {
        let texts = ["ends with a".to_owned(), "b starts".to_owned(), String::new()];
        let r = find_regex(r"a\s*b", true, false, &texts, None).unwrap();
        assert_eq!(r.matches, [vec![], vec![], vec![]]);
        let r = find_regex(r"\w+", true, false, &texts, None).unwrap();
        assert_eq!(r.matches.iter().map(Vec::len).collect::<Vec<_>>(), [3, 2, 0]);
    }

    #[test]
    fn a_replacement_has_its_groups_filled_in() {
        let text = "Fig. 3 and Fig. 12; costs $5".to_owned();
        let r = find_regex(r"Fig\. (\d+)", true, false, std::slice::from_ref(&text), Some("Figure $1")).unwrap();
        assert_eq!(r.matches[0].iter().map(|m| m.replacement.clone().unwrap()).collect::<Vec<_>>(), ["Figure 3", "Figure 12"]);
        let r = find_regex(r"(?P<n>\d+)", true, false, std::slice::from_ref(&text), Some("[${n}] $0 $$")).unwrap();
        assert_eq!(r.matches[0][0].replacement.as_deref(), Some("[3] 3 $"));
        // A group that doesn't exist is empty, as the crate has it; none asked for, none given.
        let r = find_regex(r"Fig", true, false, std::slice::from_ref(&text), Some("<$7>")).unwrap();
        assert_eq!(r.matches[0][0].replacement.as_deref(), Some("<>"));
        assert_eq!(find_regex(r"Fig", true, false, &[text], None).unwrap().matches[0][0].replacement, None);
    }

    #[test]
    fn a_pattern_that_does_not_read_says_why_in_one_line() {
        let e = find_regex("(unclosed", true, false, &[], None).unwrap_err();
        assert!(e.starts_with("The pattern doesn't read: ") && !e.contains('\n') && e.contains("unclosed group"), "{e}");
        let e = find_regex(r"(?<=a)b", true, false, &[], None).unwrap_err();
        assert!(e.contains("aren't supported"), "{e}");
        let e = find_regex(r"(a)\1", true, false, &[], None).unwrap_err();
        assert!(e.contains("aren't supported"), "{e}");
    }

    /// The reason the matching is here: a pattern that backtracks without end in other engines
    /// is answered in linear time.
    #[test]
    fn a_pattern_that_hangs_other_engines_is_answered_at_once() {
        let text = format!("{}!", "a".repeat(5_000));
        let start = std::time::Instant::now();
        let r = find_regex(r"(a+)+$", true, false, &[text], None).unwrap();
        assert_eq!(r.matches[0].len(), 0);
        assert!(start.elapsed() < std::time::Duration::from_secs(2), "{:?}", start.elapsed());
    }

    #[test]
    fn a_flood_of_matches_is_cut_and_says_so() {
        let texts = vec!["x".repeat(MAX_MATCHES / 2 + 10), "x".repeat(MAX_MATCHES / 2 + 10), "x".into()];
        let r = find_regex("x", true, false, &texts, None).unwrap();
        assert!(r.truncated);
        assert_eq!(r.matches.iter().map(Vec::len).sum::<usize>(), MAX_MATCHES);
        assert_eq!(r.matches[2].len(), 0);
        assert!(!find_regex("x", true, false, &["xx".into()], None).unwrap().truncated);
    }
}
