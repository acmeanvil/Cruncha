// SPDX-License-Identifier: GPL-3.0-or-later
//! The symbols a user types by name (ADR-0052 §1): `\alpha` then Tab gives α, as in Julia and
//! Jupyter, and the Symbols palette lists the same table.
//!
//! Names are Julia's wherever Julia has the character, except where Julia's character isn't
//! what Cruncha reads: `\cdot` is `·` (U+00B7, which units accept), not Julia's `⋅` (U+22C5),
//! and `\epsilon` is the lexer's `ε`. Cruncha adds names for units (`\deg`, `\degC`, `\degF`,
//! `\ohm`, `\micro`, `\angstrom`). Within a character's entries the first name is the one a
//! reverse lookup (`\α` then Tab) gives.
//!
//! An entry's `example` is a calc that uses it; the tests evaluate every one. An entry without
//! one (other than a Greek letter or a unit, which are checked by group) is for text: prose,
//! descriptions and captions, where calcs don't read it.

/// Where a symbol is filed in the palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    GreekLower,
    GreekUpper,
    Units,
    Operators,
    Scripts,
    Arrows,
}

impl Group {
    /// The palette's heading.
    pub fn title(self) -> &'static str {
        match self {
            Group::GreekLower => "Greek, lower case",
            Group::GreekUpper => "Greek, upper case",
            Group::Units => "Units",
            Group::Operators => "Operators and relations",
            Group::Scripts => "Superscripts and subscripts",
            Group::Arrows => "Arrows",
        }
    }
}

/// One name and the text it gives.
#[derive(Clone, Copy, Debug)]
pub struct Symbol {
    /// The name after the backslash: `alpha`, `^2`, `degC`.
    pub name: &'static str,
    /// What Tab puts in its place: usually one character, `°C` for `\degC`.
    pub text: &'static str,
    pub group: Group,
    /// A calc that uses it (evaluated by the tests), or empty: a Greek letter or a unit is
    /// checked by its group, anything else without one is for text only.
    pub example: &'static str,
    /// A short note the palette shows.
    pub note: &'static str,
}

const fn s(name: &'static str, text: &'static str, group: Group, example: &'static str, note: &'static str) -> Symbol {
    Symbol { name, text, group, example, note }
}

use Group::*;

/// Text only: calcs don't read it.
pub const TEXT_ONLY: &str = "text only: calcs don't read it";

#[rustfmt::skip]
pub static SYMBOLS: &[Symbol] = &[
    // Greek, lower case (the lexer's `greek()` for the names it knows; the rest are Julia's).
    s("alpha", "α", GreekLower, "", ""),
    s("beta", "β", GreekLower, "", ""),
    s("gamma", "γ", GreekLower, "", ""),
    s("delta", "δ", GreekLower, "", ""),
    s("epsilon", "ε", GreekLower, "", ""),
    s("varepsilon", "\u{025B}", GreekLower, "", "open e, as LaTeX's \\varepsilon"),
    s("zeta", "ζ", GreekLower, "", ""),
    s("eta", "η", GreekLower, "", ""),
    s("theta", "θ", GreekLower, "", ""),
    s("vartheta", "ϑ", GreekLower, "", ""),
    s("iota", "ι", GreekLower, "", ""),
    s("kappa", "κ", GreekLower, "", ""),
    s("lambda", "λ", GreekLower, "", ""),
    s("mu", "μ", GreekLower, "", "Greek mu; units also read it as micro"),
    s("nu", "ν", GreekLower, "", ""),
    s("xi", "ξ", GreekLower, "", ""),
    s("pi", "π", GreekLower, "", "the built-in constant π"),
    s("varpi", "ϖ", GreekLower, "", ""),
    s("rho", "ρ", GreekLower, "", ""),
    s("varrho", "ϱ", GreekLower, "", ""),
    s("sigma", "σ", GreekLower, "", ""),
    s("varsigma", "ς", GreekLower, "", "final sigma"),
    s("tau", "τ", GreekLower, "", ""),
    s("upsilon", "υ", GreekLower, "", ""),
    s("phi", "ϕ", GreekLower, "", ""),
    s("varphi", "φ", GreekLower, "", ""),
    s("chi", "χ", GreekLower, "", ""),
    s("psi", "ψ", GreekLower, "", ""),
    s("omega", "ω", GreekLower, "", ""),
    // Greek, upper case (those that don't look like Latin letters).
    s("Gamma", "Γ", GreekUpper, "", ""),
    s("Delta", "Δ", GreekUpper, "", ""),
    s("Theta", "Θ", GreekUpper, "", ""),
    s("Lambda", "Λ", GreekUpper, "", ""),
    s("Xi", "Ξ", GreekUpper, "", ""),
    s("Pi", "Π", GreekUpper, "", ""),
    s("Sigma", "Σ", GreekUpper, "", ""),
    s("Upsilon", "Υ", GreekUpper, "", ""),
    s("Phi", "Φ", GreekUpper, "", ""),
    s("Psi", "Ψ", GreekUpper, "", ""),
    s("Omega", "Ω", GreekUpper, "", "also the ohm"),
    // Units (Cruncha's names, and Julia's \degree and \angstrom).
    s("degree", "°", Units, "°", "an angle; °C and °F for temperature"),
    s("deg", "°", Units, "°", "an angle; °C and °F for temperature"),
    s("degC", "°C", Units, "°C", "or type 'degC'"),
    s("degF", "°F", Units, "°F", "or type 'degF'"),
    s("ohm", "Ω", Units, "kΩ", "with prefixes: kΩ, or type 'kohm'"),
    s("micro", "µ", Units, "µm", "the micro prefix: µm, or type 'um'"),
    s("angstrom", "Å", Units, "Å", ""),
    // Operators and relations.
    s("times", "×", Operators, "a = 2 × 3", ""),
    s("cdot", "·", Operators, "a = 2 · 3", "also between units: kN·m"),
    s("le", "≤", Operators, "a = 2 ≤ 3", ""),
    s("leq", "≤", Operators, "a = 2 ≤ 3", ""),
    s("ge", "≥", Operators, "a = 2 ≥ 3", ""),
    s("geq", "≥", Operators, "a = 2 ≥ 3", ""),
    s("ne", "≠", Operators, "a = 2 ≠ 3", ""),
    s("neq", "≠", Operators, "a = 2 ≠ 3", ""),
    s("sqrt", "√", Operators, "a = √4", ""),
    s("cbrt", "∛", Operators, "a = ∛8", ""),
    s("in", "∈", Operators, "a = 2 ∈ [1, 2]", ""),
    s("notin", "∉", Operators, "a = 2 ∉ [1, 3]", ""),
    s("sum", "∑", Operators, "a = ∑_(i=1)^3 i", ""),
    s("angle", "∠", Operators, "a = 3∠30°", "a complex number in polar form"),
    s("neg", "¬", Operators, "a = ¬true", ""),
    s("wedge", "∧", Operators, "a = true ∧ false", "and"),
    s("vee", "∨", Operators, "a = true ∨ false", "or"),
    s("hbar", "ℏ", Operators, "a = ℏ", "the built-in constant ℏ"),
    s("minus", "−", Operators, "a = 3 − 1", ""),
    s("pm", "±", Operators, "", TEXT_ONLY),
    s("mp", "∓", Operators, "", TEXT_ONLY),
    s("div", "÷", Operators, "", "text only: write / in calcs"),
    s("approx", "≈", Operators, "", TEXT_ONLY),
    s("equiv", "≡", Operators, "", TEXT_ONLY),
    s("propto", "∝", Operators, "", TEXT_ONLY),
    s("infty", "∞", Operators, "", TEXT_ONLY),
    s("partial", "∂", Operators, "", "text only: derivative(…) in calcs"),
    s("nabla", "∇", Operators, "", TEXT_ONLY),
    s("prod", "∏", Operators, "", TEXT_ONLY),
    s("int", "∫", Operators, "", "text only: integral(…) in calcs"),
    s("perthousand", "‰", Operators, "", TEXT_ONLY),
    // Superscripts and subscripts: a power after a name (x²), a subscript in a name (x₁).
    s("^0", "⁰", Scripts, "a = x⁰", ""),
    s("^1", "¹", Scripts, "a = x¹", ""),
    s("^2", "²", Scripts, "a = x²", ""),
    s("^3", "³", Scripts, "a = x³", ""),
    s("^4", "⁴", Scripts, "a = x⁴", ""),
    s("^5", "⁵", Scripts, "a = x⁵", ""),
    s("^6", "⁶", Scripts, "a = x⁶", ""),
    s("^7", "⁷", Scripts, "a = x⁷", ""),
    s("^8", "⁸", Scripts, "a = x⁸", ""),
    s("^9", "⁹", Scripts, "a = x⁹", ""),
    s("^-", "⁻", Scripts, "a = x⁻¹", ""),
    s("^+", "⁺", Scripts, "", TEXT_ONLY),
    s("^(", "⁽", Scripts, "", TEXT_ONLY),
    s("^)", "⁾", Scripts, "", TEXT_ONLY),
    s("_0", "₀", Scripts, "x₀ = 1", ""),
    s("_1", "₁", Scripts, "x₁ = 1", ""),
    s("_2", "₂", Scripts, "x₂ = 1", ""),
    s("_3", "₃", Scripts, "x₃ = 1", ""),
    s("_4", "₄", Scripts, "x₄ = 1", ""),
    s("_5", "₅", Scripts, "x₅ = 1", ""),
    s("_6", "₆", Scripts, "x₆ = 1", ""),
    s("_7", "₇", Scripts, "x₇ = 1", ""),
    s("_8", "₈", Scripts, "x₈ = 1", ""),
    s("_9", "₉", Scripts, "x₉ = 1", ""),
    s("_-", "₋", Scripts, "", TEXT_ONLY),
    s("_+", "₊", Scripts, "", TEXT_ONLY),
    s("_(", "₍", Scripts, "", TEXT_ONLY),
    s("_)", "₎", Scripts, "", TEXT_ONLY),
    // Arrows (text).
    s("to", "→", Arrows, "", TEXT_ONLY),
    s("rightarrow", "→", Arrows, "", TEXT_ONLY),
    s("leftarrow", "←", Arrows, "", TEXT_ONLY),
    s("leftrightarrow", "↔", Arrows, "", TEXT_ONLY),
    s("Rightarrow", "⇒", Arrows, "", TEXT_ONLY),
    s("Leftrightarrow", "⇔", Arrows, "", TEXT_ONLY),
    s("uparrow", "↑", Arrows, "", TEXT_ONLY),
    s("downarrow", "↓", Arrows, "", TEXT_ONLY),
];

/// The symbol named `name` (the text after the backslash).
pub fn by_name(name: &str) -> Option<&'static Symbol> {
    SYMBOLS.iter().find(|s| s.name == name)
}

/// The name a reverse lookup gives for `text` (`α` → `alpha`): its first entry.
pub fn name_of(text: &str) -> Option<&'static str> {
    SYMBOLS.iter().find(|s| s.text == text).map(|s| s.name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::greek;

    #[test]
    fn names_are_unique_and_greek_agrees_with_the_lexer() {
        let mut seen = std::collections::HashSet::new();
        for s in SYMBOLS {
            assert!(seen.insert(s.name), "{} twice", s.name);
            assert!(!s.text.is_empty() && !s.name.is_empty());
            if matches!(s.group, Group::GreekLower | Group::GreekUpper)
                && let Some(g) = greek(s.name)
            {
                assert_eq!(s.text, g, "\\{} is {} in the lexer", s.name, g);
            }
        }
        // Every name the lexer reads after a backslash is in the table, with its character.
        for s in SYMBOLS.iter().filter(|s| greek(s.name).is_some()) {
            assert_eq!(by_name(s.name).map(|x| x.text), greek(s.name));
        }
        assert_eq!(by_name("cdot").unwrap().text, "\u{B7}", "the middle dot units accept, not U+22C5");
        assert_eq!(name_of("α"), Some("alpha"));
        assert_eq!(name_of("°"), Some("degree"));
    }

    #[test]
    fn every_greek_name_the_lexer_knows_is_listed() {
        for name in [
            "alpha", "beta", "chi", "delta", "Delta", "epsilon", "varepsilon", "eta", "gamma", "Gamma", "iota", "kappa",
            "lambda", "Lambda", "mu", "nu", "omega", "Omega", "phi", "varphi", "Phi", "pi", "Pi", "psi", "Psi", "rho",
            "sigma", "Sigma", "tau", "theta", "vartheta", "Theta", "upsilon", "xi", "Xi", "zeta",
        ] {
            assert!(greek(name).is_some(), "{name}");
            assert!(by_name(name).is_some(), "\\{name} is missing from the table");
        }
    }
}
