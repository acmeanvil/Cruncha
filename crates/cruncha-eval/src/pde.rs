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

/// A field u(x, t) on a uniform grid: the answer of `heat`.
#[derive(Debug)]
pub(crate) struct Field {
    names: [String; 2],
    dims: [Dims; 2],
    out_dims: Dims,
    x0: f64,
    x1: f64,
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
        let (it, st) = locate(t / self.t1, nt);
        let rows: Vec<f64> = it.iter().map(|&j| catmull([self.values[j][ix[0]], self.values[j][ix[1]], self.values[j][ix[2]], self.values[j][ix[3]]], sx)).collect();
        catmull([rows[0], rows[1], rows[2], rows[3]], st)
    }

    pub(crate) fn call(&self, args: Vec<Operand>, ctx: &Ctx, unit_aware: bool) -> Operand {
        let [a, b] = args.as_slice() else {
            return err_msg(format!("Error. A solution of heat takes {} and {}.", self.names[0], self.names[1]));
        };
        let mut v = [0.0; 2];
        for (k, o) in [a, b].into_iter().enumerate() {
            match real(o, &self.names[k], unit_aware) {
                Ok((x, d)) if !unit_aware || d == self.dims[k] => v[k] = x,
                Ok(_) => return err_msg(format!("Error. A solution of heat takes {} in the unit it was solved in.", self.names[k])),
                Err(e) => return e,
            }
        }
        let (lo, hi) = (self.x0.min(self.x1), self.x0.max(self.x1));
        let slack = 1e-12 * (hi - lo);
        if v[0] < lo - slack || v[0] > hi + slack {
            return err_msg(format!("Error. {} is outside the bar solved.", self.names[0]));
        }
        if v[1] < -1e-12 * self.t1 || v[1] > self.t1 * (1.0 + 1e-12) {
            return err_msg(format!("Error. {} is outside the time solved.", self.names[1]));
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
        "insulated" => 0,
        "flux" => 2,
        _ => 3,
    };
    if args.len() != want {
        let sig = match kind {
            "fixed" => "fixed(T_s)",
            "insulated" => "insulated()",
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
    alpha: String,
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

    fn alpha(&mut self, x: f64, t: f64) -> Result<f64, Operand> {
        let body = self.alpha.clone();
        let o = self.eval(&body, x, t)?;
        let want = sub(sub(self.dx_dims, ALL_ZEROS), sub(self.dt_dims, self.dx_dims));
        let a = self.number(&o, "α", Some(want))?;
        if a <= 0.0 {
            return Err(err_msg("Error. α must be positive."));
        }
        Ok(a)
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
            "insulated" => End::Ghost(0.0, 0.0),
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
            _ => return Err(err_msg("Error. An end of heat is fixed(…), insulated(), flux(q, k) or convection(h, T∞, k).")),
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
    let (Some(alpha), Some(start), Some(left), Some(right)) = (body_of(&args[0]), body_of(&args[6]), body_of(&args[7]), body_of(&args[8])) else {
        return err0("ERROR");
    };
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
    let tol = match tolerance(args.get(9), HEAT_TOLERANCE) {
        Ok(t) => t,
        Err(e) => return e,
    };
    let saved: Vec<(String, Option<Value>)> = [&x, &t].into_iter().map(|n| (n.clone(), scope.locals.remove(n))).collect();
    ctx.calculus_depth.set(ctx.calculus_depth.get() + 1);
    let solved = {
        let mut p = Problem { alpha, start, ends: [left, right], x: x.clone(), t: t.clone(), dx_dims: dx0, dt_dims: dt1, stated: None, out_dims: None, scope, ctx, unit_aware, lib };
        p.solve(x0, x1, t1, NX, NT).and_then(|coarse| Ok((coarse, p.solve(x0, x1, t1, 2 * NX, 2 * NT)?, p.out_dims.unwrap_or(ALL_ZEROS))))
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
        ctx.warn(format!("The solution of heat didn't reach its tolerance ({tol:e} of its range): its estimated error is {error:.1e}."));
    }
    let field = Arc::new(Field { names: [x.clone(), t.clone()], dims: [dx0, dt1], out_dims, x0, x1, t1, values: fine, error: error.max(1e-12), range });
    let udf = Udf {
        name: String::new(),
        parameters: vec![Parameter { name: x, default: None }, Parameter { name: t, default: None }],
        statements: Vec::new(),
        sampled: Some(crate::ode::Sampled::Field(field)),
    };
    Operand::new(V::Udf(Arc::new(udf)), OUnit::Null, dt::MODULE)
}
