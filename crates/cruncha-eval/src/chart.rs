// SPDX-License-Identifier: GPL-3.0-or-later

//! Charts from calcs (ADR-0050): `plot(series, x, a, b[, options])`.
//!
//! The series are a quoted body evaluated with `x` bound: one expression (y against x), a
//! column of them (`[V(x); M(x)]`, each keeping its own unit), `curve(xs, ys)` for a curve
//! whose x is itself an expression of the variable (ε(σ) against σ), or `points(xs, ys)` for
//! data. The engine samples each curve adaptively from 64 even steps, bisecting where it bends
//! and finding each jump to a tiny fraction of the range, so a shear diagram's step at a
//! point load stays a step. The value keeps the samples in SI; the calc's display
//! (`= ?? kN, m`) chooses the axes' units when it is shown ([`display`]).

use std::collections::HashMap;
use std::sync::Arc;

use cruncha_units::{ALL_ZEROS, Dims, Rational};

use crate::error::{err_msg, err0};
use crate::eval::{Ctx, Scope};
use crate::value::{OUnit, Operand, V, Value, dt};

/// Even steps sampled first.
const START_STEPS: usize = 64;
/// How far (as a fraction of the plotted range) a curve may stray from a straight line
/// between samples.
const BEND: f64 = 0.002;
/// How deep bisection goes where a curve bends.
const MAX_DEPTH: u32 = 10;
/// The most samples one series takes.
const MAX_POINTS: usize = 4000;

/// What one series is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    /// y against the variable.
    Y,
    /// `curve(x, y)`: both expressions of the variable.
    Curve,
    /// `points(xs, ys)`: data.
    Points,
}

#[derive(Debug, Clone)]
pub(crate) struct SeriesData {
    pub kind: Kind,
    /// Its samples, in SI.
    pub points: Vec<[f64; 2]>,
    pub x_dims: Dims,
    pub y_dims: Dims,
    /// The units its values were stated in, when they were.
    pub x_stated: Option<String>,
    pub y_stated: Option<String>,
}

/// A chart as the engine keeps it: SI samples, and what is needed to draw it in any units.
#[derive(Debug, Clone)]
pub(crate) struct ChartData {
    pub var: String,
    pub series: Vec<SeriesData>,
    pub options: Options,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Options {
    pub log_x: bool,
    pub log_y: bool,
    pub from_zero: bool,
    pub markers: bool,
    /// Fixed y limits, in the y-axis's display unit.
    pub y_range: Option<[f64; 2]>,
}

/// A probe's request: the x (in the chart's display unit) and the calc's display units.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ProbeRequest {
    pub x: f64,
    pub units: Option<String>,
}

const OPTION_WORDS: &str = "log x, log y, from zero, markers, y <low> to <high>";

fn options(text: &str) -> Result<Options, String> {
    let mut o = Options::default();
    for word in text.split(',').map(str::trim).filter(|w| !w.is_empty()) {
        match word {
            "log x" => o.log_x = true,
            "log y" => o.log_y = true,
            "from zero" => o.from_zero = true,
            "markers" => o.markers = true,
            w if w.starts_with("y ") && w.contains(" to ") => {
                let (a, b) = w[2..].split_once(" to ").unwrap_or_default();
                match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
                    (Ok(a), Ok(b)) if a < b => o.y_range = Some([a, b]),
                    _ => return Err(format!("Error. “{w}”: give the limits as numbers in the y-axis's unit, low first: y 0 to 20.")),
                }
            }
            w => return Err(format!("Error. “{w}” isn't a chart option; the options are {OPTION_WORDS}.")),
        }
    }
    Ok(o)
}

/// `curve(x, y)` and `points(xs, ys)`: the series kinds, as tuples `plot` reads.
pub(crate) fn constructor(kind: &str, args: Vec<Operand>) -> Operand {
    if args.len() != 2 {
        return err_msg(format!("Error. {kind}(…) takes two arguments: {}.", if kind == "curve" { "curve(x, y), each an expression of the plot's variable" } else { "points(xs, ys), two vectors of the same length" }));
    }
    let mut items = vec![("kind".to_string(), Operand::string(kind))];
    for (k, o) in args.into_iter().enumerate() {
        items.push((k.to_string(), o));
    }
    Operand::new(V::Tuple(items), OUnit::Null, dt::TUPLE)
}

fn dims_of(o: &Operand, unit_aware: bool) -> Dims {
    if unit_aware { o.unit.get_expos().copied().unwrap_or(ALL_ZEROS) } else { ALL_ZEROS }
}

fn stated_of(o: &Operand) -> Option<String> {
    o.stated.as_ref().map(|s| s.name.clone()).or_else(|| o.unit.name().map(str::to_string)).filter(|n| !n.is_empty() && !n.starts_with('\\'))
}

fn number(o: &Operand, what: &str, unit_aware: bool) -> Result<(f64, Dims), Operand> {
    if o.dtype & dt::RATIONAL == 0 || o.dtype & (dt::MATRIX | dt::ROWVECTOR | dt::COLUMNVECTOR) != 0 {
        return Err(err_msg(format!("Error. {what} must be a number.")));
    }
    let base = match &o.value {
        V::Q(q) => q.1.r(),
        v => v.r(),
    };
    let x = base.to_f64();
    if !x.is_finite() {
        return Err(err_msg(format!("Error. {what} isn't a number.")));
    }
    Ok((x, dims_of(o, unit_aware)))
}

/// A vector's numbers in SI.
fn numbers(o: &Operand, what: &str, unit_aware: bool) -> Result<(Vec<f64>, Dims), Operand> {
    fn flat(v: &V, out: &mut Vec<f64>) {
        match v {
            V::A(items) => items.iter().for_each(|i| flat(i, out)),
            V::Q(q) => flat(&q.1, out),
            v => out.push(v.r().to_f64()),
        }
    }
    if o.dtype & dt::RATIONAL == 0 {
        return Err(err_msg(format!("Error. {what} must be numbers.")));
    }
    let mut out = Vec::new();
    match &o.value {
        V::Q(q) => flat(&q.1, &mut out),
        v => flat(v, &mut out),
    }
    if out.iter().any(|x| !x.is_finite()) {
        return Err(err_msg(format!("Error. {what} must be numbers.")));
    }
    Ok((out, dims_of(o, unit_aware)))
}

/// The series' values at one value of the variable.
struct Series<'s, 'a> {
    body: String,
    var: String,
    var_dims: Dims,
    scope: &'s mut Scope<'a>,
    ctx: &'s Ctx<'s>,
    unit_aware: bool,
    lib: Option<&'s HashMap<String, Value>>,
}

impl Series<'_, '_> {
    fn at(&mut self, t: f64) -> Result<Vec<Operand>, Operand> {
        let r = Rational::from_number(t);
        let quantity = self.unit_aware && self.var_dims.iter().any(|d| *d != 0.0);
        let value = if quantity {
            Value {
                name: Some(self.var.clone()),
                value: V::Q(Box::new((V::R(r.clone()), V::R(r)))),
                unit: OUnit::expos(self.var_dims),
                dtype: dt::RATIONAL | dt::QUANTITY,
                ..Default::default()
            }
        } else {
            Value { name: Some(self.var.clone()), value: V::R(r), unit: OUnit::zeros(), dtype: dt::RATIONAL, ..Default::default() }
        };
        self.scope.locals.insert(self.var.clone(), value);
        crate::ode::elements(&self.body, self.scope, self.ctx, self.unit_aware, self.lib).map_err(|o| {
            let msg = o.value.str().trim_end().to_string();
            err_msg(format!("{msg} (where {} is {})", self.var, cruncha_units::jsnum::to_string(t)))
        })
    }
}

fn kind_of(o: &Operand) -> Kind {
    match &o.value {
        V::Tuple(items) => match items.first().map(|(_, k)| k.value.str()) {
            Some("curve") => Kind::Curve,
            Some("points") => Kind::Points,
            _ => Kind::Y,
        },
        _ => Kind::Y,
    }
}

fn part(o: &Operand, k: usize) -> &Operand {
    match &o.value {
        V::Tuple(items) => &items[k + 1].1,
        _ => o,
    }
}

/// `plot(series, x, a, b[, options])` (ADR-0050 §1, §2).
pub(crate) fn plot(args: Vec<Operand>, scope: &mut Scope, ctx: &Ctx, unit_aware: bool, lib: Option<&HashMap<String, Value>>) -> Operand {
    if args.len() < 4 || args.len() > 5 {
        return err_msg("Error. plot takes the series, its variable, the start and the end, then options if any: plot(V(x), x, 0 'm', L).");
    }
    let Some(body) = crate::calculus::body_of(&args[0]) else { return err0("ERROR") };
    let var = args[1].value.str().to_string();
    if var.is_empty() {
        return err0("ERROR");
    }
    let (a, a_dims) = match number(&args[2], "The start", unit_aware) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (b, b_dims) = match number(&args[3], "The end", unit_aware) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if a_dims != b_dims {
        return err_msg(format!("Error. The start and end of {var} must be in the same kind of unit."));
    }
    if b <= a {
        return err_msg(format!("Error. The end of {var} must be above its start."));
    }
    let opts = match args.get(4) {
        Some(o) if o.dtype & dt::STRING != 0 => match options(o.value.str()) {
            Ok(o) => o,
            Err(e) => return err_msg(e),
        },
        Some(_) => return err_msg(format!("Error. A chart's options are words in quotes: \"log x, from zero\" ({OPTION_WORDS}).")),
        None => Options::default(),
    };
    let x_stated = stated_of(&args[2]);
    let saved = scope.locals.remove(&var);
    let out = sample_all(&body, &var, a, b, a_dims, x_stated, opts, scope, ctx, unit_aware, lib);
    scope.locals.remove(&var);
    if let Some(s) = saved {
        scope.locals.insert(var.clone(), s);
    }
    match out {
        Ok(data) => Operand::new(V::Chart(Arc::new(data)), OUnit::Null, dt::CHART),
        Err(e) => e,
    }
}

#[allow(clippy::too_many_arguments)]
fn sample_all(
    body: &str,
    var: &str,
    a: f64,
    b: f64,
    var_dims: Dims,
    x_stated: Option<String>,
    options: Options,
    scope: &mut Scope,
    ctx: &Ctx,
    unit_aware: bool,
    lib: Option<&HashMap<String, Value>>,
) -> Result<ChartData, Operand> {
    let mut s = Series { body: body.to_string(), var: var.to_string(), var_dims, scope, ctx, unit_aware, lib };
    // The first values say what each series is, and its units.
    let first = s.at(a)?;
    let mut series: Vec<SeriesData> = Vec::new();
    for (k, o) in first.iter().enumerate() {
        let what = format!("Series {}", k + 1);
        let data = match kind_of(o) {
            Kind::Points => {
                let (xs, xd) = numbers(part(o, 0), &format!("{what}'s x values"), unit_aware)?;
                let (ys, yd) = numbers(part(o, 1), &format!("{what}'s y values"), unit_aware)?;
                if xs.len() != ys.len() || xs.is_empty() {
                    return Err(err_msg(format!("Error. points(xs, ys) takes two vectors of the same length ({} and {} values).", xs.len(), ys.len())));
                }
                SeriesData {
                    kind: Kind::Points,
                    points: xs.into_iter().zip(ys).map(|(x, y)| [x, y]).collect(),
                    x_dims: xd,
                    y_dims: yd,
                    x_stated: stated_of(part(o, 0)),
                    y_stated: stated_of(part(o, 1)),
                }
            }
            Kind::Curve => {
                let (_, xd) = number(part(o, 0), &format!("{what}'s x"), unit_aware)?;
                let (_, yd) = number(part(o, 1), &format!("{what}'s y"), unit_aware)?;
                SeriesData { kind: Kind::Curve, points: Vec::new(), x_dims: xd, y_dims: yd, x_stated: stated_of(part(o, 0)), y_stated: stated_of(part(o, 1)) }
            }
            Kind::Y => {
                let (_, yd) = number(o, &what, unit_aware)?;
                SeriesData { kind: Kind::Y, points: Vec::new(), x_dims: var_dims, y_dims: yd, x_stated: x_stated.clone(), y_stated: stated_of(o) }
            }
        };
        series.push(data);
    }
    // Every series on one chart shares its axes.
    for (k, d) in series.iter().enumerate().skip(1) {
        if d.x_dims != series[0].x_dims {
            return Err(err_msg(format!("Error. Series {} has x in another kind of unit than series 1: one chart has one x-axis.", k + 1)));
        }
        if d.y_dims != series[0].y_dims {
            return Err(err_msg(format!("Error. Series {} is in another kind of unit than series 1: one chart has one y-axis.", k + 1)));
        }
    }
    let probing = s.ctx.probe.borrow().clone();
    if let Some(req) = probing {
        let r = probe(&mut s, &series, a, b, x_stated.as_deref(), &req);
        *s.ctx.probe_out.borrow_mut() = Some(r);
        return Ok(ChartData { var: var.to_string(), series, options });
    }
    // Sample the curves: even steps first, then bisect where a curve bends or jumps.
    let curves: Vec<usize> = (0..series.len()).filter(|k| series[*k].kind != Kind::Points).collect();
    if !curves.is_empty() {
        let n = series.len();
        let shape: Vec<(Kind, Dims, Dims)> = series.iter().map(|d| (d.kind, d.x_dims, d.y_dims)).collect();
        let mut point = |s: &mut Series, t: f64| -> Result<Vec<[f64; 2]>, Operand> {
            let vals = s.at(t)?;
            if vals.len() != n {
                return Err(err_msg("Error. The number of series changes along the variable."));
            }
            curves
                .iter()
                .map(|&k| {
                    let o = &vals[k];
                    let (kind, x_dims, y_dims) = shape[k];
                    match kind {
                        Kind::Curve if kind_of(o) == Kind::Curve => {
                            let (x, xd) = number(part(o, 0), "A curve's x", unit_aware)?;
                            let (y, yd) = number(part(o, 1), "A curve's y", unit_aware)?;
                            if xd != x_dims || yd != y_dims {
                                return Err(err_msg(format!("Error. Series {}'s unit changes along the variable.", k + 1)));
                            }
                            Ok([x, y])
                        }
                        Kind::Y if kind_of(o) == Kind::Y => {
                            let (y, yd) = number(o, "A series", unit_aware)?;
                            if yd != y_dims {
                                return Err(err_msg(format!("Error. Series {}'s unit changes along the variable.", k + 1)));
                            }
                            Ok([t, y])
                        }
                        _ => Err(err_msg(format!("Error. Series {} changes kind along the variable.", k + 1))),
                    }
                })
                .collect()
        };
        let ts: Vec<f64> = (0..=START_STEPS).map(|i| if i == START_STEPS { b } else { a + (b - a) * i as f64 / START_STEPS as f64 }).collect();
        let mut rows: Vec<(f64, Vec<[f64; 2]>)> = Vec::with_capacity(ts.len());
        for &t in &ts {
            rows.push((t, point(&mut s, t)?));
        }
        for (ci, &k) in curves.iter().enumerate() {
            let pts: Vec<(f64, [f64; 2])> = rows.iter().map(|(t, p)| (*t, p[ci])).collect();
            let scale = spans(&pts);
            let mut out: Vec<[f64; 2]> = vec![pts[0].1];
            for w in pts.windows(2) {
                refine(&mut s, &mut point, ci, w[0], w[1], scale, 0, b - a, &mut out)?;
                if out.len() > MAX_POINTS {
                    break;
                }
            }
            series[k].points = out;
        }
    }
    Ok(ChartData { var: var.to_string(), series, options })
}

/// `samples(series, x, a, b, n)` (ADR-0050 §5): the series at n even values of x from a to b,
/// as a data frame: x, then each series (a curve's x and y), each column in the unit its values
/// were stated in, else SI. Live like any calc: it follows the document's values.
pub(crate) fn samples(args: Vec<Operand>, entry: &str, scope: &mut Scope, ctx: &Ctx, unit_aware: bool, lib: Option<&HashMap<String, Value>>) -> Operand {
    if args.len() != 5 {
        return err_msg("Error. samples takes the series, its variable, the start, the end and how many values: samples(V(x), x, 0 'm', L, 21).");
    }
    let Some(body) = crate::calculus::body_of(&args[0]) else { return err0("ERROR") };
    let var = args[1].value.str().to_string();
    let (a, a_dims) = match number(&args[2], "The start", unit_aware) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (b, b_dims) = match number(&args[3], "The end", unit_aware) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let n = match number(&args[4], "How many values", unit_aware) {
        Ok((n, _)) if n.fract() == 0.0 && (2.0..=10000.0).contains(&n) => n as usize,
        Ok(_) => return err_msg("Error. samples takes 2 to 10000 values, a whole number."),
        Err(e) => return e,
    };
    if a_dims != b_dims || b <= a {
        return err_msg(format!("Error. The end of {var} must be above its start, in the same kind of unit."));
    }
    let var_stated = stated_of(&args[2]);
    let saved = scope.locals.remove(&var);
    let mut s = Series { body, var: var.clone(), var_dims: a_dims, scope, ctx, unit_aware, lib };
    let ts: Vec<f64> = (0..n).map(|i| if i + 1 == n { b } else { a + (b - a) * i as f64 / (n - 1) as f64 }).collect();
    let mut rows = Vec::with_capacity(n);
    let mut fail = None;
    for &t in &ts {
        match s.at(t) {
            Ok(v) => rows.push(v),
            Err(e) => {
                fail = Some(e);
                break;
            }
        }
    }
    s.scope.locals.remove(&var);
    if let Some(v) = saved {
        s.scope.locals.insert(var.clone(), v);
    }
    if let Some(e) = fail {
        return e;
    }
    // The calc's `= ?? y-unit, x-unit`, as for a chart: the x column(s) and the y columns.
    let (y_given, x_given) = match ctx.chart_units.borrow().as_deref().map(|u| u.split_once(',').map_or((u.trim().to_string(), String::new()), |(y, x)| (y.trim().to_string(), x.trim().to_string()))) {
        Some((y, x)) => (Some(y).filter(|s| !s.is_empty()), Some(x).filter(|s| !s.is_empty())),
        None => (None, None),
    };
    // A column: its name, its SI values and dimensions, and its unit: the one asked for, else
    // the one its values were stated in, else SI.
    let column = |name: String, si: Vec<f64>, dims: Dims, given: Option<&String>, stated: Option<String>| -> Result<Operand, Operand> {
        let plain = dims.iter().all(|d| *d == 0.0);
        // A column of the variable's kind (σ_t beside σ) takes the variable's unit before SI.
        let like_var = (dims == a_dims).then(|| var_stated.clone()).flatten();
        let unit = given.cloned().or(stated).or(like_var).or_else(|| crate::si_unit_name(&dims)).filter(|u| !u.is_empty() && !plain);
        let (unit_obj, f, g) = match &unit {
            Some(u) => {
                let un = ctx.unit(u)?;
                if un.expos.iter().zip(&dims).any(|(a, b)| (a - b).abs() > 1e-9) {
                    return Err(err_msg(format!("Error. {u} isn't a unit of the column {name}.")));
                }
                let (f, g) = (un.factor.to_f64(), un.gauge.to_f64());
                (OUnit::from_unit(&un), f, g)
            }
            None => (OUnit::Null, 1.0, 0.0),
        };
        let values: Vec<V> = si.iter().map(|x| V::R(Rational::from_number(x / f - g))).collect();
        // Plain numbers in the column's unit: the frame formats them as numbers.
        let mut o = Operand::new(V::A(values), unit_obj, dt::RATIONAL | dt::COLUMNVECTOR);
        o.name = Some(name);
        Ok(o)
    };
    let names = labels_of(entry, &var, rows[0].len()).0;
    let mut cols = Vec::new();
    let unique = |cols: &Vec<Operand>, n: String| if cols.iter().any(|c| c.name.as_deref() == Some(&n)) { format!("{n}_{}", cols.len() + 1) } else { n };
    let any_y = rows[0].iter().any(|o| kind_of(o) == Kind::Y);
    if any_y {
        match column(var.clone(), ts.clone(), a_dims, x_given.as_ref(), var_stated.clone()) {
            Ok(c) => cols.push(c),
            Err(e) => return e,
        }
    }
    for k in 0..rows[0].len() {
        let label = names.get(k).map(|n| column_name(n)).unwrap_or_else(|| format!("y{}", k + 1));
        let kind = kind_of(&rows[0][k]);
        if kind == Kind::Points {
            return err_msg("Error. samples takes curves, not points(…): the data are already values.");
        }
        let mut xs = Vec::with_capacity(n);
        let mut ys = Vec::with_capacity(n);
        let (mut xd, mut yd, mut xst, mut yst) = (ALL_ZEROS, ALL_ZEROS, None, None);
        for (i, row) in rows.iter().enumerate() {
            let o = &row[k];
            let r = if kind == Kind::Curve {
                (number(part(o, 0), "A curve's x", unit_aware), number(part(o, 1), "A curve's y", unit_aware))
            } else {
                (Ok((ts[i], a_dims)), number(o, "A series", unit_aware))
            };
            match r {
                (Ok((x, xdd)), Ok((y, ydd))) => {
                    xs.push(x);
                    ys.push(y);
                    if i == 0 {
                        (xd, yd) = (xdd, ydd);
                        xst = if kind == Kind::Curve { stated_of(part(o, 0)) } else { None };
                        yst = stated_of(if kind == Kind::Curve { part(o, 1) } else { o });
                    }
                }
                (Err(e), _) | (_, Err(e)) => return e,
            }
        }
        if kind == Kind::Curve {
            let xname = sources_of(entry, rows[0].len()).get(k).map(|p| column_name(&shorten(&p.1, &var))).unwrap_or_else(|| "x".into());
            let n = unique(&cols, xname);
            match column(n, xs, xd, x_given.as_ref(), xst) {
                Ok(c) => cols.push(c),
                Err(e) => return e,
            }
        }
        let n = unique(&cols, label);
        match column(n, ys, yd, y_given.as_ref(), yst) {
            Ok(c) => cols.push(c),
            Err(e) => return e,
        }
    }
    crate::dataframe::from_vectors(&cols, &ctx.format_spec, ctx)
}

/// The x and y spans of the first samples, to measure bends against.
fn spans(pts: &[(f64, [f64; 2])]) -> [f64; 2] {
    let span = |i: usize| {
        let lo = pts.iter().map(|p| p.1[i]).fold(f64::INFINITY, f64::min);
        let hi = pts.iter().map(|p| p.1[i]).fold(f64::NEG_INFINITY, f64::max);
        let d = hi - lo;
        if d > 0.0 && d.is_finite() { d } else { lo.abs().max(1e-300) }
    };
    [span(0), span(1)]
}

/// Bisect between two samples where the curve between them bends; a jump (a curve that stays
/// apart however close the samples) is found to a tiny fraction of the range and kept as its
/// two sides. Pushes the points after `p0` up to and including `p1`.
#[allow(clippy::too_many_arguments)]
fn refine(
    s: &mut Series,
    point: &mut impl FnMut(&mut Series, f64) -> Result<Vec<[f64; 2]>, Operand>,
    ci: usize,
    (t0, p0): (f64, [f64; 2]),
    (t1, p1): (f64, [f64; 2]),
    scale: [f64; 2],
    depth: u32,
    range: f64,
    out: &mut Vec<[f64; 2]>,
) -> Result<(), Operand> {
    let tm = 0.5 * (t0 + t1);
    let norm = |p: [f64; 2]| [p[0] / scale[0], p[1] / scale[1]];
    let gap = |a: [f64; 2], b: [f64; 2]| {
        let (a, b) = (norm(a), norm(b));
        (a[0] - b[0]).hypot(a[1] - b[1])
    };
    if depth >= MAX_DEPTH || out.len() > MAX_POINTS {
        // A step too wide to settle: if the curve still jumps here, find where.
        if gap(p0, p1) > 0.02 {
            return jump(s, point, ci, (t0, p0), (t1, p1), gap, range, out);
        }
        out.push(p1);
        return Ok(());
    }
    let pm = point(s, tm)?[ci];
    let mid = [0.5 * (p0[0] + p1[0]), 0.5 * (p0[1] + p1[1])];
    let bends = gap(pm, mid) > BEND;
    // A step much bigger than either half's share also needs a closer look.
    let uneven = gap(p0, p1) > 0.05 && (gap(p0, pm) > 0.9 * gap(p0, p1) || gap(pm, p1) > 0.9 * gap(p0, p1));
    if bends || uneven {
        refine(s, point, ci, (t0, p0), (tm, pm), scale, depth + 1, range, out)?;
        refine(s, point, ci, (tm, pm), (t1, p1), scale, depth + 1, range, out)?;
    } else {
        out.push(p1);
    }
    Ok(())
}

/// A jump between two close samples, narrowed by bisection to a billionth of the range: its
/// two sides are kept, so the line rises straight up at it.
#[allow(clippy::too_many_arguments)]
fn jump(
    s: &mut Series,
    point: &mut impl FnMut(&mut Series, f64) -> Result<Vec<[f64; 2]>, Operand>,
    ci: usize,
    (mut t0, mut p0): (f64, [f64; 2]),
    (mut t1, mut p1): (f64, [f64; 2]),
    gap: impl Fn([f64; 2], [f64; 2]) -> f64,
    range: f64,
    out: &mut Vec<[f64; 2]>,
) -> Result<(), Operand> {
    let (start, end) = ((t0, p0), (t1, p1));
    for _ in 0..80 {
        if t1 - t0 <= range * 1e-9 {
            break;
        }
        let tm = 0.5 * (t0 + t1);
        let pm = point(s, tm)?[ci];
        if gap(p0, pm) >= gap(pm, p1) {
            (t1, p1) = (tm, pm);
        } else {
            (t0, p0) = (tm, pm);
        }
    }
    // The sides of the jump, then on to where the step ended.
    if t0 > start.0 {
        out.push(p0);
    }
    out.push(p1);
    if t1 < end.0 {
        out.push(end.1);
    }
    Ok(())
}

/// The axes' units: (name, factor, gauge) for y, then x: the calc's `= ?? y, x`, else the units
/// the first series was stated in, else SI.
type AxisUnit = (String, f64, f64);
fn axis_units(first: &SeriesData, units: Option<&str>, ctx: &Ctx) -> Result<(AxisUnit, AxisUnit), String> {
    let (yu, xu) = match units.map(|u| u.split_once(',').map_or((u.trim(), ""), |(y, x)| (y.trim(), x.trim()))) {
        Some((y, x)) => (Some(y).filter(|s| !s.is_empty()), Some(x).filter(|s| !s.is_empty())),
        None => (None, None),
    };
    let pick = |given: Option<&str>, stated: Option<&String>, dims: &Dims, axis: &str| -> Result<(String, Rational, Rational), String> {
        let name = match given.map(str::to_string).or_else(|| stated.cloned()).or_else(|| crate::si_unit_name(dims)) {
            Some(n) => n,
            None => return Ok((String::new(), Rational::one(), Rational::zero())),
        };
        if name == "%" && dims.iter().all(|d| *d == 0.0) {
            return Ok(("%".into(), Rational::from_number(0.01), Rational::zero()));
        }
        let u = ctx.unit(&name).map_err(|e| e.value.str().trim().to_string())?;
        if u.expos.iter().zip(dims).any(|(a, b)| (a - b).abs() > 1e-9) {
            return Err(format!("Error. {name} isn't a unit of the chart's {axis}."));
        }
        Ok((name, u.factor, u.gauge))
    };
    let (yn, yf, yg) = pick(yu, first.y_stated.as_ref(), &first.y_dims, "y-axis")?;
    let (xn, xf, xg) = pick(xu, first.x_stated.as_ref(), &first.x_dims, "x-axis")?;
    Ok(((yn, yf.to_f64(), yg.to_f64()), (xn, xf.to_f64(), xg.to_f64())))
}

/// The series at the probe's x (ADR-0050 §4): a value of the variable's for y against it; for
/// a curve, the value of the variable where its x is the probe's (found between the even steps
/// that bracket it, by bisection); the slope by central differences.
fn probe(s: &mut Series, series: &[SeriesData], a: f64, b: f64, var_stated: Option<&str>, req: &ProbeRequest) -> Result<crate::Probe, String> {
    let first = series.first().ok_or("Error. A chart needs a series.")?;
    let ((yn, yf, yg), (xn, xf, xg)) = axis_units(first, req.units.as_deref(), s.ctx)?;
    let x_si = (req.x + xg) * xf;
    let dimensionless_x = first.x_dims.iter().all(|d| *d == 0.0);
    let slope_unit = if dimensionless_x { yn.clone() } else if yn.is_empty() { format!("1/{xn}") } else { format!("{yn}/{xn}") };
    // A slope in SI to the slope unit: y-unit per unit of x (dimensionless), else per x-unit.
    let slope_k = if dimensionless_x { 1.0 / yf } else { xf / yf };
    let (var_unit, vf, vg) = match var_stated.filter(|n| !n.is_empty()) {
        Some(n) => match s.ctx.unit(n) {
            Ok(u) => (n.to_string(), u.factor.to_f64(), u.gauge.to_f64()),
            Err(_) => (String::new(), 1.0, 0.0),
        },
        None => (String::new(), 1.0, 0.0),
    };
    let msg = |o: Operand| o.value.str().trim().to_string();
    let value = |s: &mut Series, t: f64, k: usize| -> Result<[f64; 2], String> {
        let vals = s.at(t).map_err(msg)?;
        let o = &vals[k];
        Ok(match kind_of(o) {
            Kind::Curve => [number(part(o, 0), "x", s.unit_aware).map_err(msg)?.0, number(part(o, 1), "y", s.unit_aware).map_err(msg)?.0],
            _ => [t, number(o, "y", s.unit_aware).map_err(msg)?.0],
        })
    };
    let h = (b - a) * 1e-6;
    let mut out = Vec::new();
    for (k, d) in series.iter().enumerate() {
        let t = match d.kind {
            Kind::Points => {
                let near = d.points.iter().min_by(|p, q| (p[0] - x_si).abs().total_cmp(&(q[0] - x_si).abs()));
                out.push(crate::ProbePoint { y: near.map(|p| p[1] / yf - yg), ..Default::default() });
                continue;
            }
            Kind::Y => (x_si >= a - h && x_si <= b + h).then_some(x_si.clamp(a, b)),
            Kind::Curve => {
                // The first even step whose x passes the probe's, then bisection.
                let n = 128;
                let ts: Vec<f64> = (0..=n).map(|i| a + (b - a) * i as f64 / n as f64).collect();
                let mut prev: Option<(f64, f64)> = None;
                let mut found = None;
                for &t in &ts {
                    let fx = value(s, t, k)?[0] - x_si;
                    if fx == 0.0 {
                        found = Some(t);
                        break;
                    }
                    if let Some((tp, fp)) = prev
                        && fp.signum() != fx.signum()
                    {
                        let (mut lo, mut hi, mut flo) = (tp, t, fp);
                        for _ in 0..80 {
                            let mid = 0.5 * (lo + hi);
                            let fm = value(s, mid, k)?[0] - x_si;
                            if fm.signum() == flo.signum() {
                                (lo, flo) = (mid, fm);
                            } else {
                                hi = mid;
                            }
                        }
                        found = Some(0.5 * (lo + hi));
                        break;
                    }
                    prev = Some((t, fx));
                }
                found
            }
        };
        let Some(t) = t else {
            out.push(crate::ProbePoint::default());
            continue;
        };
        let p = value(s, t, k)?;
        let (t0, t1) = ((t - h).max(a), (t + h).min(b));
        let (p0, p1) = (value(s, t0, k)?, value(s, t1, k)?);
        let slope = if d.kind == Kind::Curve { (p1[1] - p0[1]) / (p1[0] - p0[0]) } else { (p1[1] - p0[1]) / (t1 - t0) };
        let secant = p[1] / p[0];
        out.push(crate::ProbePoint {
            y: Some(p[1] / yf - yg),
            slope: slope.is_finite().then_some(slope * slope_k),
            secant: (secant.is_finite() && p[0] != 0.0).then_some(secant * slope_k),
            t: Some(t / vf - vg),
        });
    }
    Ok(crate::Probe { x: req.x, series: out, slope_unit: cruncha_lang::hurmet::check_for_numeric_subscript(&cruncha_lang::hurmet::unit_display(&slope_unit)), var_unit: cruncha_lang::hurmet::unit_display(&var_unit) })
}

/// The chart in display units (ADR-0050 §1): the calc's `= ?? y-unit, x-unit` (either may be
/// left out), else the units the values were stated in, else SI.
pub(crate) fn display(data: &ChartData, units: Option<&str>, entry: &str, ctx: &Ctx) -> Result<cruncha_chart::Chart, String> {
    let first = data.series.first().ok_or("Error. A chart needs a series.")?;
    let ((yn, yf, yg), (xn, xf, xg)) = axis_units(first, units, ctx)?;
    let (names, x_label, y_label) = labels_of(entry, &data.var, data.series.len());
    let sources = sources_of(entry, data.series.len());
    let series = data
        .series
        .iter()
        .enumerate()
        .map(|(k, s)| cruncha_chart::Series {
            label: names.get(k).cloned().unwrap_or_else(|| format!("series {}", k + 1)),
            points: s.points.iter().map(|p| [p[0] / xf - xg, p[1] / yf - yg]).collect(),
            markers: s.kind == Kind::Points || data.options.markers,
            source: if s.kind == Kind::Points { String::new() } else { sources.get(k).map(|p| p.0.clone()).unwrap_or_default() },
            x_source: if s.kind == Kind::Curve { sources.get(k).map(|p| p.1.clone()).unwrap_or_default() } else { String::new() },
        })
        .collect();
    let unit_text = |n: String| if n.is_empty() { n } else { cruncha_lang::hurmet::check_for_numeric_subscript(&cruncha_lang::hurmet::unit_display(&n)) };
    Ok(cruncha_chart::Chart {
        x: cruncha_chart::Axis { label: x_label, unit: unit_text(xn), log: data.options.log_x },
        y: cruncha_chart::Axis { label: y_label, unit: unit_text(yn), log: data.options.log_y },
        series,
        from_zero: data.options.from_zero,
        y_range: data.options.y_range,
        var: data.var.clone(),
    })
}

/// The series' names and the axes' labels, from the calc's source: `V(x)` is named V,
/// `curve(ε(σ), σ)` is σ against ε; an expression is named as written. One series names the
/// y-axis; several are told apart by the legend.
pub(crate) fn labels_of(entry: &str, var: &str, count: usize) -> (Vec<String>, String, String) {
    let Some((start, len)) = call_of(entry) else {
        return (Vec::new(), var.to_string(), String::new());
    };
    let args = split_top(&entry[start + len..], ',', true);
    let series_text = args.first().map(|s| s.trim()).unwrap_or_default();
    let elems: Vec<String> = match series_text.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        Some(inner) if split_top(inner, ';', false).len() > 1 => split_top(inner, ';', false),
        _ => vec![series_text.to_string()],
    };
    let short = |t: &str| shorten(t, var);
    let mut names = Vec::new();
    let mut x_label = var.to_string();
    for (i, e) in elems.iter().enumerate() {
        let e = e.trim();
        let inner = |p: &str| e.strip_prefix(p).and_then(|s| s.strip_suffix(')')).map(|s| split_top(s, ',', false));
        if let Some(parts) = inner("curve(").filter(|p| p.len() == 2) {
            if i == 0 {
                x_label = short(&parts[0]);
            }
            names.push(short(&parts[1]));
        } else if let Some(parts) = inner("points(").filter(|p| p.len() == 2) {
            names.push(short(&parts[1]));
        } else {
            names.push(short(e));
        }
    }
    names.truncate(count.max(1));
    // Several series: the axis names them all while that stays short (the legend tells them
    // apart by colour); a long list leaves the axis to its unit.
    let joined = names.join(", ");
    let y_label = if names.len() == 1 || joined.chars().count() <= 24 { joined } else { String::new() };
    (names, x_label, y_label)
}

/// Where the calc's `plot(` or `samples(` starts, and its length.
fn call_of(entry: &str) -> Option<(usize, usize)> {
    ["plot(", "samples("].iter().filter_map(|f| entry.find(f).map(|i| (i, f.len()))).min()
}

/// A series' name: `V(x, …)` (a function of the plot's variable) is V; else as written.
fn shorten(t: &str, var: &str) -> String {
    let t = t.trim();
    match t.split_once('(') {
        Some((f, rest))
            if rest.ends_with(')')
                && split_top(&rest[..rest.len() - 1], ',', false).first().is_some_and(|a| a == var)
                && !f.is_empty()
                && f.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '′') =>
        {
            f.to_string()
        }
        _ => t.to_string(),
    }
}

/// A table column's heading: a call's function name (`ε_t` for `ε_t(ε(σ, E, σ_y, n))`), else
/// the text as written.
fn column_name(t: &str) -> String {
    let t = t.trim();
    if let Some((f, rest)) = t.split_once('(')
        && !f.is_empty()
        && f.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '′')
        && closes_at_end(rest)
    {
        return f.to_string();
    }
    t.to_string()
}

/// Whether the parenthesis just before `rest` closes at its last character, and not sooner.
fn closes_at_end(rest: &str) -> bool {
    let mut depth = 1i32;
    let n = rest.chars().count();
    for (i, c) in rest.chars().enumerate() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return i + 1 == n;
        }
    }
    false
}

/// Each series' y and x as the calc's source writes them (x empty unless it is a curve).
fn sources_of(entry: &str, count: usize) -> Vec<(String, String)> {
    let Some((start, len)) = call_of(entry) else { return Vec::new() };
    let args = split_top(&entry[start + len..], ',', true);
    let text = args.first().map(|s| s.trim()).unwrap_or_default();
    let elems: Vec<String> = match text.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        Some(inner) if split_top(inner, ';', false).len() > 1 => split_top(inner, ';', false),
        _ => vec![text.to_string()],
    };
    elems
        .iter()
        .take(count)
        .map(|e| match e.strip_prefix("curve(").and_then(|s| s.strip_suffix(')')).map(|s| split_top(s, ',', false)) {
            Some(p) if p.len() == 2 => (p[1].clone(), p[0].clone()),
            _ => (e.clone(), String::new()),
        })
        .collect()
}

/// `text` split at `sep` outside brackets and quotes; `stop`: end at the closing bracket of
/// the call it is inside.
fn split_top(text: &str, sep: char, stop: bool) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut depth = 0i32;
    let mut quote = None::<char>;
    for c in text.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if matches!(c, '(' | '[' | '{') => depth += 1,
            None if matches!(c, ')' | ']' | '}') => {
                if depth == 0 && stop {
                    break;
                }
                depth -= 1;
            }
            None if c == sep && depth == 0 => {
                out.push(String::new());
                continue;
            }
            None => {}
        }
        out.last_mut().unwrap().push(c);
    }
    out.into_iter().map(|s| s.trim().to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_come_from_the_source() {
        let (n, x, y) = labels_of("shear = plot(V(x), x, 0 'm', L) = ?? kN, m", "x", 1);
        assert_eq!((n, x.as_str(), y.as_str()), (vec!["V".to_string()], "x", "V"));
        let (n, x, y) = labels_of("both = plot([curve(ε(σ), σ); curve(ε_t(σ), σ_t(σ))], σ, 0 'MPa', σ_max)", "σ", 2);
        assert_eq!((n, x.as_str(), y.as_str()), (vec!["σ".to_string(), "σ_t".to_string()], "ε", "σ, σ_t"));
        let (n, _, _) = labels_of("p = plot(R_A - P × x, x, 0, 1)", "x", 1);
        assert_eq!(n, ["R_A - P × x"]);
    }

    #[test]
    fn a_column_is_named_after_its_function() {
        assert_eq!(column_name("ε_t(ε(σ, E, σ_y, n))"), "ε_t");
        assert_eq!(column_name("σ_t(σ, ε(σ, E, σ_y, n))"), "σ_t");
        assert_eq!(column_name("f(a) + g(b)"), "f(a) + g(b)");
        assert_eq!(column_name("R_A - P × x"), "R_A - P × x");
    }

    #[test]
    fn options_are_words() {
        assert_eq!(options("log x, from zero").unwrap(), Options { log_x: true, from_zero: true, ..Default::default() });
        assert_eq!(options("y 0 to 20").unwrap().y_range, Some([0.0, 20.0]));
        assert!(options("logx").unwrap_err().contains("the options are"));
    }
}
