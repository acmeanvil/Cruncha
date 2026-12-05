// SPDX-License-Identifier: GPL-3.0-or-later

//! Partial differential equations (ADR-0048 stage 2): the 1-D heat equation,
//! `T = heat(α, x, x0, x1, t, t1, T0, left, right[, tolerance])`, for u_t = α u_xx from t = 0.
//!
//! - α, the start T0 and the two ends are bodies evaluated with x and t bound, so each may
//!   vary along the bar or in time.
//! - An end is `fixed(T_s)`, `insulated()`, `flux(q, k)` (q into the bar, W/m², with the
//!   conductivity k) or `convection(h, T∞, k)`: the owner's choices (2026-12-04).
//! - The method is Crank–Nicolson on a uniform grid (second order in x and t), started with
//!   backward-Euler half steps (Rannacher) so a jump between a fixed end and the start
//!   temperature doesn't ring. The solve is repeated on a grid twice as fine in x and t; their
//!   difference estimates the error (Richardson), and the finer one is the answer.
//! - The answer is a function T(x, t) over the bar and the time solved, interpolated
//!   (Catmull–Rom in each variable) from the finer grid.

use std::collections::HashMap;
use std::sync::Arc;

use crate::calculus::{body_of, real, record_digits, tolerance};
use crate::error::{err_msg, err0};
use crate::eval::{Ctx, Scope, eval_rpn};
use crate::value::{OUnit, Operand, Parameter, Stated, Udf, V, Value, dt};
use cruncha_units::{ALL_ZEROS, Dims, Rational};

/// The relative tolerance of a field, unless one is given (of its range of values).
pub(crate) const HEAT_TOLERANCE: f64 = 1e-4;
/// The coarse grid: intervals along the bar and time steps (the fine one doubles both).
const NX: usize = 40;
const NT: usize = 200;
/// The most time steps of the coarse wave grid (the fine one has twice as many).
const MAX_WAVE_STEPS: usize = 4000;

/// A field u(x, t) on a uniform grid: the answer of `heat`.
#[derive(Debug)]
pub(crate) struct Field {
    names: [String; 2],
    dims: [Dims; 2],
    out_dims: Dims,
    x0: f64,
    x1: f64,
    /// The second variable's range: time from 0 (heat, wave), or y (poisson).
    t0: f64,
    t1: f64,
    /// values[j][i]: time step j, node i.
    values: Vec<Vec<f64>>,
    /// The estimated error, relative to the field's range.
    error: f64,
    range: f64,
}

/// Catmull–Rom through four samples at p0..p3, at s in [0, 1] between p1 and p2.
fn catmull(p: [f64; 4], s: f64) -> f64 {
    let s2 = s * s;
    let s3 = s2 * s;
    0.5 * (2.0 * p[1] + (p[2] - p[0]) * s + (2.0 * p[0] - 5.0 * p[1] + 4.0 * p[2] - p[3]) * s2 + (3.0 * (p[1] - p[2]) + p[3] - p[0]) * s3)
}

/// The cell and fraction of `u` (0..=n intervals), and the four sample indexes around it.
fn locate(u: f64, n: usize) -> ([usize; 4], f64) {
    let pos = (u * n as f64).clamp(0.0, n as f64);
    let i = (pos.floor() as usize).min(n - 1);
    let s = pos - i as f64;
    let at = |k: isize| (i as isize + k).clamp(0, n as isize) as usize;
    ([at(-1), at(0), at(1), at(2)], s)
}

impl Field {
    fn at(&self, x: f64, t: f64) -> f64 {
        let nx = self.values[0].len() - 1;
        let nt = self.values.len() - 1;
        let (ix, sx) = locate((x - self.x0) / (self.x1 - self.x0), nx);
        let (it, st) = locate((t - self.t0) / (self.t1 - self.t0), nt);
        let rows: Vec<f64> = it.iter().map(|&j| catmull([self.values[j][ix[0]], self.values[j][ix[1]], self.values[j][ix[2]], self.values[j][ix[3]]], sx)).collect();
        catmull([rows[0], rows[1], rows[2], rows[3]], st)
    }

    pub(crate) fn call(&self, args: Vec<Operand>, ctx: &Ctx, unit_aware: bool) -> Operand {
        let [a, b] = args.as_slice() else {
            return err_msg(format!("Error. This solution takes {} and {}.", self.names[0], self.names[1]));
        };
        let mut v = [0.0; 2];
        for (k, o) in [a, b].into_iter().enumerate() {
            match real(o, &self.names[k], unit_aware) {
                Ok((x, d)) if !unit_aware || d == self.dims[k] => v[k] = x,
                Ok(_) => return err_msg(format!("Error. This solution takes {} in the unit it was solved in.", self.names[k])),
                Err(e) => return e,
            }
        }
        let (lo, hi) = (self.x0.min(self.x1), self.x0.max(self.x1));
        let slack = 1e-12 * (hi - lo);
        if v[0] < lo - slack || v[0] > hi + slack {
            return err_msg(format!("Error. {} is outside the range solved.", self.names[0]));
        }
        let (lo, hi) = (self.t0.min(self.t1), self.t0.max(self.t1));
        let slack = 1e-12 * (hi - lo);
        if v[1] < lo - slack || v[1] > hi + slack {
            return err_msg(format!("Error. {} is outside the range solved.", self.names[1]));
        }
        let y = self.at(v[0], v[1]);
        // Digits from the error over the field's range, whatever the value's size (a
        // temperature in K is large next to the differences that matter).
        record_digits(ctx, self.range.max(f64::MIN_POSITIVE), self.range * self.error);
        let unit = if unit_aware { OUnit::expos(self.out_dims) } else { OUnit::zeros() };
        Operand::new(V::R(Rational::from_number(y)), unit, dt::RATIONAL)
    }
}

/// An end of the bar: `fixed(…)`, `insulated()`, `flux(…)`, `convection(…)`, as a tuple
/// (kind, then its values in SI with their dimensions).
pub(crate) fn condition(kind: &str, args: Vec<Operand>, unit_aware: bool) -> Operand {
    let want = match kind {
        "fixed" => 1,
        "insulated" | "free" => 0,
        "flux" => 2,
        _ => 3,
    };
    if args.len() != want {
        let sig = match kind {
            "fixed" => "fixed(T_s)",
            "insulated" => "insulated()",
            "free" => "free()",
            "flux" => "flux(q, k): the heat flux into the bar and the conductivity",
            _ => "convection(h, T∞, k): the film coefficient, the surroundings' temperature and the conductivity",
        };
        return err_msg(format!("Error. {sig}."));
    }
    let mut items = vec![("kind".to_string(), Operand::string(kind))];
    for (k, o) in args.into_iter().enumerate() {
        if o.dtype != dt::RATIONAL {
            return err_msg(format!("Error. The values of {kind}(…) are numbers."));
        }
        let _ = unit_aware;
        items.push((k.to_string(), o));
    }
    Operand::new(V::Tuple(items), OUnit::Null, dt::TUPLE)
}

/// An end as the solver uses it.
enum End {
    /// The value there.
    Fixed(f64),
    /// u_ghost = u_neighbour + c0 + c1 · u_end (insulated: 0, 0; flux and convection).
    Ghost(f64, f64),
}

struct Problem<'s, 'a> {
    /// α for heat, c for wave.
    alpha: String,
    wave: bool,
    /// The start velocity (wave).
    velocity: String,
    start: String,
    ends: [String; 2],
    x: String,
    t: String,
    dx_dims: Dims,
    dt_dims: Dims,
    stated: Option<Box<Stated>>,
    out_dims: Option<Dims>,
    scope: &'s mut Scope<'a>,
    ctx: &'s Ctx<'s>,
    unit_aware: bool,
    lib: Option<&'s HashMap<String, Value>>,
}

fn bind(scope: &mut Scope, name: &str, x: f64, dims: Dims, unit_aware: bool, stated: Option<Box<Stated>>) {
    let r = Rational::from_number(x);
    let value = if unit_aware && dims.iter().any(|d| *d != 0.0) {
        Value { name: Some(name.to_string()), value: V::Q(Box::new((V::R(r.clone()), V::R(r)))), unit: OUnit::expos(dims), dtype: dt::RATIONAL | dt::QUANTITY, stated, ..Default::default() }
    } else {
        Value { name: Some(name.to_string()), value: V::R(r), unit: OUnit::zeros(), dtype: dt::RATIONAL, ..Default::default() }
    };
    scope.locals.insert(name.to_string(), value);
}

fn sub(a: Dims, b: Dims) -> Dims {
    let mut c = a;
    for (x, y) in c.iter_mut().zip(b) {
        *x -= y;
    }
    c
}

impl Problem<'_, '_> {
    fn eval(&mut self, body: &str, x: f64, t: f64) -> Result<Operand, Operand> {
        bind(self.scope, &self.x.clone(), x, self.dx_dims, self.unit_aware, None);
        bind(self.scope, &self.t.clone(), t, self.dt_dims, self.unit_aware, None);
        let o = eval_rpn(body, self.scope, self.ctx, self.unit_aware, self.lib);
        if o.is_error() {
            let msg = o.value.str().trim_end().to_string();
            return Err(err_msg(format!("{msg} (where {} is {x} and {} is {t}, in SI)", self.x, self.t)));
        }
        Ok(o)
    }

    fn number(&self, o: &Operand, what: &str, want: Option<Dims>) -> Result<f64, Operand> {
        if o.dtype != dt::RATIONAL {
            return Err(err_msg(format!("Error. {what} must be a number.")));
        }
        let dims = if self.unit_aware { o.unit.get_expos().copied().unwrap_or(ALL_ZEROS) } else { ALL_ZEROS };
        if let Some(w) = want
            && self.unit_aware
            && dims != w
        {
            return Err(err_msg(format!("Error. {what} has the wrong kind of unit.")));
        }
        let v = o.value.r().to_f64();
        if !v.is_finite() {
            return Err(err_msg(format!("Error. {what} isn't a number.")));
        }
        Ok(v)
    }

    /// α for heat; c² for wave.
    fn alpha(&mut self, x: f64, t: f64) -> Result<f64, Operand> {
        let body = self.alpha.clone();
        let o = self.eval(&body, x, t)?;
        if self.wave {
            let c = self.number(&o, "c", Some(sub(self.dx_dims, self.dt_dims)))?;
            if c <= 0.0 {
                return Err(err_msg("Error. c must be positive."));
            }
            return Ok(c * c);
        }
        let want = sub(sub(self.dx_dims, ALL_ZEROS), sub(self.dt_dims, self.dx_dims));
        let a = self.number(&o, "α", Some(want))?;
        if a <= 0.0 {
            return Err(err_msg("Error. α must be positive."));
        }
        Ok(a)
    }

    fn velocity(&mut self, x: f64) -> Result<f64, Operand> {
        let body = self.velocity.clone();
        let o = self.eval(&body, x, 0.0)?;
        let want = self.out_dims.map(|d| sub(d, self.dt_dims));
        self.number(&o, "The start velocity", want)
    }

    /// A u at every node, with the ends' ghost nodes; `fixed` ends get 0.
    fn apply(u: &[f64], c2: &[f64], ends: &[End; 2], h: f64) -> Vec<f64> {
        let n = u.len() - 1;
        (0..=n)
            .map(|i| {
                let k2 = c2[i] / (h * h);
                if i == 0 || i == n {
                    let (k, nb) = if i == 0 { (0, u[1]) } else { (1, u[n - 1]) };
                    match ends[k] {
                        End::Fixed(_) => 0.0,
                        End::Ghost(c0, c1) => k2 * (2.0 * nb + c0 + (c1 - 2.0) * u[i]),
                    }
                } else {
                    k2 * (u[i - 1] - 2.0 * u[i] + u[i + 1])
                }
            })
            .collect()
    }

    /// The wave equation on n intervals and m steps, by the trapezoidal rule on (u, v):
    /// (I − τ²/4 A) u' = u + τ v + τ²/4 (A u + b'), v' = v + τ/2 (A u + A u').
    fn solve_wave(&mut self, x0: f64, x1: f64, t1: f64, n: usize, m: usize) -> Result<Vec<Vec<f64>>, Operand> {
        let h = (x1 - x0) / n as f64;
        let xs: Vec<f64> = (0..=n).map(|i| x0 + h * i as f64).collect();
        let mut u: Vec<f64> = xs.iter().map(|&x| self.start(x)).collect::<Result<_, _>>()?;
        let mut v: Vec<f64> = xs.iter().map(|&x| self.velocity(x)).collect::<Result<_, _>>()?;
        let c2_const = !self.alpha.contains(&format!("¿{}", self.t));
        let mut c2: Vec<f64> = xs.iter().map(|&x| self.alpha(x, 0.0)).collect::<Result<_, _>>()?;
        let tau = t1 / m as f64;
        let mut ends = [self.end(0, 0.0, h, x0)?, self.end(1, 0.0, h, x1)?];
        for (k, e) in ends.iter().enumerate() {
            if let End::Fixed(val) = e {
                u[if k == 0 { 0 } else { n }] = *val;
            }
        }
        let mut out = vec![u.clone()];
        for step in 1..=m {
            let t_new = tau * step as f64;
            let new_ends = [self.end(0, t_new, h, x0)?, self.end(1, t_new, h, x1)?];
            if !c2_const {
                c2 = xs.iter().map(|&x| self.alpha(x, t_new)).collect::<Result<_, _>>()?;
            }
            let au = Self::apply(&u, &c2, &ends, h);
            let q = tau * tau / 4.0;
            let (mut lower, mut diag, mut upper, mut rhs) = (vec![0.0; n + 1], vec![0.0; n + 1], vec![0.0; n + 1], vec![0.0; n + 1]);
            for i in 0..=n {
                let k2 = c2[i] / (h * h);
                if (i == 0 || i == n) && let End::Fixed(val) = new_ends[if i == 0 { 0 } else { 1 }] {
                    diag[i] = 1.0;
                    rhs[i] = val;
                    continue;
                }
                rhs[i] = u[i] + tau * v[i] + q * au[i];
                if i == 0 || i == n {
                    let k = if i == 0 { 0 } else { 1 };
                    let (c0, c1) = match new_ends[k] { End::Ghost(a, b) => (a, b), End::Fixed(_) => (0.0, 0.0) };
                    diag[i] = 1.0 - q * k2 * (c1 - 2.0);
                    if i == 0 { upper[i] = -q * k2 * 2.0 } else { lower[i] = -q * k2 * 2.0 }
                    rhs[i] += q * k2 * c0;
                    continue;
                }
                lower[i] = -q * k2;
                diag[i] = 1.0 + 2.0 * q * k2;
                upper[i] = -q * k2;
            }
            for i in 1..=n {
                let w = lower[i] / diag[i - 1];
                diag[i] -= w * upper[i - 1];
                rhs[i] -= w * rhs[i - 1];
            }
            let mut next = vec![0.0; n + 1];
            next[n] = rhs[n] / diag[n];
            for i in (0..n).rev() {
                next[i] = (rhs[i] - upper[i] * next[i + 1]) / diag[i];
            }
            if next.iter().any(|x| !x.is_finite()) {
                return Err(err_msg("Error. The solution of wave isn't a number: check c and the ends."));
            }
            let au_new = Self::apply(&next, &c2, &new_ends, h);
            for i in 0..=n {
                v[i] = if (i == 0 || i == n) && matches!(new_ends[if i == 0 { 0 } else { 1 }], End::Fixed(_)) {
                    // A held end moves as its value does (consistent with the trapezoidal rule).
                    2.0 * (next[i] - u[i]) / tau - v[i]
                } else {
                    v[i] + tau / 2.0 * (au[i] + au_new[i])
                };
            }
            u = next;
            ends = new_ends;
            out.push(u.clone());
        }
        Ok(out)
    }

    fn start(&mut self, x: f64) -> Result<f64, Operand> {
        let body = self.start.clone();
        let o = self.eval(&body, x, 0.0)?;
        if self.out_dims.is_none() {
            self.out_dims = Some(if self.unit_aware { o.unit.get_expos().copied().unwrap_or(ALL_ZEROS) } else { ALL_ZEROS });
            self.stated = o.stated.clone();
        }
        let want = self.out_dims;
        self.number(&o, "The start value", want)
    }

    /// End `k` (0: at x0, 1: at x1) at time t, for grid spacing h.
    fn end(&mut self, k: usize, t: f64, h: f64, at: f64) -> Result<End, Operand> {
        let body = self.ends[k].clone();
        let o = self.eval(&body, at, t)?;
        let V::Tuple(items) = &o.value else {
            return Err(err_msg("Error. An end of heat is fixed(…), insulated(), flux(q, k) or convection(h, T∞, k)."));
        };
        let kind = items.first().map(|(_, o)| o.value.str().to_string()).unwrap_or_default();
        let u = self.out_dims.unwrap_or(ALL_ZEROS);
        let val = |i: usize| items.get(i).map(|(_, o)| o.clone()).ok_or_else(|| err0("ERROR"));
        Ok(match kind.as_str() {
            "fixed" => End::Fixed(self.number(&val(1)?, "A fixed end's value", Some(u))?),
            "insulated" | "free" => End::Ghost(0.0, 0.0),
            "flux" => {
                let q = self.number(&val(1)?, "The flux", None)?;
                let kc = self.number(&val(2)?, "The conductivity", None)?;
                if self.unit_aware && sub(val(1)?.unit.get_expos().copied().unwrap_or(ALL_ZEROS), val(2)?.unit.get_expos().copied().unwrap_or(ALL_ZEROS)) != sub(u, self.dx_dims) {
                    return Err(err_msg("Error. flux(q, k): q / k must have the field's unit per the bar's length unit (W/m² over W/(m·K) is K/m)."));
                }
                End::Ghost(2.0 * h * q / kc, 0.0)
            }
            "convection" => {
                let hc = self.number(&val(1)?, "The film coefficient", None)?;
                let tinf = self.number(&val(2)?, "The surroundings' temperature", Some(u))?;
                let kc = self.number(&val(3)?, "The conductivity", None)?;
                if self.unit_aware && sub(val(1)?.unit.get_expos().copied().unwrap_or(ALL_ZEROS), val(3)?.unit.get_expos().copied().unwrap_or(ALL_ZEROS)) != sub(ALL_ZEROS, self.dx_dims) {
                    return Err(err_msg("Error. convection(h, T∞, k): h / k must be per the bar's length unit (W/(m²·K) over W/(m·K) is 1/m)."));
                }
                End::Ghost(2.0 * h * hc * tinf / kc, -2.0 * h * hc / kc)
            }
            _ => return Err(err_msg("Error. An end is fixed(…), insulated(), free(), flux(q, k) or convection(h, T∞, k).")),
        })
    }

    /// Solve on n intervals and m steps: u[j][i].
    fn solve(&mut self, x0: f64, x1: f64, t1: f64, n: usize, m: usize) -> Result<Vec<Vec<f64>>, Operand> {
        let h = (x1 - x0) / n as f64;
        let xs: Vec<f64> = (0..=n).map(|i| x0 + h * i as f64).collect();
        let mut u: Vec<f64> = xs.iter().map(|&x| self.start(x)).collect::<Result<_, _>>()?;
        let alpha_const = !self.alpha.contains(&format!("¿{}", self.t));
        let mut alpha: Vec<f64> = xs.iter().map(|&x| self.alpha(x, 0.0)).collect::<Result<_, _>>()?;
        // The steps: Rannacher's start (four backward-Euler quarter… half steps), then
        // Crank–Nicolson.
        let dt = t1 / m as f64;
        let mut plan: Vec<(f64, f64)> = vec![(dt / 2.0, 1.0); 4];
        plan.extend(std::iter::repeat_n((dt, 0.5), m - 2));
        let mut out = vec![u.clone()];
        let mut t = 0.0;
        let ends_now = |p: &mut Self, t: f64| -> Result<[End; 2], Operand> { Ok([p.end(0, t, h, x0)?, p.end(1, t, h, x1)?]) };
        let mut ends = ends_now(self, 0.0)?;
        // A fixed end holds its value from the start.
        for (k, e) in ends.iter().enumerate() {
            if let End::Fixed(v) = e {
                u[if k == 0 { 0 } else { n }] = *v;
            }
        }
        for (step, (tau, theta)) in plan.iter().enumerate() {
            let t_new = t + tau;
            let new_ends = ends_now(self, t_new)?;
            if !alpha_const {
                alpha = xs.iter().map(|&x| self.alpha(x, t_new)).collect::<Result<_, _>>()?;
            }
            // (I − θτA) u' = (I + (1−θ)τA) u + τ b, row by row; a tridiagonal system.
            let r = |i: usize| alpha[i] * tau / (h * h);
            let (mut lower, mut diag, mut upper, mut rhs) = (vec![0.0; n + 1], vec![0.0; n + 1], vec![0.0; n + 1], vec![0.0; n + 1]);
            for i in 0..=n {
                let ri = r(i);
                let (old_l, old_r) = (if i > 0 { u[i - 1] } else { 0.0 }, if i < n { u[i + 1] } else { 0.0 });
                if (i == 0 || i == n) && let End::Fixed(v) = new_ends[if i == 0 { 0 } else { 1 }] {
                    diag[i] = 1.0;
                    rhs[i] = v;
                    continue;
                }
                if i == 0 || i == n {
                    // Ghost node: A u_end = α (2 u_nb + c0 + (c1 − 2) u_end) / h².
                    let (nb_old, k) = if i == 0 { (old_r, 0) } else { (old_l, 1) };
                    let (c0_new, c1_new) = match new_ends[k] { End::Ghost(a, b) => (a, b), End::Fixed(_) => (0.0, 0.0) };
                    let (c0_old, c1_old) = match ends[k] { End::Ghost(a, b) => (a, b), End::Fixed(_) => (0.0, 0.0) };
                    diag[i] = 1.0 - theta * ri * (c1_new - 2.0);
                    if i == 0 { upper[i] = -theta * ri * 2.0 } else { lower[i] = -theta * ri * 2.0 }
                    rhs[i] = u[i] + (1.0 - theta) * ri * (2.0 * nb_old + c0_old + (c1_old - 2.0) * u[i]) + theta * ri * c0_new;
                    continue;
                }
                lower[i] = -theta * ri;
                diag[i] = 1.0 + 2.0 * theta * ri;
                upper[i] = -theta * ri;
                rhs[i] = u[i] + (1.0 - theta) * ri * (old_l - 2.0 * u[i] + old_r);
            }
            // Thomas' algorithm.
            for i in 1..=n {
                let w = lower[i] / diag[i - 1];
                diag[i] -= w * upper[i - 1];
                rhs[i] -= w * rhs[i - 1];
            }
            let mut next = vec![0.0; n + 1];
            next[n] = rhs[n] / diag[n];
            for i in (0..n).rev() {
                next[i] = (rhs[i] - upper[i] * next[i + 1]) / diag[i];
            }
            if next.iter().any(|v| !v.is_finite()) {
                return Err(err_msg("Error. The solution of heat isn't a number: check α and the ends."));
            }
            u = next;
            ends = new_ends;
            t = t_new;
            // The four half steps make the first two whole ones.
            if step == 0 || step == 2 {
                continue;
            }
            out.push(u.clone());
        }
        Ok(out)
    }
}

/// `heat(α, x, x0, x1, t, t1, T0, left, right[, tolerance])`.
pub(crate) fn heat(args: Vec<Operand>, scope: &mut Scope, ctx: &Ctx, unit_aware: bool, lib: Option<&HashMap<String, Value>>) -> Operand {
    if !(9..=10).contains(&args.len()) {
        return err_msg("Error. heat takes α, x, the bar's two ends, t, the end time, the start temperature and the two ends' conditions: heat(α, x, 0 'm', L, t, 600 's', 20 '°C', fixed(80 '°C'), insulated()).");
    }
    field(args, false, scope, ctx, unit_aware, lib)
}

/// `wave(c, x, x0, x1, t, t1, u0, v0, left, right[, tolerance])`.
pub(crate) fn wave(args: Vec<Operand>, scope: &mut Scope, ctx: &Ctx, unit_aware: bool, lib: Option<&HashMap<String, Value>>) -> Operand {
    if !(10..=11).contains(&args.len()) {
        return err_msg("Error. wave takes c, x, the two ends, t, the end time, the start displacement, the start velocity and the two ends' conditions: wave(c, x, 0 'm', L, t, 0.05 's', u_0, 0 'm/s', fixed(0 'm'), free()).");
    }
    field(args, true, scope, ctx, unit_aware, lib)
}

/// The shared driver: heat's arguments, or wave's (with the start velocity after the start).
fn field(args: Vec<Operand>, wave: bool, scope: &mut Scope, ctx: &Ctx, unit_aware: bool, lib: Option<&HashMap<String, Value>>) -> Operand {
    let o = usize::from(wave);
    let velocity = if wave { body_of(&args[7]) } else { Some(String::new()) };
    let (Some(alpha), Some(start), Some(velocity), Some(left), Some(right)) = (body_of(&args[0]), body_of(&args[6]), velocity, body_of(&args[7 + o]), body_of(&args[8 + o])) else {
        return err0("ERROR");
    };
    let name = if wave { "wave" } else { "heat" };
    let (x, t) = (args[1].value.str().to_string(), args[4].value.str().to_string());
    let ((x0, dx0), (x1, dx1), (t1, dt1)) = match (real(&args[2], "bar's start", unit_aware), real(&args[3], "bar's end", unit_aware), real(&args[5], "end time", unit_aware)) {
        (Ok(a), Ok(b), Ok(c)) => (a, b, c),
        (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return e,
    };
    if dx0 != dx1 {
        return err_msg("Error. The two ends of the bar must have the same kind of unit.");
    }
    if x1 == x0 || t1 <= 0.0 {
        return err_msg("Error. heat needs a bar of some length and an end time after 0.");
    }
    let tol = match tolerance(args.get(9 + o), HEAT_TOLERANCE) {
        Ok(t) => t,
        Err(e) => return e,
    };
    let saved: Vec<(String, Option<Value>)> = [&x, &t].into_iter().map(|n| (n.clone(), scope.locals.remove(n))).collect();
    ctx.calculus_depth.set(ctx.calculus_depth.get() + 1);
    let solved = {
        let mut p = Problem { alpha, wave, velocity, start, ends: [left, right], x: x.clone(), t: t.clone(), dx_dims: dx0, dt_dims: dt1, stated: None, out_dims: None, scope, ctx, unit_aware, lib };
        let steps = |p: &mut Problem| -> Result<usize, Operand> {
            if !wave {
                return Ok(NT);
            }
            // Enough steps that a wave crosses at most a grid interval per step, up to a cap.
            let c2 = p.alpha((x0 + x1) / 2.0, 0.0)?;
            let crossings = c2.sqrt() * t1 / ((x1 - x0).abs() / NX as f64);
            Ok((crossings.ceil() as usize).clamp(NT, MAX_WAVE_STEPS))
        };
        steps(&mut p).and_then(|m| {
            let solve = |p: &mut Problem, n, m| if wave { p.solve_wave(x0, x1, t1, n, m) } else { p.solve(x0, x1, t1, n, m) };
            let coarse = solve(&mut p, NX, m)?;
            let fine = solve(&mut p, 2 * NX, 2 * m)?;
            Ok((coarse, fine, p.out_dims.unwrap_or(ALL_ZEROS)))
        })
    };
    ctx.calculus_depth.set(ctx.calculus_depth.get() - 1);
    for (n, v) in saved {
        scope.locals.remove(&n);
        if let Some(v) = v {
            scope.locals.insert(n, v);
        }
    }
    let (coarse, fine, out_dims) = match solved {
        Ok(v) => v,
        Err(e) => return e,
    };
    // Richardson: the fine grid's error is about a third of the two grids' difference.
    let (mut lo, mut hi, mut diff) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64);
    for (j, row) in coarse.iter().enumerate() {
        for (i, v) in row.iter().enumerate() {
            let f = fine[2 * j][2 * i];
            diff = diff.max((v - f).abs());
            lo = lo.min(f);
            hi = hi.max(f);
        }
    }
    let range = (hi - lo).max(f64::MIN_POSITIVE);
    let error = diff / 3.0 / range;
    if error > tol {
        ctx.warn(format!("The solution of {name} didn't reach its tolerance ({tol:e} of its range): its estimated error is {error:.1e}."));
    }
    let field = Arc::new(Field { names: [x.clone(), t.clone()], dims: [dx0, dt1], out_dims, x0, x1, t0: 0.0, t1, values: fine, error: error.max(1e-12), range });
    let udf = Udf {
        name: String::new(),
        parameters: vec![Parameter { name: x, default: None }, Parameter { name: t, default: None }],
        statements: Vec::new(),
        sampled: Some(crate::ode::Sampled::Field(field)),
    };
    Operand::new(V::Udf(Arc::new(udf)), OUnit::Null, dt::MODULE)
}

// --- Laplace and Poisson in 2-D (ADR-0048 stage 3) -------------------------------------------

/// The coarse grid's intervals each way (the fine one doubles them).
const N2: usize = 32;

/// `poisson(f, x, x0, x1, y, y0, y1, left, right, bottom, top[, tolerance])`: ∇²u = f on a
/// rectangle. The five-point Laplacian with each edge's condition (ghost nodes for the
/// derivative ones), solved directly by banded elimination; the grid halved to estimate the
/// error. At a corner a fixed edge wins (two fixed edges: their mean).
pub(crate) fn poisson(args: Vec<Operand>, scope: &mut Scope, ctx: &Ctx, unit_aware: bool, lib: Option<&HashMap<String, Value>>) -> Operand {
    if !(11..=12).contains(&args.len()) {
        return err_msg("Error. poisson takes f, x, x's range, y, y's range and the four edges' conditions (left, right, bottom, top): poisson(0, x, 0 'm', 1 'm', y, 0 'm', 1 'm', fixed(0 '°C'), fixed(0 '°C'), fixed(0 '°C'), fixed(100 '°C')).");
    }
    let bodies: Option<Vec<String>> = [0, 7, 8, 9, 10].iter().map(|&k| body_of(&args[k])).collect();
    let Some(bodies) = bodies else { return err0("ERROR") };
    let (x, y) = (args[1].value.str().to_string(), args[4].value.str().to_string());
    let mut lim = [(0.0, ALL_ZEROS); 4];
    for (n, k) in [2, 3, 5, 6].into_iter().enumerate() {
        match real(&args[k], "range", unit_aware) {
            Ok(v) => lim[n] = v,
            Err(e) => return e,
        }
    }
    let ((x0, dx), (x1, dx1), (y0, dy), (y1, dy1)) = (lim[0], lim[1], lim[2], lim[3]);
    if dx != dx1 || dy != dy1 || (unit_aware && dx != dy) {
        return err_msg("Error. x and y and their ranges must have the same kind of unit.");
    }
    if x0 == x1 || y0 == y1 {
        return err_msg("Error. poisson needs a rectangle with some width and height.");
    }
    let tol = match tolerance(args.get(11), HEAT_TOLERANCE) {
        Ok(t) => t,
        Err(e) => return e,
    };
    let saved: Vec<(String, Option<Value>)> = [&x, &y].into_iter().map(|n| (n.clone(), scope.locals.remove(n))).collect();
    ctx.calculus_depth.set(ctx.calculus_depth.get() + 1);
    let solved = {
        let mut p = Problem {
            alpha: String::new(),
            wave: false,
            velocity: String::new(),
            start: String::new(),
            ends: [String::new(), String::new()],
            x: x.clone(),
            t: y.clone(),
            dx_dims: dx,
            dt_dims: dy,
            stated: None,
            out_dims: None,
            scope,
            ctx,
            unit_aware,
            lib,
        };
        solve_2d(&mut p, &bodies, [x0, x1, y0, y1], N2).and_then(|coarse| Ok((coarse, solve_2d(&mut p, &bodies, [x0, x1, y0, y1], 2 * N2)?, p.out_dims.unwrap_or(ALL_ZEROS))))
    };
    ctx.calculus_depth.set(ctx.calculus_depth.get() - 1);
    for (n, v) in saved {
        scope.locals.remove(&n);
        if let Some(v) = v {
            scope.locals.insert(n, v);
        }
    }
    let (coarse, fine, out_dims) = match solved {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (mut lo, mut hi, mut diff) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64);
    for (j, row) in coarse.iter().enumerate() {
        for (i, v) in row.iter().enumerate() {
            let f = fine[2 * j][2 * i];
            diff = diff.max((v - f).abs());
            lo = lo.min(f);
            hi = hi.max(f);
        }
    }
    let range = (hi - lo).max(f64::MIN_POSITIVE);
    let error = diff / 3.0 / range;
    if error > tol {
        ctx.warn(format!("The solution of poisson didn't reach its tolerance ({tol:e} of its range): its estimated error is {error:.1e}."));
    }
    let field = Arc::new(Field { names: [x.clone(), y.clone()], dims: [dx, dy], out_dims, x0, x1, t0: y0, t1: y1, values: fine, error: error.max(1e-12), range });
    let udf = Udf {
        name: String::new(),
        parameters: vec![Parameter { name: x, default: None }, Parameter { name: y, default: None }],
        statements: Vec::new(),
        sampled: Some(crate::ode::Sampled::Field(field)),
    };
    Operand::new(V::Udf(Arc::new(udf)), OUnit::Null, dt::MODULE)
}

fn dims_of(o: &Operand, unit_aware: bool) -> Dims {
    if unit_aware { o.unit.get_expos().copied().unwrap_or(ALL_ZEROS) } else { ALL_ZEROS }
}

/// One edge's condition at a point, as (fixed value, or ghost coefficients), learning the
/// field's unit from the first non-zero value that has it.
fn edge_at(p: &mut Problem, body: &str, x: f64, y: f64, h: f64) -> Result<End, Operand> {
    let o = p.eval(body, x, y)?;
    let V::Tuple(items) = &o.value else {
        return Err(err_msg("Error. An edge of poisson is fixed(…), insulated(), free(), flux(q, k) or convection(h, T∞, k)."));
    };
    let kind = items.first().map(|(_, o)| o.value.str().to_string()).unwrap_or_default();
    let val = |i: usize| items.get(i).map(|(_, o)| o.clone()).ok_or_else(|| err0("ERROR"));
    let learn = |p: &mut Problem, o: &Operand| -> Result<f64, Operand> {
        let v = o.value.r().to_f64();
        // A zero in any unit is zero: `fixed(0)` with a field in N/m.
        if v != 0.0 {
            match p.out_dims {
                None => p.out_dims = Some(dims_of(o, p.unit_aware)),
                Some(d) if p.unit_aware && d != dims_of(o, true) => return Err(err_msg("Error. An edge's value has the wrong kind of unit.")),
                _ => {}
            }
        }
        Ok(v)
    };
    Ok(match kind.as_str() {
        "fixed" => End::Fixed(learn(p, &val(1)?)?),
        "insulated" | "free" => End::Ghost(0.0, 0.0),
        "flux" => {
            let (q, k) = (val(1)?.value.r().to_f64(), val(2)?.value.r().to_f64());
            End::Ghost(2.0 * h * q / k, 0.0)
        }
        "convection" => {
            let hc = val(1)?.value.r().to_f64();
            let tinf = learn(p, &val(2)?)?;
            let k = val(3)?.value.r().to_f64();
            End::Ghost(2.0 * h * hc * tinf / k, -2.0 * h * hc / k)
        }
        _ => return Err(err_msg("Error. An edge of poisson is fixed(…), insulated(), free(), flux(q, k) or convection(h, T∞, k).")),
    })
}

/// ∇²u = f on n × n intervals: u[j][i] (row j along y).
fn solve_2d(p: &mut Problem, bodies: &[String], r: [f64; 4], n: usize) -> Result<Vec<Vec<f64>>, Operand> {
    let [x0, x1, y0, y1] = r;
    let (hx, hy) = ((x1 - x0) / n as f64, (y1 - y0) / n as f64);
    let w = n + 1;
    let idx = |i: usize, j: usize| j * w + i;
    let at = |i: usize, j: usize| (x0 + hx * i as f64, y0 + hy * j as f64);
    // The edges' conditions at their nodes: left (i = 0), right (i = n), bottom (j = 0), top.
    let mut edges: [Vec<End>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for k in 0..w {
        let (xl, yk) = at(0, k);
        edges[0].push(edge_at(p, &bodies[1], xl, yk, hx)?);
        edges[1].push(edge_at(p, &bodies[2], x1, yk, hx)?);
        let (xk, yb) = at(k, 0);
        edges[2].push(edge_at(p, &bodies[3], xk, yb, hy)?);
        edges[3].push(edge_at(p, &bodies[4], xk, y1, hy)?);
    }
    if edges.iter().all(|e| e.iter().all(|c| matches!(c, End::Ghost(_, c1) if *c1 == 0.0))) {
        return Err(err_msg("Error. poisson needs at least one edge that is fixed(…) or convection(…): with only insulated, free or flux edges the answer isn't unique."));
    }
    // f at every node, its unit checked against the field's.
    let mut f = vec![0.0; w * w];
    for j in 0..w {
        for i in 0..w {
            let (x, y) = at(i, j);
            let o = p.eval(&bodies[0], x, y)?;
            if o.dtype != dt::RATIONAL {
                return Err(err_msg("Error. f must be a number."));
            }
            let v = o.value.r().to_f64();
            if v != 0.0 && p.unit_aware {
                let want = p.out_dims.map(|d| sub(sub(d, p.dx_dims), p.dx_dims));
                match want {
                    None => p.out_dims = Some({
                        let mut d = dims_of(&o, true);
                        for (a, b) in d.iter_mut().zip(p.dx_dims) {
                            *a += 2.0 * b;
                        }
                        d
                    }),
                    Some(want) if want != dims_of(&o, true) => return Err(err_msg("Error. f has the wrong kind of unit: the field's unit per length squared.")),
                    _ => {}
                }
            }
            f[idx(i, j)] = v;
        }
    }
    // The banded system: row k, columns k − w ..= k + w, stored at band[k][c − k + w].
    let size = w * w;
    let bw = w;
    let mut band = vec![vec![0.0; 2 * bw + 1]; size];
    let mut rhs = vec![0.0; size];
    let fixed_at = |i: usize, j: usize| -> Option<f64> {
        let mut vals = Vec::new();
        if i == 0 && let End::Fixed(v) = edges[0][j] { vals.push(v) }
        if i == n && let End::Fixed(v) = edges[1][j] { vals.push(v) }
        if j == 0 && let End::Fixed(v) = edges[2][i] { vals.push(v) }
        if j == n && let End::Fixed(v) = edges[3][i] { vals.push(v) }
        (!vals.is_empty()).then(|| vals.iter().sum::<f64>() / vals.len() as f64)
    };
    for j in 0..w {
        for i in 0..w {
            let k = idx(i, j);
            if let Some(v) = fixed_at(i, j) {
                band[k][bw] = 1.0;
                rhs[k] = v;
                continue;
            }
            rhs[k] = f[k];
            let mut put = |col: usize, a: f64| band[k][col + bw - k] += a;
            // Along x: neighbours, or the ghost across an edge.
            let (ax, ay) = (1.0 / (hx * hx), 1.0 / (hy * hy));
            put(k, -2.0 * ax - 2.0 * ay);
            for (dir, edge_no, pos, along) in [(-1isize, 0usize, i, j), (1, 1, i, j)] {
                let at_edge = (dir < 0 && pos == 0) || (dir > 0 && pos == n);
                if at_edge {
                    let End::Ghost(c0, c1) = edges[edge_no][along] else { continue };
                    let nb = if dir < 0 { i + 1 } else { i - 1 };
                    put(idx(nb, j), ax);
                    put(k, ax * c1);
                    rhs[k] -= ax * c0;
                } else {
                    put(idx((i as isize + dir) as usize, j), ax);
                }
            }
            for (dir, edge_no, pos, along) in [(-1isize, 2usize, j, i), (1, 3, j, i)] {
                let at_edge = (dir < 0 && pos == 0) || (dir > 0 && pos == n);
                if at_edge {
                    let End::Ghost(c0, c1) = edges[edge_no][along] else { continue };
                    let nb = if dir < 0 { j + 1 } else { j - 1 };
                    put(idx(i, nb), ay);
                    put(k, ay * c1);
                    rhs[k] -= ay * c0;
                } else {
                    put(idx(i, (j as isize + dir) as usize), ay);
                }
            }
        }
    }
    // Banded Gaussian elimination (the matrix is diagonally dominant: no pivoting).
    for k in 0..size {
        let piv = band[k][bw];
        if piv == 0.0 || !piv.is_finite() {
            return Err(err_msg("Error. poisson's system can't be solved: check the edges."));
        }
        for r in k + 1..(k + bw + 1).min(size) {
            let a = band[r][k + bw - r];
            if a == 0.0 {
                continue;
            }
            let m = a / piv;
            for c in k..(k + bw + 1).min(size) {
                let v = band[k][c + bw - k];
                if v != 0.0 {
                    band[r][c + bw - r] -= m * v;
                }
            }
            rhs[r] -= m * rhs[k];
        }
    }
    let mut u = vec![0.0; size];
    for k in (0..size).rev() {
        let mut s = rhs[k];
        for c in k + 1..(k + bw + 1).min(size) {
            s -= band[k][c + bw - k] * u[c];
        }
        u[k] = s / band[k][bw];
    }
    if u.iter().any(|v| !v.is_finite()) {
        return Err(err_msg("Error. The solution of poisson isn't a number: check f and the edges."));
    }
    Ok((0..w).map(|j| u[j * w..(j + 1) * w].to_vec()).collect())
}
