// SPDX-License-Identifier: GPL-3.0-or-later

//! Ordinary differential equations (ADR-0048 stage 1):
//! `T = ode(rate, t, T, t0, T0, t1[, tolerance])`, and systems:
//! `x, v = ode([v; -k / m × x], t, [x; v], 0 's', [0.1 'm'; 0 'm/s'], 5 's')`.
//!
//! The parser quotes the rate and the start value as bodies and names the variable and the
//! unknowns. A vector of them is read element by element, each with its own unit (a calc
//! vector can't hold units), as a tuple. The solution is a function of the variable for each
//! unknown ([`Sampled`]): called like any function, it interpolates the steps the solver took
//! (Dormand–Prince's own dense output, so it is as accurate between steps as at them).
//!
//! The method is Dormand–Prince 5(4) with adaptive steps, written here as the calculus
//! methods are (no dependency; every rate comes from the engine's evaluator, so jsmath's
//! determinism carries over). Units follow from the mathematics: each rate must have its
//! unknown's unit over the variable's. Accuracy is estimated by solving again with a tolerance
//! a hundred times tighter; a solution short of its tolerance is kept with a warning, and a
//! value read from it is shown to the digits the estimate supports.

use std::collections::HashMap;
use std::sync::Arc;

use crate::calculus::{body_of, real, record_digits, tolerance};
use crate::error::{err_msg, err0};
use crate::eval::{Ctx, Scope, eval_rpn};
use crate::value::{OUnit, Operand, Parameter, Stated, Udf, V, Value, dt};
use cruncha_units::{ALL_ZEROS, Dims, Rational};

/// The relative tolerance of an ODE's solution, unless one is given.
pub(crate) const ODE_TOLERANCE: f64 = 1e-8;
/// The most steps one solve may take.
const MAX_STEPS: usize = 200_000;

// Dormand–Prince 5(4): nodes, stage weights, the error weights (5th minus 4th order) and the
// dense output weights (Hairer, Nørsett and Wanner, Solving ODEs I, the DOPRI5 code).
const C: [f64; 7] = [0.0, 1.0 / 5.0, 3.0 / 10.0, 4.0 / 5.0, 8.0 / 9.0, 1.0, 1.0];
const A: [[f64; 6]; 7] = [
    [0.0; 6],
    [1.0 / 5.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [3.0 / 40.0, 9.0 / 40.0, 0.0, 0.0, 0.0, 0.0],
    [44.0 / 45.0, -56.0 / 15.0, 32.0 / 9.0, 0.0, 0.0, 0.0],
    [19372.0 / 6561.0, -25360.0 / 2187.0, 64448.0 / 6561.0, -212.0 / 729.0, 0.0, 0.0],
    [9017.0 / 3168.0, -355.0 / 33.0, 46732.0 / 5247.0, 49.0 / 176.0, -5103.0 / 18656.0, 0.0],
    [35.0 / 384.0, 0.0, 500.0 / 1113.0, 125.0 / 192.0, -2187.0 / 6784.0, 11.0 / 84.0],
];
const E: [f64; 7] = [71.0 / 57600.0, 0.0, -71.0 / 16695.0, 71.0 / 1920.0, -17253.0 / 339200.0, 22.0 / 525.0, -1.0 / 40.0];
const D: [f64; 7] = [
    -12715105075.0 / 11282082432.0,
    0.0,
    87487479700.0 / 32700410799.0,
    -10690763975.0 / 1880347072.0,
    701980252875.0 / 199316789632.0,
    -1453857185.0 / 822651844.0,
    69997945.0 / 29380423.0,
];

/// A solved system: its steps, with each step's dense output, and what it is in.
#[derive(Debug)]
pub(crate) struct Solution {
    /// The variable's name and dimensions, and each unknown's.
    var: String,
    var_dims: Dims,
    dims: Vec<Dims>,
    /// Each step's start and size, and per unknown its five dense-output coefficients.
    starts: Vec<f64>,
    sizes: Vec<f64>,
    dense: Vec<Vec<[f64; 5]>>,
    /// The range solved, in the order given (t0 may be after t1).
    from: f64,
    to: f64,
    /// The estimated relative error (from the second solve).
    error: f64,
}

/// A solution as a function (ADR-0048 §3): one unknown of an ODE's [`Solution`], `x(t)`, or
/// a PDE's field, `T(x, t)`.
#[derive(Debug, Clone)]
pub(crate) enum Sampled {
    Ode { solution: Arc<Solution>, component: usize },
    Field(Arc<crate::pde::Field>),
}

impl Sampled {
    pub(crate) fn call(&self, args: Vec<Operand>, ctx: &Ctx, unit_aware: bool) -> Operand {
        match self {
            Sampled::Ode { solution, component } => call_ode(solution, *component, args, ctx, unit_aware),
            Sampled::Field(f) => f.call(args, ctx, unit_aware),
        }
    }
}

/// An ODE's unknown `component` at the variable's value `args[0]`.
fn call_ode(s: &Solution, component: usize, args: Vec<Operand>, ctx: &Ctx, unit_aware: bool) -> Operand {
    {
        let [arg] = args.as_slice() else {
            return err_msg(format!("Error. A solution of ode takes one value of {}.", s.var));
        };
        let (t, dims) = match real(arg, &s.var, unit_aware) {
            Ok(v) => v,
            Err(e) => return e,
        };
        if unit_aware && dims != s.var_dims {
            return err_msg(format!("Error. A solution of ode takes {} in the unit it was solved in.", s.var));
        }
        let (lo, hi) = if s.from <= s.to { (s.from, s.to) } else { (s.to, s.from) };
        let slack = 1e-12 * (hi - lo).abs().max(f64::MIN_POSITIVE);
        if t < lo - slack || t > hi + slack {
            return err_msg(format!("Error. {} is outside the range the equation was solved over.", s.var));
        }
        let y = s.at(t, component);
        record_digits(ctx, y, y.abs() * s.error);
        let unit = if unit_aware { OUnit::expos(s.dims[component]) } else { OUnit::zeros() };
        Operand::new(V::R(Rational::from_number(y)), unit, dt::RATIONAL)
    }
}

impl Solution {
    /// Unknown `k` at `t`, by the dense output of the step that holds it.
    fn at(&self, t: f64, k: usize) -> f64 {
        let forward = self.from <= self.to;
        // The step whose span holds t (steps run from `from` towards `to`).
        let idx = match self.starts.binary_search_by(|s| {
            let ord = s.partial_cmp(&t).unwrap_or(std::cmp::Ordering::Less);
            if forward { ord } else { ord.reverse() }
        }) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        }
        .min(self.starts.len() - 1);
        let h = self.sizes[idx];
        let s = if h == 0.0 { 0.0 } else { ((t - self.starts[idx]) / h).clamp(0.0, 1.0) };
        let s1 = 1.0 - s;
        let r = &self.dense[idx][k];
        r[0] + s * (r[1] + s1 * (r[2] + s * (r[3] + s1 * r[4])))
    }
}

/// The values a quoted body gives: one, or each element of a column vector literal (which
/// is evaluated as a tuple, so each element keeps its own unit).
pub(crate) fn elements(body: &str, scope: &mut Scope, ctx: &Ctx, unit_aware: bool, lib: Option<&HashMap<String, Value>>) -> Result<Vec<Operand>, Operand> {
    let toks: Vec<&str> = body.split('\u{a0}').collect();
    let rpn = match toks.as_slice() {
        [front @ .., "matrix", n, "1"] if n.parse::<usize>().is_ok_and(|n| n > 1) => format!("{}\u{a0}tuple\u{a0}{n}", front.join("\u{a0}")),
        _ => body.to_string(),
    };
    let o = eval_rpn(&rpn, scope, ctx, unit_aware, lib);
    if o.is_error() {
        return Err(o);
    }
    Ok(match o.value {
        V::Tuple(t) if rpn.ends_with(|c: char| c.is_ascii_digit()) && rpn.contains("\u{a0}tuple\u{a0}") => t.into_iter().map(|(_, o)| o).collect(),
        _ => vec![o],
    })
}

fn number(o: &Operand, what: &str, unit_aware: bool) -> Result<(f64, Dims), Operand> {
    if o.dtype != dt::RATIONAL {
        return Err(err_msg(format!("Error. {what} must be a number.")));
    }
    let x = o.value.r().to_f64();
    if !x.is_finite() {
        return Err(err_msg(format!("Error. {what} isn't a number.")));
    }
    let dims = if unit_aware { o.unit.get_expos().copied().unwrap_or(ALL_ZEROS) } else { ALL_ZEROS };
    Ok((x, dims))
}

/// The system's rates as a function of the variable and the unknowns (in SI).
struct Rates<'s, 'a> {
    body: String,
    var: String,
    names: Vec<String>,
    var_dims: Dims,
    dims: Vec<Dims>,
    /// The unit each unknown's start value was stated in (°C): the unknown is bound in it, so
    /// `T - T_a` is a difference of two temperatures, as for a document value.
    stated: Vec<Option<Box<Stated>>>,
    scope: &'s mut Scope<'a>,
    ctx: &'s Ctx<'s>,
    unit_aware: bool,
    lib: Option<&'s HashMap<String, Value>>,
    checked: bool,
}

fn bind(scope: &mut Scope, name: &str, x: f64, dims: Dims, unit_aware: bool, stated: Option<Box<Stated>>) {
    let r = Rational::from_number(x);
    let quantity = unit_aware && dims.iter().any(|d| *d != 0.0);
    let value = if quantity {
        Value {
            name: Some(name.to_string()),
            value: V::Q(Box::new((V::R(r.clone()), V::R(r)))),
            unit: OUnit::expos(dims),
            dtype: dt::RATIONAL | dt::QUANTITY,
            stated: stated.map(|mut s| {
                s.scaled = false;
                s
            }),
            ..Default::default()
        }
    } else {
        Value { name: Some(name.to_string()), value: V::R(r), unit: OUnit::zeros(), dtype: dt::RATIONAL, ..Default::default() }
    };
    scope.locals.insert(name.to_string(), value);
}

impl Rates<'_, '_> {
    fn eval(&mut self, t: f64, y: &[f64]) -> Result<Vec<f64>, Operand> {
        bind(self.scope, &self.var, t, self.var_dims, self.unit_aware, None);
        for (k, name) in self.names.iter().enumerate() {
            bind(self.scope, name, y[k], self.dims[k], self.unit_aware, self.stated[k].clone());
        }
        let out = elements(&self.body, self.scope, self.ctx, self.unit_aware, self.lib)?;
        if out.len() != self.names.len() {
            return Err(err_msg(format!(
                "Error. ode has {} unknowns and {} rates: give one rate per unknown.",
                self.names.len(),
                out.len()
            )));
        }
        let mut rates = Vec::with_capacity(out.len());
        for (k, o) in out.iter().enumerate() {
            let (r, dims) = number(o, &format!("The rate of {}", self.names[k]), self.unit_aware)?;
            if !self.checked && self.unit_aware {
                let mut want = self.dims[k];
                for (w, v) in want.iter_mut().zip(self.var_dims) {
                    *w -= v;
                }
                if dims != want {
                    return Err(err_msg(format!(
                        "Error. The rate of {} must have {}'s unit per {}'s unit.",
                        self.names[k], self.names[k], self.var
                    )));
                }
            }
            if !r.is_finite() {
                return Err(err_msg(format!("Error. The rate of {} isn't a number where {} is {t}.", self.names[k], self.var)));
            }
            rates.push(r);
        }
        self.checked = true;
        Ok(rates)
    }
}

/// Integrate from `t0` to `t1` (either way) with relative tolerance `rtol`; the steps and
/// their dense output.
#[allow(clippy::type_complexity)]
fn dopri5(f: &mut Rates, t0: f64, y0: &[f64], t1: f64, rtol: f64) -> Result<(Vec<f64>, Vec<f64>, Vec<Vec<[f64; 5]>>, Vec<f64>), Operand> {
    let n = y0.len();
    let span = t1 - t0;
    let dir = if span < 0.0 { -1.0 } else { 1.0 };
    let k0 = f.eval(t0, y0)?;
    // Each unknown's own scale: its start, or how far its rate would take it over the span.
    let scale: Vec<f64> = (0..n).map(|i| y0[i].abs().max(k0[i].abs() * span.abs()).max(f64::MIN_POSITIVE)).collect();
    let (mut starts, mut sizes, mut dense) = (Vec::new(), Vec::new(), Vec::new());
    let (mut t, mut y, mut k1) = (t0, y0.to_vec(), k0);
    if span == 0.0 {
        return Ok((vec![t0], vec![0.0], vec![y.iter().map(|v| [*v, 0.0, 0.0, 0.0, 0.0]).collect()], y));
    }
    let mut h = dir * span.abs() / 100.0;
    let mut steps = 0;
    let mut k = vec![vec![0.0; n]; 7];
    while dir * (t1 - t) > 1e-14 * span.abs() {
        steps += 1;
        if steps > MAX_STEPS {
            return Err(err_msg("Error. ode took too many steps: the equation may be stiff, or its solution may grow without bound."));
        }
        if dir * (t + h - t1) > 0.0 {
            h = t1 - t;
        }
        k[0].clone_from(&k1);
        for s in 1..7 {
            let ys: Vec<f64> = (0..n).map(|i| y[i] + h * (0..s).map(|j| A[s][j] * k[j][i]).sum::<f64>()).collect();
            k[s] = f.eval(t + C[s] * h, &ys)?;
        }
        let y_new: Vec<f64> = (0..n).map(|i| y[i] + h * (0..6).map(|j| A[6][j] * k[j][i]).sum::<f64>()).collect();
        let err = ((0..n)
            .map(|i| {
                let e = h * (0..7).map(|j| E[j] * k[j][i]).sum::<f64>();
                let sc = rtol * (scale[i] + y[i].abs().max(y_new[i].abs()));
                (e / sc).powi(2)
            })
            .sum::<f64>()
            / n as f64)
            .sqrt();
        if err <= 1.0 || h.abs() < 1e-14 * span.abs() {
            let mut coeffs = Vec::with_capacity(n);
            for i in 0..n {
                let ydiff = y_new[i] - y[i];
                let bspl = h * k[0][i] - ydiff;
                coeffs.push([
                    y[i],
                    ydiff,
                    bspl,
                    ydiff - h * k[6][i] - bspl,
                    h * (0..7).map(|j| D[j] * k[j][i]).sum::<f64>(),
                ]);
            }
            starts.push(t);
            sizes.push(h);
            dense.push(coeffs);
            t += h;
            y = y_new;
            k1.clone_from(&k[6]);
        }
        let fac = if err == 0.0 { 5.0 } else { (0.9 * err.powf(-0.2)).clamp(0.2, 5.0) };
        h *= fac;
    }
    Ok((starts, sizes, dense, y))
}

/// `ode(rate, t, unknowns, t0, start, t1[, tolerance])`.
pub(crate) fn ode(args: Vec<Operand>, scope: &mut Scope, ctx: &Ctx, unit_aware: bool, lib: Option<&HashMap<String, Value>>) -> Operand {
    if !(6..=7).contains(&args.len()) {
        return err_msg("Error. ode takes the rate, its variable, the unknown, the start, the start value and the end: ode(-k × (T - T_a), t, T, 0 's', 90 '°C', 600 's').");
    }
    let Some(rate) = body_of(&args[0]) else { return err0("ERROR") };
    let var = args[1].value.str().to_string();
    let names: Vec<String> = args[2].value.str().split(',').map(str::to_string).collect();
    let Some(start_body) = body_of(&args[4]) else { return err0("ERROR") };
    let ((t0, dt0), (t1, dt1)) = match (real(&args[3], "start", unit_aware), real(&args[5], "end", unit_aware)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return e,
    };
    if dt0 != dt1 {
        return err_msg(format!("Error. The start and the end of {var} must have the same kind of unit."));
    }
    let tol = match tolerance(args.get(6), ODE_TOLERANCE) {
        Ok(t) => t,
        Err(e) => return e,
    };
    let starts = match elements(&start_body, scope, ctx, unit_aware, lib) {
        Ok(s) => s,
        Err(e) => return e,
    };
    if starts.len() != names.len() {
        return err_msg(format!("Error. ode has {} unknowns and {} start values: give one each.", names.len(), starts.len()));
    }
    let mut y0 = Vec::new();
    let mut dims = Vec::new();
    for (k, o) in starts.iter().enumerate() {
        match number(o, &format!("The start value of {}", names[k]), unit_aware) {
            Ok((v, d)) => {
                y0.push(v);
                dims.push(d);
            }
            Err(e) => return e,
        }
    }
    // The unknowns and the variable are the call's own while it solves.
    let saved: Vec<(String, Option<Value>)> = std::iter::once(&var).chain(&names).map(|n| (n.clone(), scope.locals.remove(n))).collect();
    ctx.calculus_depth.set(ctx.calculus_depth.get() + 1);
    let solved = {
        let stated: Vec<Option<Box<Stated>>> = starts.iter().map(|o| o.stated.clone()).collect();
        let mut f = Rates { body: rate, var: var.clone(), names: names.clone(), var_dims: dt0, dims: dims.clone(), stated, scope, ctx, unit_aware, lib, checked: false };
        dopri5(&mut f, t0, &y0, t1, tol).and_then(|first| {
            // The same, a hundred times tighter: their difference at the end estimates the error.
            let fine = dopri5(&mut f, t0, &y0, t1, tol / 100.0)?;
            Ok((first, fine.3))
        })
    };
    ctx.calculus_depth.set(ctx.calculus_depth.get() - 1);
    for (n, v) in saved {
        scope.locals.remove(&n);
        if let Some(v) = v {
            scope.locals.insert(n, v);
        }
    }
    let ((starts_t, sizes, dense, end), fine_end) = match solved {
        Ok(v) => v,
        Err(e) => return e,
    };
    let error = (0..end.len())
        .map(|i| (end[i] - fine_end[i]).abs() / fine_end[i].abs().max(y0[i].abs()).max(f64::MIN_POSITIVE))
        .fold(0.0, f64::max);
    if error > tol * 10.0 {
        ctx.warn(format!("The solution of ode didn't reach its tolerance ({tol:e}): its estimated error is {error:.1e}."));
    }
    let solution = Arc::new(Solution { var: var.clone(), var_dims: dt0, dims, starts: starts_t, sizes, dense, from: t0, to: t1, error: error.max(tol) });
    let function = |k: usize| {
        let udf = Udf {
            name: names[k].clone(),
            parameters: vec![Parameter { name: var.clone(), default: None }],
            statements: Vec::new(),
            sampled: Some(Sampled::Ode { solution: solution.clone(), component: k }),
        };
        Operand::new(V::Udf(Arc::new(udf)), OUnit::Null, dt::MODULE)
    };
    if names.len() == 1 {
        return function(0);
    }
    let t = (0..names.len()).map(|k| (k.to_string(), function(k))).collect();
    Operand::new(V::Tuple(t), OUnit::Null, dt::TUPLE)
}
