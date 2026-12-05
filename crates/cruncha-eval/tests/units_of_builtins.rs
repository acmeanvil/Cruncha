// SPDX-License-Identifier: GPL-3.0-or-later
//! What every built-in function does with units (ADR-0032, pattern 2), checked against
//! quantities in units other than SI (cm, in, ft, °C, kip…), where a function that works on the
//! SI value and forgets the unit gives a wrong number.
//!
//! Each built-in the parser knows has one row: its rule and cases whose expected results were
//! worked by hand (comments give the arithmetic where it isn't obvious). A built-in without a
//! row fails `every_built_in_has_a_row`, so a new function has to say what it does with units.

use cruncha_eval::{Options, UnitAware, Vars, calculate};

/// What a built-in does with the units of its arguments.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Rule {
    /// The result is in the argument's unit, and a function that depends on the unit (round,
    /// ceil, floor, abs and sign of °C) works in the unit the argument is stated in.
    Keeps,
    /// The arguments must have the same dimensions; the result is in their unit (or, for
    /// `atan2`, a plain number). Values on a scale with an offset (°C) can't be added.
    Equal,
    /// The arguments must be plain numbers (an angle unit counts as one, in radians).
    None,
    /// The result's unit is computed from the arguments' (sqrt, product, variance, lerp).
    Converts,
    /// The arguments aren't numbers (text, booleans, dates) or the unit plays no part (length).
    NotNumbers,
    /// Not available in a calc (no example possible).
    Unavailable,
}
use Rule::*;

const UNIT_IN: &str = "Error. Incorrect unit for input to function";
const UNIT_ARG: &str = "Error. Unit mis-match between arguments to function";
const OFFSET_FUNC: &str = "of values on a scale with an offset (°C, °F, psig, barg) would count the offset more than once";

/// (built-in, rule, [(lines, expected)]). The lines are evaluated in turn; the expected text
/// is the last line's whole result, or the start of its error message.
type Row = (&'static str, Rule, &'static [(&'static str, &'static str)]);

#[rustfmt::skip]
const TABLE: &[Row] = &[
    // Arithmetic and rounding.
    ("abs", Keeps, &[
        ("abs(-2.5 'in') = ?? in", "2.5 in"),
        // |−10 °C| is 10 °C, not |263.15 K| = −10 °C.
        ("abs(-10 '°C') = ?? °C", "10 °C"),
        ("x = -3 'ft'\nabs(x) = ?? ft", "3 ft"),
    ]),
    // A plain number: −1, 0 or 1 (Hurmet gave it the argument's unit: −1 m).
    ("sign", Converts, &[
        ("sign(-3 'in') = ?", "-1"),
        ("sign(2 'kip') = ?? kip", "Error. Calculated units are not compatible"),
        // −10 °C is 263.15 K, positive in SI; its sign on its own scale is −1.
        ("sign(-10 '°C') = ?", "-1"),
    ]),
    ("round", Keeps, &[
        ("round(250 'cm') = ?? cm", "250 cm"),
        ("round(5.3 'in') = ?? in", "5 in"),
        // 1.4 yd rounds to 1 yd; the SI value 1.28 m would round to 1 m = 1.0936 yd.
        ("round(1.4 'yd') = ?? yd", "1 yd"),
        ("round(-0.7 'ft') = ?? ft", "-1 ft"),
        ("s = 7.6 'in'\nround(s) = ?? in", "8 in"),
        // A plain factor keeps the unit: 2 × 2.6 in = 5.2 in → 5 in.
        ("s = 2.6 'in'\nround(2 × s) = ?? in", "5 in"),
        ("round(21.6 '°C') = ?? °C", "22 °C"),
        // A product of quantities has no stated unit, only its SI value.
        ("a = 2 'in'\nb = 3 'in'\nround(a × b) = ?? in^2", "Error. round rounds in the unit"),
        ("round(2.5) = ?", "3"),
    ]),
    ("ceil", Keeps, &[
        ("ceil(2.1 'ft') = ?? ft", "3 ft"),
        // 9.2 mm → 10 mm (the SI value would ceil to 1 m = 1000 mm).
        ("t = 9.2 'mm'\nceil(t) = ?? mm", "10 mm"),
        ("ceil([1.2; 3.5] 'in') = ?? in", "[2; 4] in"),
    ]),
    ("floor", Keeps, &[
        ("floor(250 'cm') = ?? cm", "250 cm"),
        ("floor(7.3 'in') = ?? in", "7 in"),
        ("floor(-1.5 '°C') = ?? °C", "-2 °C"),
        // 61.5 kip → 61 kip = 271.34 kN (the SI value, 273,565.6 N, would floor to 273,565 N).
        ("floor(61.5 'kip') = ?? kip", "61 kip"),
    ]),
    ("roundn", Keeps, &[
        ("roundn(2.54 'cm', \"f0\") = ?? cm", "3 cm"),
        ("roundn(5.678 'in', \"f1\") = ?? in", "5.7 in"),
        ("roundn(12.3456 'ft', \"r3\") = ?? ft", "12.3 ft"),
        ("roundn(3.14159, \"f2\") = ?", "3.14"),
        ("a = 2 'in'\nb = 3 'in'\nroundn(a × b, \"f1\") = ?? in^2", "Error. roundn rounds in the unit"),
    ]),
    ("roundSig", Keeps, &[
        ("roundSig(5.3456 'in', 2) = ?? in", "5.3 in"),
        ("roundSig(1234 'lbf', 2) = ?? lbf", "1,200 lbf"),
        // Significant digits are the same relative precision in any unit, so a product without
        // a stated unit is rounded in SI: 2 m × 3.14159 m = 6.28318 m² → 6.28 m².
        ("a = 2 'm'\nb = 3.14159 'm'\nroundSig(a × b, 3) = ?? m^2", "6.28 m^2"),
    ]),
    ("mod", Equal, &[
        ("mod(7 'in', 2 'in') = ?? in", "1 in"),
        // 12 in mod 5 in = 2 in.
        ("mod(1 'ft', 5 'in') = ?? in", "2 in"),
        ("mod(7 'in', 2 's') = ?", UNIT_ARG),
        ("mod(30 '°C', 7 '°C') = ?", OFFSET_FUNC),
    ]),
    ("rem", Equal, &[
        ("rem(-7.5 'in', 2 'in') = ?? in", "-1.5 in"),
        ("rem(7 'in', 2) = ?", UNIT_ARG),
    ]),
    ("gcd", None, &[
        ("gcd(12, 18) = ?", "6"),
        ("gcd(12 'in', 18 'in') = ?", UNIT_IN),
    ]),
    ("factorial", None, &[
        ("factorial(5) = ?", "120"),
        ("factorial(5 'ft') = ?", UNIT_IN),
    ]),
    ("binomial", None, &[
        ("binomial(5, 2) = ?", "10"),
        ("binomial(5 'in', 2) = ?", UNIT_IN),
    ]),
    // Trigonometry: plain numbers, or angles in an angle unit.
    ("sin", None, &[("sin(30 '°') = ?", "0.5"), ("sin(1 'ft') = ?", UNIT_IN)]),
    // 60 deg is π/3 with the table's 50-digit π (UNIT-5: 15 digits gave 0.500000000000001).
    ("cos", None, &[("cos(60 '°') = ?", "0.5"), ("cos(60 'deg') = ?", "0.5"), ("cos(1 'in') = ?", UNIT_IN)]),
    ("tan", None, &[("tan(45 '°') = ?", "1"), ("tan(1 'cm') = ?", UNIT_IN)]),
    ("sec", None, &[("sec(60 '°') = ?", "2"), ("sec(1 'in') = ?", UNIT_IN)]),
    ("csc", None, &[("csc(30 '°') = ?", "2"), ("csc(1 'in') = ?", UNIT_IN)]),
    ("cot", None, &[("cot(45 '°') = ?", "1"), ("cot(1 'in') = ?", UNIT_IN)]),
    // The degree forms read a plain number as degrees, and an angle in a unit as that angle.
    ("sind", None, &[
        ("sind(30) = ?", "0.5"),
        // 0.25 rev = 90°.
        ("sind(0.25 'rev') = ?", "1"),
        ("sind(30 'in') = ?", UNIT_IN),
    ]),
    ("cosd", None, &[
        ("cosd(60) = ?", "0.5"),
        // 0.5 rev = 180° (read as degrees, its SI value π would give cos 3.14° = 0.9985).
        ("cosd(0.5 'rev') = ?", "-1"),
        ("cosd(30 'cm') = ?", UNIT_IN),
    ]),
    ("tand", None, &[("tand(45) = ?", "1"), ("tand(45 'in') = ?", UNIT_IN)]),
    ("secd", None, &[("secd(60) = ?", "2"), ("secd(60 'in') = ?", UNIT_IN)]),
    ("cscd", None, &[("cscd(30) = ?", "2"), ("cscd(30 'in') = ?", UNIT_IN)]),
    ("cotd", None, &[("cotd(45) = ?", "1"), ("cotd(45 'in') = ?", UNIT_IN)]),
    // π/3 = 1.047197551196597…
    ("acos", None, &[("acos(0.5) = ?", "1.0471975511966"), ("acos(0.5 'in') = ?", UNIT_IN)]),
    // π/6 = 0.523598775598299…
    ("asin", None, &[("asin(0.5) = ?", "0.523598775598299"), ("asin(0.5 'in') = ?", UNIT_IN)]),
    // π/4 = 0.785398163397448…
    ("atan", None, &[("atan(1) = ?", "0.785398163397448"), ("atan(1 'in') = ?", UNIT_IN)]),
    ("asec", None, &[("asec(2) = ?", "1.0471975511966"), ("asec(2 'in') = ?", UNIT_IN)]),
    ("acsc", None, &[("acsc(2) = ?", "0.523598775598299"), ("acsc(2 'in') = ?", UNIT_IN)]),
    ("acot", None, &[("acot(1) = ?", "0.785398163397448"), ("acot(1 'in') = ?", UNIT_IN)]),
    ("acosd", None, &[("acosd(0.5) = ?", "60"), ("acosd(0.5 'in') = ?", UNIT_IN)]),
    ("asind", None, &[("asind(0.5) = ?", "30"), ("asind(0.5 'in') = ?", UNIT_IN)]),
    ("atand", None, &[("atand(1) = ?", "45"), ("atand(1 'in') = ?", UNIT_IN)]),
    ("asecd", None, &[("asecd(2) = ?", "60"), ("asecd(2 'in') = ?", UNIT_IN)]),
    ("acscd", None, &[("acscd(2) = ?", "30"), ("acscd(2 'in') = ?", UNIT_IN)]),
    ("acotd", None, &[("acotd(1) = ?", "45"), ("acotd(1 'in') = ?", UNIT_IN)]),
    ("atan2", Equal, &[
        // atan2(x, y), x first: 1 ft and 12 in are equal, so π/4.
        ("atan2(1 'ft', 12 'in') = ?", "0.785398163397448"),
        ("atan2(1 'ft', 1 's') = ?", UNIT_ARG),
    ]),
    // Hyperbolic: plain numbers.
    ("sinh", None, &[("sinh(0) = ?", "0"), ("sinh(1 'in') = ?", UNIT_IN)]),
    ("cosh", None, &[("cosh(0) = ?", "1"), ("cosh(1 'in') = ?", UNIT_IN)]),
    ("tanh", None, &[("tanh(0) = ?", "0"), ("tanh(1 'in') = ?", UNIT_IN)]),
    ("sech", None, &[("sech(0) = ?", "1"), ("sech(1 'in') = ?", UNIT_IN)]),
    // csch(2) = 2/(e² − e⁻²) = 0.2757205647717832…
    ("csch", None, &[("csch(2) = ?", "0.275720564771783"), ("csch(1 'in') = ?", UNIT_IN)]),
    // coth(1) = (e² + 1)/(e² − 1) = 1.313035285499331…
    ("coth", None, &[("coth(1) = ?", "1.31303528549933"), ("coth(1 'in') = ?", UNIT_IN)]),
    ("asinh", None, &[("asinh(0) = ?", "0"), ("asinh(1 'in') = ?", UNIT_IN)]),
    ("acosh", None, &[("acosh(1) = ?", "0"), ("acosh(1 'in') = ?", UNIT_IN)]),
    ("atanh", None, &[("atanh(0) = ?", "0"), ("atanh(1 'in') = ?", UNIT_IN)]),
    // asech(1) = ln((1 + 0)/1) = 0.
    ("asech", None, &[("asech(1) = ?", "0"), ("asech(1 'in') = ?", UNIT_IN)]),
    // acsch(1) = asinh(1) = ln(1 + √2) = 0.881373587019543…
    ("acsch", None, &[("acsch(1) = ?", "0.881373587019543"), ("acsch(1 'in') = ?", UNIT_IN)]),
    // acoth(2) = ½ ln 3 = 0.549306144334055…
    ("acoth", None, &[("acoth(2) = ?", "0.549306144334055"), ("acoth(2 'in') = ?", UNIT_IN)]),
    // Exponents and logarithms: plain numbers; a percentage is its fraction.
    // e = 2.718281828459045…
    ("exp", None, &[("exp(1) = ?", "2.71828182845905"), ("exp(1 'ft') = ?", UNIT_IN)]),
    ("ln", None, &[("ln(1) = ?", "0"), ("ln(1 'in') = ?", UNIT_IN)]),
    ("log", None, &[("log(1) = ?", "0"), ("log(1 'in') = ?", UNIT_IN)]),
    ("log10", None, &[("log10(1000) = ?", "3"), ("log10(1000 'in') = ?", UNIT_IN)]),
    ("log2", None, &[("log2(8) = ?", "3"), ("log2(8 'in') = ?", UNIT_IN)]),
    ("logn", None, &[("logn(2, 8) = ?", "3"), ("logn(2, 8 'in') = ?", UNIT_IN)]),
    ("sqrt", Converts, &[
        ("sqrt(4 'in²') = ?? in", "2 in"),
        ("sqrt(9 'ft^2') = ?? ft", "3 ft"),
    ]),
    // Special functions: plain numbers.
    ("gamma", None, &[("gamma(5) = ?", "24"), ("gamma(5 'in') = ?", UNIT_IN)]),
    ("Γ", None, &[("Γ(5) = ?", "24"), ("Γ(5 'in') = ?", UNIT_IN)]),
    ("lgamma", None, &[("lgamma(1) = ?", "0"), ("lgamma(1 'in') = ?", UNIT_IN)]),
    ("lfact", None, &[("lfact(1) = ?", "0"), ("lfact(1 'in') = ?", UNIT_IN)]),
    // Calculus (ADR-0046 §1): the result's unit is the expression's times (or over) the
    // variable's; the limits share a unit, and an offset scale can't be one.
    ("integral", Converts, &[
        // ∫₀^3ft 2 lbf/ft dx = 6 lbf.
        ("integral(2 'lbf/ft', x, 0 'ft', 3 'ft') = ?? lbf", "6 lbf"),
        // ∫₀^10cm x dx = (0.1 m)²/2 = 0.005 m² = 50 cm².
        ("integral(x, x, 0 'cm', 10 'cm') = ?? cm²", "50 cm²"),
        // The limits in different units of one dimension: 0 in to 1 ft, ∫ 1 dx = 12 in.
        ("integral(1, x, 0 'in', 1 'ft') = ?? in", "12 in"),
        ("integral(x, x, 0 'in', 1 's') = ?", "Error. The two limits of an integral must have the same kind of unit"),
        ("integral(x, x, 0 '°C', 10 '°C') = ?", "Error. The lower limit is on an offset scale"),
    ]),
    ("ode", Converts, &[
        // y′ = 2 m/s from y(0 s) = 0 m: y(3 s) = 6 m, read in ft (19.685 ft = 6 / 0.3048).
        ("y = ode(2 'm/s', t, y, 0 's', 0 'm', 5 's')\nz = y(3 's') = ?? ft", "19.685039 ft"),
        // The rate must have the unknown's unit per the variable's.
        ("y = ode(2 'm', t, y, 0 's', 0 'm', 5 's') = ?", "Error. The rate of y must have y's unit per t's unit"),
        ("y = ode(y, t, y, 0 '°C', 1, 5 '°C') = ?", "Error. The start is on an offset scale"),
    ]),
    ("heat", Converts, &[
        // Both ends held at 30 °C from 30 °C: nothing changes, 30 °C = 86 °F everywhere.
        ("T = heat(1e-5 'm²/s', x, 0 'm', 0.1 'm', t, 100 's', 30 '°C', fixed(30 '°C'), fixed(30 '°C'))\nz = T(0.05 'm', 50 's') = ?? °F", "86 °F"),
        ("T = heat(1e-5 'm/s', x, 0 'm', 0.1 'm', t, 100 's', 30 '°C', fixed(30 '°C'), insulated()) = ?", "Error. α has the wrong kind of unit"),
    ]),
    // An end of the bar for heat: checked by heat, which knows the field's unit.
    ("wave", Converts, &[
        // A string at rest stays at rest: 0 mm, read in inches.
        ("u = wave(100 'm/s', x, 0 'm', 1 'm', t, 0.01 's', 0 'mm', 0 'm/s', fixed(0 'm'), fixed(0 'm'))\nz = u(0.5 'm', 5 'ms') = ?? in", "0 in"),
        ("u = wave(100 'm²/s', x, 0 'm', 1 'm', t, 0.01 's', 0 'm', 0 'm/s', fixed(0 'm'), free()) = ?", "Error. c has the wrong kind of unit"),
    ]),
    ("poisson", Converts, &[
        // 0 °C and 100 °C at the sides, insulated top and bottom: 30 °C at x = 0.3 m, 86 °F.
        ("u = poisson(0, x, 0 'm', 1 'm', y, 0 'm', 1 'm', fixed(0 '°C'), fixed(100 '°C'), insulated(), insulated())\nz = u(0.3 'm', 0.5 'm') = ?? °F", "86 °F"),
        ("u = poisson(0, x, 0 'm', 1 'm', y, 0 's', 1 's', fixed(0), fixed(0), fixed(0), fixed(1)) = ?", "Error. x and y and their ranges must have the same kind of unit"),
    ]),
    ("free", Unavailable, &[]),
    // A chart's axes are in the units the calc asks for (tests/charts.rs works them by hand).
    ("plot", Unavailable, &[]),
    ("curve", Unavailable, &[]),
    ("points", Unavailable, &[]),
    ("samples", Converts, &[
        // w x (L − x)/2 at mid-span, x = 10 ft of 20 ft: 2 × 10 × 10 / 2 = 100 kip·ft.
        ("L = 20 'ft'\nw = 2 'kip/ft'\nM(x, w, L) = w × x × (L - x) / 2\nMs = samples(M(x, w, L), x, 0 'ft', L, 3)\nz = Ms.M[2] = ?? kip·ft", "100 kip·ft"),
    ]),
    ("fixed", Unavailable, &[]),
    ("insulated", Unavailable, &[]),
    ("flux", Unavailable, &[]),
    ("convection", Unavailable, &[]),
    ("derivative", Converts, &[
        // d/dx (3 lbf/ft × x) = 3 lbf/ft, at any x.
        ("derivative(3 'lbf/ft' × x, x, 2 'ft') = ?? lbf/ft", "3 lbf/ft"),
        // d/dt (t² × 1 m/s²) at 2 s = 4 m/s.
        ("derivative(t^2 × 1 'm/s²', t, 2 's') = ?? m/s", "4 m/s"),
        ("derivative(x, x, 10 '°F') = ?", "Error. The point is on an offset scale"),
    ]),
    // Statistics and sums.
    ("max", Keeps, &[
        // 10 cm = 3.937007874015748 in.
        ("max(3 'in', 10 'cm') = ?? in", "3.93700787401575 in"),
        ("max([1; 2; 3] 'in', [4; 0; 6] 'in') = ?? in", "[4; 2; 6] in"),
        ("max(20 '°C', 30 '°C') = ?? °C", "30 °C"),
        ("max(3 'in', 2 's') = ?", UNIT_ARG),
    ]),
    ("min", Keeps, &[
        ("min(3 'in', 10 'cm') = ?? in", "3 in"),
        ("min([1; 2; 3] 'in', [4; 0; 6] 'in') = ?? in", "[1; 0; 3] in"),
        ("min([1; 2; 3], [4; 0]) = ?", "Error. The vectors or matrices given to min must have the same shape."),
    ]),
    ("sum", Equal, &[
        ("sum(1 'ft', 6 'in') = ?? in", "18 in"),
        ("sum([1; 2; 3] 'in', [4; 5; 6] 'in') = ?? in", "[5; 7; 9] in"),
        ("sum(20 '°C', 30 '°C') = ?", OFFSET_FUNC),
    ]),
    ("mean", Keeps, &[
        ("mean(1 'ft', 6 'in') = ?? in", "9 in"),
        // The mean of two temperatures is a temperature: 25 °C.
        ("mean(20 '°C', 30 '°C') = ?? °C", "25 °C"),
        ("mean(1 'kip', 1000 'lbf') = ?? kip", "1 kip"),
    ]),
    ("median", Keeps, &[
        ("median(1 'in', 2 'in', 10 'in') = ?? in", "2 in"),
        ("median(10 '°C', 20 '°C', 50 '°C') = ?? °C", "20 °C"),
    ]),
    ("range", Converts, &[
        ("range(1 'in', 3 'in') = ?? in", "2 in"),
        // A range of temperatures is a difference: 10 Δ°C, and not a temperature in °C.
        ("range(20 '°C', 30 '°C', 25 '°C') = ?? Δ°C", "10 Δ°C"),
        ("range(20 '°C', 30 '°C') = ?? °C", "Error. This is a difference of two temperatures"),
    ]),
    ("product", Converts, &[
        ("product(2 'in', 3 'in') = ?? in^2", "6 in^2"),
        ("product(20 '°C', 2) = ?", OFFSET_FUNC),
    ]),
    // rms(3, 4) = √12.5 = 3.535533905932738…
    ("rms", Equal, &[
        ("rms(3 'in', 4 'in') = ?? in", "3.53553390593274 in"),
        ("rms(3 'in', 4 's') = ?", UNIT_ARG),
    ]),
    ("stddev", Converts, &[
        ("stddev(1 'in', 2 'in', 3 'in') = ?? in", "1 in"),
        ("stddev(20 '°C', 22 '°C', 24 '°C') = ?? Δ°C", "2 Δ°C"),
    ]),
    ("variance", Converts, &[
        ("variance(1 'in', 2 'in', 3 'in') = ?? in^2", "1 in^2"),
    ]),
    ("accumulate", Equal, &[
        ("accumulate([1; 2; 3] 'in') = ?? in", "[1; 3; 6] in"),
    ]),
    ("hypot", Equal, &[
        ("hypot(3 'in', 4 'in') = ?? in", "5 in"),
        // 3 ft and 48 in: hypot = 5 ft.
        ("hypot(3 'ft', 48 'in') = ?? ft", "5 ft"),
        ("hypot([3; 6] 'in', [4; 8] 'in') = ?? in", "[5; 10] in"),
        ("hypot(3 'in', 4) = ?", UNIT_ARG),
    ]),
    // Interpolation.
    ("lerp", Converts, &[
        ("xs = [0; 10; 20] 'm'\nys = [0; 100; 400] 'kN'\nlerp(xs, ys, 15 'm') = ?? kN", "250 kN"),
        ("xs = [0; 10; 20] 'm'\nys = [0; 100; 400] 'kN'\nlerp(xs, ys, 1500 'cm') = ?? kN", "250 kN"),
        // 5 in on [0; 10] in → [0; 2] kip: 1 kip.
        ("xs = [0; 10] 'in'\nys = [0; 2] 'kip'\nlerp(xs, ys, 5 'in') = ?? kip", "1 kip"),
        ("xs = [0; 10; 20] 'm'\nys = [0; 100; 400] 'kN'\nlerp(xs, ys, 15 's') = ?", "Error. lerp: x must have the unit"),
        ("xs = [0; 10; 20] 'm'\nys = [0; 100; 400] 'kN'\nlerp(xs, ys, 15) = ?", "Error. lerp: x must have the unit"),
        ("lerp([0; 20; 10], [0; 100; 400], 15) = ?", "Error. lerp: the table's x values must increase."),
        ("lerp([0; 10], [0; 100], 15) = ?", "Error. lerp: x is outside the table."),
        // On log scales (ADR-0051): 100 cycles is halfway from 10 to 1000 on a log axis, so
        // the stress is halfway from 1000 to 100 MPa on a log axis: 10^2.5 = 316.227766 MPa.
        ("lerp([10; 1000], [1000; 100] 'MPa', 100, \"log\") = ?? MPa", "316.227766016838 MPa"),
        // Log x only: 100 is halfway, so y is the plain midpoint, 550 MPa.
        ("lerp([10; 1000], [1000; 100] 'MPa', 100, \"log x\") = ?? MPa", "550 MPa"),
        ("lerp([0; 1000], [1000; 100], 100, \"log\") = ?", "Error. lerp: on a log scale every value must be above zero."),
        ("lerp([10; 1000], [1000; 100], 100, \"loglog\") = ?", "Error. lerp's fourth argument is"),
    ]),
    // Vectors and matrices.
    ("transpose", Keeps, &[("transpose([1, 2] 'in') = ?? in", "[1; 2] in")]),
    ("trace", Keeps, &[("trace([1, 2; 3, 4] 'in') = ?? in", "5 in")]),
    ("hcat", Equal, &[
        ("hcat([1; 2] 'in', [3; 4] 'in') = ?? in", "(1, 3; 2, 4) in"),
    ]),
    ("vcat", Equal, &[
        ("vcat([1; 2] 'in', 3 'in') = ?? in", "[1; 2; 3] in"),
        ("vcat([1; 2] 'in', 3 's') = ?", "Error. Adding incompatible units."),
    ]),
    ("findmax", Keeps, &[("m, i = findmax([4; 9; 2] 'in') = !\nm = ?? in", "9 in")]),
    ("findfirst", NotNumbers, &[("findfirst([1; 5; 9] 'in' > 4 'in') = ?", "2")]),
    ("length", NotNumbers, &[("length([1; 2; 3] 'in') = ?", "3")]),
    ("ones", None, &[("ones(2, 1) = ?", "[1; 1]"), ("ones(2 'in', 1) = ?", UNIT_IN)]),
    ("zeros", None, &[("zeros(2, 1) = ?", "[0; 0]"), ("zeros(2 'in', 1) = ?", UNIT_IN)]),
    // Complex numbers: real and imaginary parts of plain numbers.
    ("real", None, &[("real(3 + 4 × j) = ?", "3")]),
    ("imag", None, &[("imag(3 + 4 × j) = ?", "4")]),
    ("conj", None, &[("conj(3 + 4 × j) = ?", "3 - j 4")]),
    // angle(1 + j) = π/4.
    ("angle", None, &[("angle(1 + 1 × j) = ?", "0.785398163397448")]),
    // Text, logic, dates and the rest: no numbers with units.
    ("Char", None, &[("Char(65) = ?", "A"), ("Char(65 'in') = ?", UNIT_IN)]),
    ("Int", NotNumbers, &[
        // 2 cm = 0.79 in < 1 in.
        ("Int(2 'cm' > 1 'in') = ?", "0"),
    ]),
    ("isnan", NotNumbers, &[("isnan(3 'in') = ?", "false")]),
    ("number", NotNumbers, &[("number(\"3.5\") = ?", "3.5")]),
    ("string", Keeps, &[
        // The number in its unit, with the unit's name.
        ("string(2.54 'cm', \"f1\") = ?", "2.5 cm"),
        ("string(2/3, \"r3\") = ?", "0.667"),
    ]),
    ("count", NotNumbers, &[("count(\"banana\", \"a\") = ?", "3")]),
    ("dataframe", NotNumbers, &[]),
    ("matrix2table", NotNumbers, &[]),
    ("rand", NotNumbers, &[]),
    ("today", NotNumbers, &[]),
    ("savedate", NotNumbers, &[]),
    // Symbolic results (ADR-0046 §2, ADR-0047 §1): worked out by SymPy through the app, never
    // by the engine, so there is nothing to evaluate here. Units travel as symbols and come
    // back as written; the answer is then an ordinary calc (crates/cruncha-eval/tests/symbolic.rs).
    ("symbolic", Unavailable, &[]),
    ("simplify", Unavailable, &[]),
    ("expand", Unavailable, &[]),
    ("factor", Unavailable, &[]),
    ("limit", Unavailable, &[]),
    ("series", Unavailable, &[]),
    ("substitute", Unavailable, &[]),
    ("solve", Unavailable, &[]),
    ("fetch", Unavailable, &[]),
    ("startSvg", Unavailable, &[]),
    ("beamDiagram", Unavailable, &[]),
];

fn result_of(lines: &str) -> String {
    let opts = Options { unit_aware: UnitAware::Always, ..Options::default() };
    let mut vars = Vars::new();
    vars.set_format("h15");
    let mut last = String::new();
    for l in lines.lines() {
        last = calculate(l, &mut vars, &opts);
    }
    last.rsplit(" = ").next().unwrap_or_default().to_string()
}

/// The parser's built-in function names, and the functions it reads as operators (`sqrt` is
/// the `√` operator) but the reference lists as functions.
fn built_ins() -> Vec<&'static str> {
    cruncha_lang::hurmet::BUILT_IN_FUNCTIONS
        .iter()
        .chain(cruncha_lang::hurmet::BUILT_IN_REDUCER_FUNCTIONS)
        .chain(&["sqrt"])
        .copied()
        .collect()
}

#[test]
fn every_built_in_has_a_row() {
    let names = built_ins();
    let missing: Vec<_> = names.iter().filter(|n| !TABLE.iter().any(|r| r.0 == **n)).collect();
    assert!(missing.is_empty(), "built-ins without a row in the units table: {missing:?}");
    let extra: Vec<_> = TABLE.iter().map(|r| r.0).filter(|n| !names.contains(n)).collect();
    assert!(extra.is_empty(), "rows for names that aren't built-ins: {extra:?}");
    let mut seen = std::collections::HashSet::new();
    for r in TABLE {
        assert!(seen.insert(r.0), "{} has two rows", r.0);
    }
}

/// A function of numbers has a case in a unit other than SI (or, for one that takes only plain
/// numbers, a case that refuses a unit), so the rule is exercised where it matters.
#[test]
fn every_numeric_row_tries_a_non_si_unit() {
    const NON_SI: &[&str] = &["'cm'", "'in'", "'ft'", "'mm'", "'yd'", "'°C'", "'kip'", "'lbf'", "'°'", "'deg'", "'rev'", "'%'", "'in²'", "'ft^2'"];
    for (name, rule, cases) in TABLE {
        if matches!(rule, NotNumbers | Unavailable) {
            continue;
        }
        if matches!(*name, "real" | "imag" | "conj" | "angle") {
            continue; // complex numbers carry no unit
        }
        assert!(
            cases.iter().any(|(l, _)| NON_SI.iter().any(|u| l.contains(u))),
            "{name}: no case in a non-SI unit"
        );
        if *rule == None {
            assert!(cases.iter().any(|(_, want)| want.starts_with("Error")), "{name}: no case refusing a unit");
        }
    }
}

#[test]
fn every_case_gives_its_hand_worked_result() {
    let mut failures = Vec::new();
    let mut n = 0;
    for (name, _, cases) in TABLE {
        for (lines, want) in *cases {
            n += 1;
            let got = result_of(lines);
            let ok = if want.starts_with("Error") || want.contains("offset") {
                got.contains(want)
            } else {
                got == *want
            };
            if !ok {
                failures.push(format!("{name}: `{}` gave `{got}`, expected `{want}`", lines.replace('\n', "; ")));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    assert!(n > 150, "{n} cases");
}

/// The same rule outside the built-ins: operators, matrix literals and display units
/// (ADR-0032: EVAL-7, EVAL-8, EVAL-10, UNIT-1; values worked by hand).
#[test]
fn operators_and_display_units_respect_units() {
    let cases: &[(&str, &str)] = &[
        // EVAL-7: a unit inside a matrix literal is refused, as for a variable.
        ("[1 'm'; 2 'ft'] = ?", "Error. Matrix elements cannot contain a unit."),
        ("[1 'm'; 2 'm'] = ?", "Error. Matrix elements cannot contain a unit."),
        ("L = 2 'ft'\nq = [L; 2 × L] = ?", "Error. Matrix elements cannot contain a unit."),
        ("[1; 2] 'm' = ?? cm", "[100; 200] cm"),
        // A ratio whose units cancel is a plain number (ADR-0025).
        ("t = 3 'mm'\nr = 6 'mm'\nq = [t / r; 1] = ?", "[0.5; 1]"),
        // EVAL-8: an unknown display unit is an error, as on a quoted literal.
        ("5 'm' = ?? foo", "Error. Unrecognized unit name: foo"),
        // UNIT-4 made cSt a unit name.
        ("1 'mm²/s' = ?? cSt", "1 cSt"),
        ("2 'MPa' = ?? kNm", "Error. Unrecognized unit name: kNm"),
        ("1 'mm²/s' = ?? centistoke", "1 centistoke"),
        // EVAL-10: temperatures on a scale with an offset.
        ("30 '°C' - 10 '°C' = ?? Δ°C", "20 Δ°C"),
        ("30 '°C' - 10 '°C' = ?? K", "20 K"),
        ("30 '°C' - 10 '°C' = ?? °C", "Error. This is a difference of two temperatures"),
        ("T_a = 70 °F\nT_b = 100 °F\nq = T_b - T_a = ?? Δ°F", "30 Δ°F"),
        ("20 '°C' + 30 '°C' = ?? °C", "Error. Two values on a scale with an offset"),
        ("2 × 20 '°C' = ?? °C", "Error. A value on a scale with an offset"),
        ("20 '°C' / 2 = ?? °C", "Error. A value on a scale with an offset"),
        // A temperature plus a difference is a temperature: 20 °C + 5 Δ°C = 25 °C.
        ("20 '°C' + 5 'Δ°C' = ?? °C", "25 °C"),
        ("T = 20 °C\nq = T + 9 'Δ°F' = ?? °C", "25 °C"),
        ("T = 20 °C\nq = -T = ?? °C", "-20 °C"),
        // With a dimensioned factor a temperature is absolute: air at 20 °C,
        // ρ = 101325 / (287.05 × 293.15) = 1.2041183163746… kg/m³.
        ("p = 101325 Pa\nR = 287.05 J/(kg·K)\nT = 20 °C\nρ = p / (R × T) = ?? kg/m^3", "1.20411831637462 kg/m^3"),
        // A plain factor keeps the stated unit, so rounding still works in it: 5.2 ft → 5 ft.
        ("L = 10.4 ft\nq = round(L / 2) = ?? ft", "5 ft"),
        // Two gauge pressures: the atmosphere would count twice.
        ("10 'psig' + 5 'psig' = ?? psig", "Error. Two values on a scale with an offset"),
        ("10 'psig' - 5 'psig' = ?? psi", "5 psi"),
        // UNIT-1: 1/°C is per kelvin, with no offset.
        ("α = 12e-6 1/°C\nq = α = ?? 1/K", "0.000012 1/K"),
        // 6.5e-6 /°F = 6.5e-6 × 9/5 /K = 0.0000117 /K.
        ("β = 6.5e-6 1/°F\nq = β = ?? 1/K", "0.0000117 1/K"),
        // δ = α L ΔT = 12e-6 × 10 m × 50 K = 6 mm.
        ("α = 12e-6 1/°C\nδ = α × 10 'm' × 50 'Δ°C' = ?? mm", "6 mm"),
        ("k = 0.6 W/(m·°C)\nq = k = ?? W/(m·K)", "0.6 W/(m·K)"),
    ];
    let mut failures = Vec::new();
    for (lines, want) in cases {
        let got = result_of(lines);
        let ok = if want.starts_with("Error") { got.starts_with(want) } else { got == *want };
        if !ok {
            failures.push(format!("`{}` gave `{got}`, expected `{want}`", lines.replace('\n', "; ")));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
