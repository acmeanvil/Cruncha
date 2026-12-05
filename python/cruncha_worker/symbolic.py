# SPDX-License-Identifier: GPL-3.0-or-later
"""Symbolic results for calcs (ADR-0046 §2, §3; ADR-0047 §1): ``symbolic(…)``.

The app sends an expression as a tree, never as text. Every node is built here from an
allowlist, so nothing the document says is ever parsed or run: ``sympify``, ``parse_expr``,
``lambdify`` and ``eval`` are not used (the worker's tests check this file for them). The
answer goes back the same way, as a tree of allowlisted nodes; the app writes the calc.

A tree node is one of:

- ``{"n": "p/q"}``: an exact rational number;
- ``{"s": "name"}``: a symbol (a document value, a function's parameter, a bound variable,
  or a quantity the app stands in for);
- ``{"c": "pi" | "e" | "j"}``: a constant;
- ``{"f": name, "a": [nodes]}``: an operator or a function, from ``OPERATORS``,
  ``FUNCTIONS`` and ``OPERATIONS``.

Symbols are real (ADR-0046 §3; assumptions such as "positive" come later).
"""

from fractions import Fraction

import sympy
from sympy import Abs, E, I, Integer, Pow, Rational, Symbol, pi

# Elementwise maths: name -> callable building the SymPy node.
FUNCTIONS = {
    "sin": sympy.sin,
    "cos": sympy.cos,
    "tan": sympy.tan,
    "sec": sympy.sec,
    "csc": sympy.csc,
    "cot": sympy.cot,
    "asin": sympy.asin,
    "acos": sympy.acos,
    "atan": sympy.atan,
    "sinh": sympy.sinh,
    "cosh": sympy.cosh,
    "tanh": sympy.tanh,
    "asinh": sympy.asinh,
    "acosh": sympy.acosh,
    "atanh": sympy.atanh,
    "exp": sympy.exp,
    "ln": sympy.log,
    "log10": lambda x: sympy.log(x, 10),
    "log2": lambda x: sympy.log(x, 2),
    "sqrt": sympy.sqrt,
    "abs": Abs,
}

OPERATORS = {
    "+": lambda a, b: a + b,
    "-": lambda a, b: a - b,
    "*": lambda a, b: a * b,
    "/": lambda a, b: a / b,
    "^": lambda a, b: Pow(a, b),
    "neg": lambda a: -a,
    "==": lambda a, b: sympy.Eq(a, b),
}

# What a symbolic(…) call asks for. Each takes the built arguments.
OPERATIONS = ("derivative", "integral", "simplify", "expand", "factor", "limit", "series", "substitute", "solve")

CONSTANTS = {"pi": pi, "e": E, "j": I}


class Unsupported(ValueError):
    """The expression or the answer has something the calc language can't carry."""


def _symbol(name, symbols):
    if name not in symbols:
        symbols[name] = Symbol(name, real=True)
    return symbols[name]


def build(node, symbols):
    """A SymPy expression from a tree node (allowlisted constructors only)."""
    if not isinstance(node, dict):
        raise Unsupported("a malformed expression")
    if "n" in node:
        f = Fraction(str(node["n"]))
        return Rational(f.numerator, f.denominator)
    if "s" in node:
        return _symbol(str(node["s"]), symbols)
    if "c" in node:
        c = CONSTANTS.get(node["c"])
        if c is None:
            raise Unsupported(f"the constant {node['c']}")
        return c
    name = node.get("f")
    args = node.get("a", [])
    if name in OPERATIONS:
        return _operation(name, args, symbols)
    built = [build(a, symbols) for a in args]
    if name in OPERATORS:
        return OPERATORS[name](*built)
    if name in FUNCTIONS:
        return FUNCTIONS[name](*built)
    raise Unsupported(f"{name} isn't available in symbolic(…)")


def _variable(node, symbols):
    if not isinstance(node, dict) or "s" not in node:
        raise Unsupported("the variable must be a name")
    return _symbol(str(node["s"]), symbols)


def _operation(name, args, symbols):
    def need(n_min, n_max):
        if not n_min <= len(args) <= n_max:
            raise Unsupported(f"{name} takes {n_min} to {n_max} arguments here")

    if name in ("simplify", "expand", "factor"):
        need(1, 1)
        e = build(args[0], symbols)
        return {"simplify": sympy.simplify, "expand": sympy.expand, "factor": sympy.factor}[name](e)
    if name == "derivative":
        need(2, 2)
        return sympy.diff(build(args[0], symbols), _variable(args[1], symbols))
    if name == "integral":
        if len(args) not in (2, 4):
            raise Unsupported("integral takes an expression and its variable, and both limits or neither")
        e, x = build(args[0], symbols), _variable(args[1], symbols)
        if len(args) == 4:
            r = sympy.integrate(e, (x, build(args[2], symbols), build(args[3], symbols)))
        else:
            r = sympy.integrate(e, x)
        if r.has(sympy.Integral):
            raise Unsupported("SymPy found no closed form for this integral")
        return r
    if name == "limit":
        need(3, 3)
        return sympy.limit(build(args[0], symbols), _variable(args[1], symbols), build(args[2], symbols))
    if name == "series":
        need(4, 4)
        n = build(args[3], symbols)
        if not (n.is_Integer and n > 0):
            raise Unsupported("a series' order is a whole number, such as 4")
        return sympy.series(build(args[0], symbols), _variable(args[1], symbols), build(args[2], symbols), int(n)).removeO()
    if name == "substitute":
        need(3, 3)
        return build(args[0], symbols).subs(_variable(args[1], symbols), build(args[2], symbols))
    if name == "solve":
        need(2, 2)
        eq = build(args[0], symbols)
        x = _variable(args[1], symbols)
        found = sympy.solve(eq, x)
        if not found:
            raise Unsupported("SymPy found no solution")
        return found
    raise Unsupported(name)


# --- the answer, as a tree ------------------------------------------------------------------

_BACK = {
    sympy.sin: "sin",
    sympy.cos: "cos",
    sympy.tan: "tan",
    sympy.sec: "sec",
    sympy.csc: "csc",
    sympy.cot: "cot",
    sympy.asin: "asin",
    sympy.acos: "acos",
    sympy.atan: "atan",
    sympy.sinh: "sinh",
    sympy.cosh: "cosh",
    sympy.tanh: "tanh",
    sympy.asinh: "asinh",
    sympy.acosh: "acosh",
    sympy.atanh: "atanh",
    sympy.exp: "exp",
    Abs: "abs",
}


def tree(e):
    """A tree node from a SymPy expression; ``Unsupported`` for anything the calc language
    has no spelling for (a special function, a piecewise answer, an unevaluated integral)."""
    if isinstance(e, (list, tuple)):
        return {"f": "list", "a": [tree(x) for x in e]}
    if e is pi:
        return {"c": "pi"}
    if e is E:
        return {"c": "e"}
    if e is I:
        return {"c": "j"}
    if e.is_Integer:
        return {"n": str(int(e))}
    if e.is_Rational:
        return {"n": f"{int(e.p)}/{int(e.q)}"}
    if e.is_Symbol:
        return {"s": e.name}
    if e.is_Add:
        # In the order SymPy prints them: x + 1, not 1 + x.
        return {"f": "+", "a": [tree(a) for a in e.as_ordered_terms()]}
    if e.is_Mul:
        return {"f": "*", "a": [tree(a) for a in e.as_ordered_factors()]}
    if e.is_Pow:
        base, exp = e.args
        if exp == Rational(1, 2):
            return {"f": "sqrt", "a": [tree(base)]}
        return {"f": "^", "a": [tree(base), tree(exp)]}
    if isinstance(e, sympy.log):
        if len(e.args) != 1:
            raise Unsupported("a logarithm to another base")
        return {"f": "ln", "a": [tree(e.args[0])]}
    if isinstance(e, sympy.Eq):
        return {"f": "==", "a": [tree(e.lhs), tree(e.rhs)]}
    for fn, name in _BACK.items():
        if isinstance(e, fn):
            return {"f": name, "a": [tree(a) for a in e.args]}
    raise Unsupported(f"the answer has {type(e).__name__}, which a calc can't write")


def symbolic(req):
    """``{"expr": tree}`` -> ``{"tree": tree, "sympy": version}``, or ``{"error": why}``."""
    symbols = {}
    try:
        result = build(req["expr"], symbols)
        return {"tree": tree(result), "sympy": sympy.__version__}
    except Unsupported as e:
        return {"error": str(e), "sympy": sympy.__version__}
    except (TypeError, ValueError, NotImplementedError, ZeroDivisionError) as e:
        return {"error": f"SymPy couldn't do it: {e}", "sympy": sympy.__version__}


__all__ = ["symbolic", "build", "tree", "Unsupported", "Integer"]
