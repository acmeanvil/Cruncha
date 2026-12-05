// SPDX-License-Identifier: GPL-3.0-or-later
//! Unit factors against published values, to 6 significant figures (ADR-0032, package 4).
//!
//! The expected values are cited, not computed by the code under test: NIST Special
//! Publication 811 (2008 ed.), Appendix B.8 and B.9 (factors to SI); the SI Brochure (9th ed.,
//! 2019), Tables 8 and 9; ISO 80000-3 and -4 for the angle and pressure definitions. Where a
//! unit is defined exactly (the inch, the pound, the standard atmosphere, the conventional
//! columns of mercury and water), the exact value is given.

use cruncha_units::{Currencies, Rational, catalog::catalog, unit_from_name};

/// SI value of 1 of the unit, and its gauge (the offset added before the factor).
fn si(name: &str) -> (f64, f64) {
    let u = unit_from_name(name, &Currencies::new()).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    (u.factor.to_f64(), u.gauge.to_f64())
}

/// Agreement to 6 significant figures: the relative difference is below 5 × 10⁻⁷.
fn agrees(got: f64, want: f64) -> bool {
    ((got - want) / want).abs() < 5e-7
}

#[rustfmt::skip]
const FACTORS: &[(&str, f64, &str)] = &[
    // Pressure (NIST SP 811 B.8).
    ("mmHg", 133.322_387_415, "conventional mmHg, 1.333 224 E+02 Pa"),
    ("cmHg", 1_333.223_874_15, "conventional cmHg, 1.333 22 E+03 Pa"),
    ("inHg", 3_386.388_640_341, "conventional inHg, 3.386 389 E+03 Pa"),
    ("in Hg", 3_386.388_640_341, "conventional inHg, 3.386 389 E+03 Pa"),
    ("mH₂O", 9_806.65, "conventional mH2O, 9.806 65 E+03 Pa"),
    ("cmH₂O", 98.0665, "conventional cmH2O, 9.806 65 E+01 Pa"),
    ("inH₂O", 249.088_91, "conventional inH2O, 2.490 889 E+02 Pa"),
    ("ftH₂O", 2_989.066_92, "conventional ftH2O, 2.989 067 E+03 Pa"),
    ("ft water", 2_989.066_92, "conventional ftH2O, 2.989 067 E+03 Pa"),
    ("atmosphere", 101_325.0, "standard atmosphere, 1.013 25 E+05 Pa (exact)"),
    ("atm", 101_325.0, "standard atmosphere, 1.013 25 E+05 Pa (exact)"),
    ("bar", 100_000.0, "1.0 E+05 Pa (exact)"),
    ("torr", 133.322_368_421, "101325/760 Pa, 1.333 224 E+02 Pa"),
    ("psi", 6_894.757_293_168, "lbf/in², 6.894 757 E+03 Pa"),
    ("ksi", 6_894_757.293_168, "6.894 757 E+06 Pa"),
    ("psf", 47.880_258_98, "lbf/ft², 4.788 026 E+01 Pa"),
    // Force and mass.
    ("lbf", 4.448_221_615_260_5, "4.448 222 E+00 N"),
    ("kip", 4_448.221_615_260_5, "4.448 222 E+03 N"),
    ("ozf", 0.278_013_850_953_781, "ounce-force, 2.780 139 E-01 N"),
    ("poundal", 0.138_254_954_376, "1.382 550 E-01 N"),
    ("kgf", 9.806_65, "9.806 65 E+00 N (exact)"),
    ("tonf", 8_896.443_230_521, "short ton-force, 8.896 443 E+03 N"),
    ("lb", 0.453_592_37, "4.535 924 E-01 kg (exact)"),
    ("slug", 14.593_902_937_2, "1.459 390 E+01 kg"),
    // CODATA 2022 (ADR-0043): the atomic mass constant, the electron volt (exact), the Hartree energy.
    ("Da", 1.660_539_068_92e-27, "dalton, CODATA 2022: 1.660 539 068 92 E-27 kg"),
    ("amu", 1.660_539_068_92e-27, "dalton, CODATA 2022"),
    ("eV", 1.602_176_634e-19, "electron volt, CODATA 2022: 1.602 176 634 E-19 J (exact)"),
    ("electron volt", 1.602_176_634e-19, "CODATA 2022 (exact)"),
    ("MeV", 1.602_176_634e-13, "CODATA 2022 (exact), with a prefix"),
    ("hartree", 4.359_744_722_206_0e-18, "Hartree energy, CODATA 2022: 4.359 744 722 2060 E-18 J"),
    // Viscosity.
    ("cP", 0.001, "centipoise, 1.0 E-03 Pa·s"),
    ("centipoise", 0.001, "1.0 E-03 Pa·s"),
    ("cSt", 1e-6, "centistokes, 1.0 E-06 m²/s"),
    ("St", 1e-4, "stokes, 1.0 E-04 m²/s"),
    // Length, area, volume, density.
    ("in", 0.0254, "2.54 E-02 m (exact)"),
    ("ft", 0.3048, "3.048 E-01 m (exact)"),
    ("mi", 1_609.344, "1.609 344 E+03 m (exact)"),
    ("nmi", 1_852.0, "nautical mile, 1.852 E+03 m (exact)"),
    ("survey foot", 0.304_800_609_601, "1200/3937 m, 3.048 006 E-01 m"),
    ("smoot", 1.7018, "length"),
    ("gal", 0.003_785_411_784, "U.S. gallon, 3.785 412 E-03 m³ (exact)"),
    ("kcf", 157_087.463_846_246, "kip/ft³, 1.570 875 E+05 N/m³"),
    // Energy and power.
    ("Btu", 1_055.056, "IT Btu, 1.055 056 E+03 J"),
    ("cal", 4.1868, "IT calorie, 4.1868 E+00 J (exact)"),
    ("hp", 745.699_871_582, "mechanical horsepower, 7.456 999 E+02 W"),
    ("kWh", 3_600_000.0, "3.6 E+06 J (exact)"),
    // Light: the footlambert is 1/π cd/ft² (NIST SP 811 B.9: 3.426 259 E+00 cd/m²).
    ("footlambert", 3.426_259_099_635_39, "3.426 259 E+00 cd/m²"),
    ("ftl", 3.426_259_099_635_39, "3.426 259 E+00 cd/m²"),
    // Angles (SI Brochure Table 8): exact fractions of π.
    ("°", std::f64::consts::PI / 180.0, "π/180 rad"),
    ("deg", std::f64::consts::PI / 180.0, "π/180 rad"),
    ("gon", std::f64::consts::PI / 200.0, "π/200 rad"),
    ("arcminute", std::f64::consts::PI / 10_800.0, "π/10800 rad"),
    ("arcmin", std::f64::consts::PI / 10_800.0, "π/10800 rad"),
    ("arcsecond", std::f64::consts::PI / 648_000.0, "π/648000 rad"),
    ("arcsec", std::f64::consts::PI / 648_000.0, "π/648000 rad"),
    ("as", std::f64::consts::PI / 648_000.0, "π/648000 rad"),
    ("rev", 2.0 * std::f64::consts::PI, "2π rad"),
    ("turn", 2.0 * std::f64::consts::PI, "2π rad"),
    // Rates: rpm is an angular rate here (2π/60 rad/s), Hz cycles per second.
    ("rpm", 2.0 * std::f64::consts::PI / 60.0, "2π/60 rad/s"),
    ("Hz", 1.0, "1 s⁻¹"),
    ("Mscfd", 0.028_316_846_592 * 1000.0 / 86_400.0, "10³ ft³/d, a volume rate"),
    ("MMscfd", 0.028_316_846_592 * 1e6 / 86_400.0, "10⁶ ft³/d, a volume rate"),
    ("Mscfh", 0.028_316_846_592 * 1000.0 / 3_600.0, "10³ ft³/h, a volume rate"),
];

#[test]
fn factors_agree_with_published_values_to_six_figures() {
    let mut failures = Vec::new();
    for (name, want, source) in FACTORS {
        let (got, _) = si(name);
        if !agrees(got, *want) {
            failures.push(format!("{name}: {got:e}, published {want:e} ({source})"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// ADR-0043: the units the constants library writes its values in hold the same adjustment
/// (CODATA 2022) to every digit it prints. Six figures wouldn't tell 2022's dalton from 2018's,
/// or the SI's electronvolt from the 1998 one Hurmet has.
#[test]
fn the_units_of_the_constants_library_are_codata_2022() {
    for (name, want) in [
        ("eV", 1.602_176_634e-19),
        ("electron volt", 1.602_176_634e-19),
        ("MeV", 1.602_176_634e-13),
        ("GeV", 1.602_176_634e-10),
        ("Da", 1.660_539_068_92e-27),
        ("Dalton", 1.660_539_068_92e-27),
        ("amu", 1.660_539_068_92e-27),
        ("hartree", 4.359_744_722_206_0e-18),
        // The Avogadro number, exact: the unit table counts a mole in entities.
        ("mol", 6.022_140_76e23),
        ("mole", 6.022_140_76e23),
        ("katal", 6.022_140_76e23),
    ] {
        let (got, _) = si(name);
        assert!(((got - want) / want).abs() < 1e-14, "{name}: {got:e}, CODATA 2022 {want:e}");
    }
    let energy = [2.0, 1.0, -2.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    assert_eq!(unit_from_name("hartree", &Currencies::new()).unwrap().expos, energy);
}

#[test]
fn volume_rates_and_lengths_have_their_dimensions() {
    let rate = [3.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    for name in ["Mscfd", "MMscfd", "Mscfh", "scfm", "gpm"] {
        assert_eq!(unit_from_name(name, &Currencies::new()).unwrap().expos, rate, "{name}");
    }
    assert_eq!(unit_from_name("smoot", &Currencies::new()).unwrap().expos[..2], [1.0, 0.0]);
}

/// Gauge pressures are the absolute ones less one standard atmosphere (101 325 Pa). Every
/// pressure unit whose name is another pressure unit's with a `g` added has that offset.
#[test]
fn gauge_pressures_are_one_standard_atmosphere_low() {
    let atm = 101_325.0;
    for (name, absolute) in [("psig", "psi"), ("barg", "bar")] {
        let (f, g) = si(name);
        let (fa, _) = si(absolute);
        assert!(agrees(f, fa), "{name}: factor {f}, {absolute} {fa}");
        assert!(agrees(g * f, atm), "{name}: offset {} Pa, not one standard atmosphere", g * f);
    }
    // 2 barg = 3.01325 bar; 0 psig = 14.6959 psi.
    let (f, g) = si("barg");
    assert!(agrees((2.0 + g) * f / 1e5, 3.013_25));
    let (f, g) = si("psig");
    assert!(agrees(g * f / si("psi").0, 14.695_95));
    let pressure = unit_from_name("Pa", &Currencies::new()).unwrap().expos;
    let none = Currencies::new();
    for u in catalog() {
        let Ok(unit) = unit_from_name(u.name, &none) else { continue };
        if unit.expos != pressure {
            continue;
        }
        if let Some(base) = u.name.strip_suffix('g')
            && unit_from_name(base, &none).is_ok_and(|b| b.expos == pressure)
        {
            assert!(!unit.gauge.is_zero(), "{} is a gauge pressure without an offset", u.name);
        }
    }
}

/// All angles share one π (UNIT-5: 1 gon was 0.899999999999999°).
#[test]
fn angles_convert_exactly() {
    let none = Currencies::new();
    let f = |n: &str| unit_from_name(n, &none).unwrap().factor;
    let ratio = |a: &str, b: &str| f(a).divide(&f(b));
    assert!(ratio("gon", "°").are_equal(&Rational::new(9.into(), 10.into())));
    assert!(ratio("grad", "deg").are_equal(&Rational::new(9.into(), 10.into())));
    assert!(ratio("turn", "°").are_equal(&Rational::int(360)));
    assert!(ratio("rev", "degree").are_equal(&Rational::int(360)));
    assert!(ratio("°", "arcminute").are_equal(&Rational::int(60)));
    assert!(ratio("arcminute", "arcsecond").are_equal(&Rational::int(60)));
    assert!(ratio("°", "rad").are_equal(&Rational::pi().divide(&Rational::int(180))));
}

/// ADR-0052 §2: the ASCII spellings are exactly the units they spell (SI Brochure Table 8 for
/// the micrometre; the kelvin offsets as for `°C` and `°F`), and `ohm` takes short prefixes.
#[test]
fn ascii_spellings_are_the_units_they_spell() {
    for (ascii, symbol) in cruncha_units::ASCII_SPELLINGS {
        assert_eq!(si(ascii), si(symbol), "{ascii} and {symbol}");
    }
    assert_eq!(si("degC"), (1.0, 273.15));
    assert_eq!(si("um"), (1e-6, 0.0));
    assert_eq!(si("kohm"), si("kΩ"));
    assert_eq!(si("Mohms"), si("MΩ"));
    assert_eq!(si("mohm").0, 1e-3);
    assert_eq!(si("kiloohm"), si("kΩ"), "the long prefix still works");
    assert!(unit_from_name("deg", &Currencies::new()).unwrap().expos[4] == 0.0, "deg stays the angle");
}
