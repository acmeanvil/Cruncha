// SPDX-License-Identifier: GPL-3.0-or-later

//! Numeric integrals and derivatives (ADR-0046 §1): `integral(w × x, x, 0 'ft', L)` and
//! `derivative(M(x), x, L / 2)`.
//!
//! The parser hands over the expression as a body evaluated later and the variable's name
//! (`cruncha_lang::hurmet::unquote_body`); every value of the expression comes from the
//! engine's own evaluator, so `jsmath`'s determinism carries over. The methods are written
//! here, with no dependency:
//!
//! - integrals: adaptive Gauss–Kronrod (7 and 15 points), splitting the interval with the
//!   largest error estimate until the total meets the tolerance;
//! - derivatives: Ridders' extrapolation of central differences.
//!
//! Units follow from the mathematics: an integral has the expression's unit times the
//! variable's, a derivative the expression's unit over the variable's. A result is shown to
//! the significant digits its error estimate supports, at most 14. The variable is the
//! call's own (it shadows a document name of the same spelling inside the expression).
//! A result that doesn't reach its tolerance is kept, with a warning that gives the estimate.

use crate::error::{err_msg, err0};
use crate::eval::{Ctx, Scope, eval_rpn};
use crate::value::{OUnit, Operand, V, Value, dt};
use cruncha_units::{ALL_ZEROS, Dims, Rational};
use std::collections::HashMap;

/// The relative tolerance of an integral, unless one is given.
pub(crate) const INTEGRAL_TOLERANCE: f64 = 1e-10;
/// The relative tolerance of a derivative, unless one is given.
pub(crate) const DERIVATIVE_TOLERANCE: f64 = 1e-8;
/// The most subintervals an integral is split into (SciPy's `quad` stops at 50): at 31
/// values each, a few thousand evaluations of the expression.
const MAX_INTERVALS: usize = 200;

// Gauss–Kronrod 7–15 (QUADPACK's qk15): the Kronrod nodes on [0, 1] (the last is the
// centre), their weights, and the weights of the Gauss nodes among them (every other one).
const XGK: [f64; 8] = [
    0.991_455_371_120_812_6,
    0.949_107_912_342_758_5,
    0.864_864_423_359_769_1,
    0.741_531_185_599_394_4,
    0.586_087_235_467_691_1,
    0.405_845_151_377_397_2,
    0.207_784_955_007_898_5,
    0.0,
];
const WGK: [f64; 8] = [
    0.022_935_322_010_529_22,
    0.063_092_092_629_978_55,
    0.104_790_010_322_250_2,
    0.140_653_259_715_525_9,
    0.169_004_726_639_267_9,
    0.190_350_578_064_785_4,
    0.204_432_940_075_298_9,
    0.209_482_141_084_727_8,
];
const WG: [f64; 4] = [0.129_484_966_168_869_7, 0.279_705_391_489_276_7, 0.381_830_050_505_118_9, 0.417_959_183_673_469_4];

/// The expression of a calculus call, evaluated at values of its variable.
struct Integrand<'s, 'a> {
    body: String,
    var: String,
    /// The variable's dimensions (its limits' or point's).
    dims: Dims,
    scope: &'s mut Scope<'a>,
    ctx: &'s Ctx<'s>,
    unit_aware: bool,
    lib: Option<&'s HashMap<String, Value>>,
    /// The expression's dimensions, from its first value: every value must have them.
    out: Option<Dims>,
    /// How many times it was evaluated.
    calls: usize,
}

impl Integrand<'_, '_> {
    /// The expression at `x` (SI), as a number in SI.
    fn at(&mut self, x: f64) -> Result<f64, Operand> {
        self.calls += 1;
        let r = Rational::from_number(x);
        let quantity = self.unit_aware && self.dims.iter().any(|d| *d != 0.0);
        let value = if quantity {
            Value {
                name: Some(self.var.clone()),
                value: V::Q(Box::new((V::R(r.clone()), V::R(r)))),
                unit: OUnit::expos(self.dims),
                dtype: dt::RATIONAL | dt::QUANTITY,
                ..Default::default()
            }
        } else {
            Value { name: Some(self.var.clone()), value: V::R(r), unit: OUnit::zeros(), dtype: dt::RATIONAL, ..Default::default() }
        };
        self.scope.locals.insert(self.var.clone(), value);
        let o = eval_rpn(&self.body, self.scope, self.ctx, self.unit_aware, self.lib);
        if o.is_error() {
            // Where it failed: the engine's message doesn't know about the variable.
            let msg = o.value.str().trim_end().to_string();
            return Err(err_msg(format!("{msg} (where {} is {})", self.var, show(x, &self.dims))));
        }
        if o.dtype != dt::RATIONAL {
            return Err(err_msg(format!("Error. The expression must give a number for each value of {}.", self.var)));
        }
        let dims = if self.unit_aware { o.unit.get_expos().copied().unwrap_or(ALL_ZEROS) } else { ALL_ZEROS };
        match self.out {
            None => self.out = Some(dims),
            Some(d) if d != dims => {
                return Err(err_msg(format!("Error. The expression's unit changes with {}.", self.var)));
            }
            _ => {}
        }
        let y = o.value.r().to_f64();
        if !y.is_finite() {
            return Err(err_msg(format!("Error. The expression isn't a number where {} is {}.", self.var, show(x, &self.dims))));
        }
        Ok(y)
    }
}

/// `x` (SI) as a message shows it: with its SI unit when it has one.
fn show(x: f64, dims: &Dims) -> String {
    let n = cruncha_units::jsnum::to_string(x);
    if dims.iter().all(|d| *d == 0.0) {
        return n;
    }
    const BASE: [&str; 8] = ["m", "kg", "s", "A", "K", "mol", "cd", "$"];
    let unit: Vec<String> = BASE
        .iter()
        .zip(dims)
        .filter(|(_, d)| **d != 0.0)
        .map(|(b, d)| if *d == 1.0 { (*b).to_string() } else { format!("{b}^{d}") })
        .collect();
    format!("{n} {}", unit.join("·"))
}

/// A limit, point or tolerance as a real number in SI, with its dimensions.
pub(crate) fn real(o: &Operand, what: &str, unit_aware: bool) -> Result<(f64, Dims), Operand> {
    if o.dtype != dt::RATIONAL {
        return Err(err_msg(format!("Error. The {what} must be a number.")));
    }
    if let Some(s) = &o.stated
        && !s.gauge.is_zero()
        && !s.scaled
    {
        return Err(err_msg(format!(
            "Error. The {what} is on an offset scale ({}): give it in an absolute unit, such as K or Δ°C.",
            s.name
        )));
    }
    let x = o.value.r().to_f64();
    if !x.is_finite() {
        return Err(err_msg(format!("Error. The {what} must be finite; infinite limits aren't supported yet.")));
    }
    let dims = if unit_aware { o.unit.get_expos().copied().unwrap_or(ALL_ZEROS) } else { ALL_ZEROS };
    Ok((x, dims))
}

pub(crate) fn tolerance(o: Option<&Operand>, default: f64) -> Result<f64, Operand> {
    let Some(o) = o else { return Ok(default) };
    let (t, dims) = real(o, "tolerance", true)?;
    if dims.iter().any(|d| *d != 0.0) || !(t > 0.0 && t < 1.0) {
        return Err(err_msg("Error. The tolerance is a relative one: a plain number between 0 and 1, such as 1e-8."));
    }
    Ok(t)
}

/// A quoted body, as the parser made it, as RPN the evaluator runs.
pub(crate) fn body_of(o: &Operand) -> Option<String> {
    o.value.str().strip_prefix(cruncha_lang::hurmet::BODY_MARK).map(cruncha_lang::hurmet::unquote_body)
}

/// The body and the variable: the first two arguments, as the parser made them.
fn body_and_var(args: &[Operand]) -> Result<(String, String), Operand> {
    let body = args[0].value.str();
    let var = args[1].value.str();
    let Some(body) = body.strip_prefix(cruncha_lang::hurmet::BODY_MARK) else {
        return Err(err0("ERROR"));
    };
    if var.is_empty() {
        return Err(err0("ERROR"));
    }
    Ok((cruncha_lang::hurmet::unquote_body(body), var.to_string()))
}

fn unit(dims: Dims, unit_aware: bool) -> OUnit {
    if unit_aware { OUnit::expos(dims) } else { OUnit::zeros() }
}

/// Run `f` with `var` bound in `scope`, and put back what the scope had under that name.
fn bound<T>(scope: &mut Scope, ctx: &Ctx, var: &str, f: impl FnOnce(&mut Scope) -> T) -> T {
    let saved = scope.locals.remove(var);
    ctx.calculus_depth.set(ctx.calculus_depth.get() + 1);
    let out = f(scope);
    ctx.calculus_depth.set(ctx.calculus_depth.get() - 1);
    scope.locals.remove(var);
    if let Some(s) = saved {
        scope.locals.insert(var.to_string(), s);
    }
    out
}

/// One Gauss–Kronrod 7–15 step on [a, b] (QUADPACK's qk15): the Kronrod estimate and its
/// error. |Kronrod − Gauss| overstates the error of the Kronrod value by orders of magnitude,
/// so it is scaled as QUADPACK does, and never put below what doubles can resolve.
fn gk15(f: &mut Integrand, a: f64, b: f64) -> Result<(f64, f64), Operand> {
    let c = 0.5 * (a + b);
    let h = 0.5 * (b - a);
    let fc = f.at(c)?;
    let mut kronrod = WGK[7] * fc;
    let mut gauss = WG[3] * fc;
    let mut abs = WGK[7] * fc.abs();
    let mut values = [(0.0f64, 0.0f64); 7];
    for j in 0..7 {
        let dx = h * XGK[j];
        let (lo, hi) = (f.at(c - dx)?, f.at(c + dx)?);
        values[j] = (lo, hi);
        kronrod += WGK[j] * (lo + hi);
        abs += WGK[j] * (lo.abs() + hi.abs());
        if j % 2 == 1 {
            gauss += WG[j / 2] * (lo + hi);
        }
    }
    let mean = kronrod * 0.5;
    let mut asc = WGK[7] * (fc - mean).abs();
    for j in 0..7 {
        asc += WGK[j] * ((values[j].0 - mean).abs() + (values[j].1 - mean).abs());
    }
    let (h_abs, result) = (h.abs(), kronrod * h);
    let (abs, asc) = (abs * h_abs, asc * h_abs);
    let mut error = ((kronrod - gauss) * h).abs();
    if asc != 0.0 && error != 0.0 {
        error = asc * (200.0 * error / asc).powf(1.5).min(1.0);
    }
    if abs > f64::MIN_POSITIVE / (50.0 * f64::EPSILON) {
        error = error.max(50.0 * f64::EPSILON * abs);
    }
    Ok((result, error))
}

/// `integral(expression, variable, from, to[, tolerance])`.
pub(crate) fn integral(
    args: Vec<Operand>,
    scope: &mut Scope,
    ctx: &Ctx,
    unit_aware: bool,
    lib: Option<&HashMap<String, Value>>,
) -> Operand {
    if !(4..=5).contains(&args.len()) {
        return err_msg("Error. integral takes an expression, its variable and the two limits: integral(w × x, x, 0 'ft', L).");
    }
    let (body, var) = match body_and_var(&args) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let ((a, da), (b, db)) = match (real(&args[2], "lower limit", unit_aware), real(&args[3], "upper limit", unit_aware)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return e,
    };
    if da != db {
        return err_msg("Error. The two limits of an integral must have the same kind of unit.");
    }
    let tol = match tolerance(args.get(4), INTEGRAL_TOLERANCE) {
        Ok(t) => t,
        Err(e) => return e,
    };
    let result = bound(scope, ctx, &var, |scope| {
        let mut f = Integrand { body, var: var.clone(), dims: da, scope, ctx, unit_aware, lib, out: None, calls: 0 };
        if a == b {
            // Nothing to integrate, but the expression still gives the unit.
            f.at(a)?;
            return Ok((0.0, 0.0, f.out.unwrap_or(ALL_ZEROS)));
        }
        let (lo, hi, sign) = if a < b { (a, b, 1.0) } else { (b, a, -1.0) };
        // Intervals with their estimate and error; the worst is split until the total error
        // meets the tolerance.
        let first = gk15(&mut f, lo, hi)?;
        let mut parts: Vec<(f64, f64, f64, f64)> = vec![(lo, hi, first.0, first.1)];
        loop {
            let total: f64 = parts.iter().map(|p| p.2).sum();
            let error: f64 = parts.iter().map(|p| p.3).sum();
            if error <= tol * total.abs() || error == 0.0 || parts.len() >= MAX_INTERVALS {
                return Ok((sign * total, error, f.out.unwrap_or(ALL_ZEROS)));
            }
            let (worst, _) = parts
                .iter()
                .enumerate()
                .fold((0, -1.0), |(wi, we), (i, p)| if p.3 > we { (i, p.3) } else { (wi, we) });
            let (l, h, _, _) = parts.swap_remove(worst);
            let m = 0.5 * (l + h);
            if !(m > l && m < h) {
                // The interval can't be split further: report what there is.
                parts.push((l, h, f64::NAN, f64::INFINITY));
                let total: f64 = parts.iter().filter(|p| p.2.is_finite()).map(|p| p.2).sum();
                return Ok((sign * total, f64::INFINITY, f.out.unwrap_or(ALL_ZEROS)));
            }
            let left = gk15(&mut f, l, m)?;
            let right = gk15(&mut f, m, h)?;
            parts.push((l, m, left.0, left.1));
            parts.push((m, h, right.0, right.1));
        }
    });
    let (value, error, out) = match result {
        Ok(v) => v,
        Err(e) => return e,
    };
    if !(error <= tol * value.abs() || error == 0.0) {
        ctx.warn(format!(
            "The integral over {var} didn't reach its tolerance ({tol:e}): its estimated error is {} of the result.",
            relative(error, value)
        ));
    }
    let mut dims = out;
    for (d, v) in dims.iter_mut().zip(da) {
        *d += v;
    }
    Operand::new(V::R(Rational::from_number(shown(ctx, value, error))), unit(dims, unit_aware), dt::RATIONAL)
}

fn relative(error: f64, value: f64) -> String {
    if value == 0.0 || !error.is_finite() {
        return if error.is_finite() { cruncha_units::jsnum::to_string(error) } else { "unknown".into() };
    }
    format!("{:.1e}", error / value.abs())
}

/// `derivative(expression, variable, at[, tolerance])`.
pub(crate) fn derivative(
    args: Vec<Operand>,
    scope: &mut Scope,
    ctx: &Ctx,
    unit_aware: bool,
    lib: Option<&HashMap<String, Value>>,
) -> Operand {
    if args.len() == 2 {
        return err_msg("Error. derivative needs the point where it is taken: derivative(M(x), x, L / 2); for a formula, symbolic(derivative(M(x), x)).");
    }
    if !(3..=4).contains(&args.len()) {
        return err_msg("Error. derivative takes an expression, its variable and the point: derivative(M(x), x, L / 2).");
    }
    let (body, var) = match body_and_var(&args) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (x, dx) = match real(&args[2], "point", unit_aware) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tol = match tolerance(args.get(3), DERIVATIVE_TOLERANCE) {
        Ok(t) => t,
        Err(e) => return e,
    };
    let result = bound(scope, ctx, &var, |scope| {
        let mut f = Integrand { body, var: var.clone(), dims: dx, scope, ctx, unit_aware, lib, out: None, calls: 0 };
        f.at(x)?;
        ridders(&mut f, x)
    });
    let (value, error, out) = match result {
        Ok(v) => v,
        Err(e) => return e,
    };
    if !(error <= tol * value.abs() || error <= f64::EPSILON * 16.0) {
        ctx.warn(format!(
            "The derivative with respect to {var} didn't reach its tolerance ({tol:e}): its estimated error is {} of the result.",
            relative(error, value)
        ));
    }
    let mut dims = out;
    for (d, v) in dims.iter_mut().zip(dx) {
        *d -= v;
    }
    Operand::new(V::R(Rational::from_number(shown(ctx, value, error))), unit(dims, unit_aware), dt::RATIONAL)
}

/// The result, unrounded; the outermost calculus call records the significant digits its
/// error estimate supports (at most 14), and the statement is shown to no more. Rounding the
/// value itself would be done in SI, and a conversion to the display unit would then show
/// noise in the last digit (5.99999999999933 lbf for 6 lbf).
fn shown(ctx: &Ctx, value: f64, error: f64) -> f64 {
    record_digits(ctx, value, error);
    value
}

/// Limit the statement's shown digits to what `error` supports (only outside other calculus
/// calls, whose own rounding would be noise to them).
pub(crate) fn record_digits(ctx: &Ctx, value: f64, error: f64) {
    if ctx.calculus_depth.get() == 0 {
        let digits = if value == 0.0 || !error.is_finite() || error <= 0.0 {
            14
        } else {
            (value.abs() / error).log10().floor().clamp(1.0, 14.0) as u32
        };
        let now = ctx.result_digits.get();
        ctx.result_digits.set(Some(now.map_or(digits, |n| n.min(digits))));
    }
}

/// Ridders' method (Numerical Recipes §5.7): central differences with steps shrinking by
/// 1.4, extrapolated to a zero step (Neville's table); stops when the error grows. The first
/// step is a tenth of |x|, or 0.1 (in SI) at zero.
fn ridders(f: &mut Integrand, x: f64) -> Result<(f64, f64, Dims), Operand> {
    const CON: f64 = 1.4;
    const CON2: f64 = CON * CON;
    const NTAB: usize = 10;
    const SAFE: f64 = 2.0;
    let mut h = if x != 0.0 { 0.1 * x.abs() } else { 0.1 };
    let mut a = [[0.0f64; NTAB]; NTAB];
    a[0][0] = (f.at(x + h)? - f.at(x - h)?) / (2.0 * h);
    let mut best = a[0][0];
    let mut err = f64::INFINITY;
    for i in 1..NTAB {
        h /= CON;
        a[0][i] = (f.at(x + h)? - f.at(x - h)?) / (2.0 * h);
        let mut fac = CON2;
        for j in 1..=i {
            a[j][i] = (a[j - 1][i] * fac - a[j - 1][i - 1]) / (fac - 1.0);
            fac *= CON2;
            let e = (a[j][i] - a[j - 1][i]).abs().max((a[j][i] - a[j - 1][i - 1]).abs());
            if e <= err {
                err = e;
                best = a[j][i];
            }
        }
        if (a[i][i] - a[i - 1][i - 1]).abs() >= SAFE * err {
            break;
        }
    }
    Ok((best, err, f.out.unwrap_or(ALL_ZEROS)))
}
