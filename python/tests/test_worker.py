# SPDX-License-Identifier: GPL-3.0-or-later
"""The worker without the app: dependency scan, values, running cells, and the protocol.

    <python> -m unittest discover -s python/tests -t python
"""

import io
import os
import subprocess
import sys
import unittest
from fractions import Fraction

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, HERE)

from cruncha_worker import figures, main, protocol, values  # noqa: E402
from cruncha_worker.scan import scan  # noqa: E402
from cruncha_worker.rename import rename  # noqa: E402


def num(v, unit=None):
    if isinstance(v, Fraction) or isinstance(v, int):
        f = Fraction(v)
        value = {"type": "exact", "num": str(f.numerator), "den": str(f.denominator)}
    else:
        value = {"type": "float", "value": v}
    return {"type": "number", "value": value, "unit": unit}


KIP_PER_FT = {"name": "kip/ft", "factor": 14593.902937206364, "gauge": 0.0, "dims": [0, 1, -2, 0, 0, 0, 0, 0]}
FT = {"name": "ft", "factor": 0.3048, "gauge": 0.0, "dims": [1, 0, 0, 0, 0, 0, 0, 0]}


class Scan(unittest.TestCase):
    def test_defines_reads_imports_and_privates(self):
        r = scan("import numpy as np\nx = np.linspace(0, L, 50)\nmoment = w * x * (L - x) / 2\n_tmp = 1")
        self.assertEqual(r["defines"], ["x", "moment"])
        self.assertEqual(r["reads"], ["L", "w"])
        self.assertEqual(r["warnings"], [])

    def test_functions_classes_loops_and_nested_reads(self):
        src = (
            "def f(a):\n    return a * k + g(a)\n"
            "class C:\n    size = n\n"
            "for i in range(3):\n    total = i\n"
            "with open(path) as fh:\n    text = fh.read()\n"
            "ys = [f(v) for v in xs]\n"
            "if (m := max(xs)) > 0:\n    big = [y for y in ys if (last := y)]\n"
        )
        r = scan(src)
        self.assertEqual(r["defines"], ["f", "C", "i", "total", "fh", "text", "ys", "m", "big", "last"])
        self.assertEqual(r["reads"], ["g", "k", "n", "path", "xs"])

    def test_self_reference_is_a_define_and_builtins_are_not_reads(self):
        r = scan("x = len(items)\nx += offset\nprint(x)")
        self.assertEqual(r["defines"], ["x"])
        self.assertEqual(r["reads"], ["items", "offset"])

    def test_deleted_names_and_exception_names_are_not_defines(self):
        r = scan("for k, v in pairs:\n    total = v\ndel k, v\ntry:\n    x = 1\nexcept Exception as e:\n    pass")
        self.assertEqual(r["defines"], ["total", "x"])

    def test_dynamic_code_warns_and_declarations_override(self):
        self.assertTrue(scan("from math import *\ny = sin(1)")["warnings"])
        self.assertTrue(scan("exec('z = 1')")["warnings"])
        r = scan("# cruncha: defines z\n# cruncha: reads q\nexec('z = q')")
        self.assertEqual((r["defines"], r["reads"], r["warnings"]), (["z"], ["q"], []))

    def test_syntax_error(self):
        r = scan("x = (1,")
        self.assertEqual(r["error"]["type"], "SyntaxError")
        self.assertEqual(r["error"]["line"], 1)


class Rename(unittest.TestCase):
    def test_names_strings_attributes_and_keywords(self):
        src = (
            'from math import pi\n'
            'M = w * L**2 / 8   # M here\n'
            's = f"M is {M:.2f}" + "M"\n'
            'obj.M = M\n'
            'y = f(M=M)\n'
        )
        out = rename(src, {"M": "M_2", "pi": "pi_2"})["source"]
        self.assertEqual(
            out,
            'from math import pi as pi_2\n'
            'M_2 = w * L**2 / 8   # M here\n'
            's = f"M is {M_2:.2f}" + "M"\n'
            'obj.M = M_2\n'
            'y = f(M=M_2)\n',
        )
        # The scan agrees: the cell defines and reads the new names.
        r = scan(out)
        self.assertIn("M_2", r["defines"])
        self.assertNotIn("M", r["defines"] + r["reads"])

    def test_a_function_parameter_renames_with_its_body(self):
        out = rename("def g(M=1):\n    return M + 1\n", {"M": "M_2"})["source"]
        self.assertEqual(out, "def g(M_2=1):\n    return M_2 + 1\n")


class Values(unittest.TestCase):
    def test_numbers(self):
        self.assertEqual(values.from_plain(num(Fraction(3, 4))), Fraction(3, 4))
        self.assertEqual(values.from_plain(num(5)), 5)
        self.assertEqual(values.to_plain(Fraction(1, 3)), num(Fraction(1, 3)))
        self.assertEqual(values.to_plain(2.5), num(2.5))
        self.assertEqual(values.to_plain(True), {"type": "bool", "value": True})

    def test_quantities_keep_their_unit(self):
        w = values.from_plain(num(1.5, KIP_PER_FT))
        L = values.from_plain(num(26, FT))
        self.assertEqual(f"{w.units:~P}", "kip/ft")
        M = (w * L**2 / 8).to("kip*ft")
        p = values.to_plain(M)
        self.assertAlmostEqual(p["value"]["value"], 126.75)
        self.assertEqual(p["unit"]["name"], "ft·kip")
        self.assertAlmostEqual(p["unit"]["factor"], 1355.8179483314, places=6)
        self.assertEqual(p["unit"]["dims"], [2, 1, -2, 0, 0, 0, 0, 0])

    def test_unknown_unit_names_fall_back_to_si(self):
        odd = {"name": "furlong-ish", "factor": 0.3048, "gauge": 0.0, "dims": [1, 0, 0, 0, 0, 0, 0, 0]}
        q = values.from_plain(num(10.0, odd))
        self.assertAlmostEqual(q.to("meter").magnitude, 3.048)

    def test_temperature_gauge(self):
        c = {"name": "°C", "factor": 1.0, "gauge": 273.15, "dims": [0, 0, 0, 0, 1, 0, 0, 0]}
        t = values.from_plain(num(20.0, c))
        self.assertAlmostEqual(t.to("kelvin").magnitude, 293.15)
        p = values.to_plain(t)
        self.assertAlmostEqual(p["unit"]["gauge"], 273.15)
        self.assertEqual(p["unit"]["name"], "°C")

    def test_arrays(self):
        a = values.from_plain({"type": "array", "shape": [2, 2], "orientation": "matrix", "values": [1, 2, 3, 4], "unit": FT})
        self.assertEqual(a.magnitude.shape, (2, 2))
        p = values.to_plain(a)
        self.assertEqual((p["shape"], p["values"], p["unit"]["name"]), ([2, 2], [1, 2, 3, 4], "ft"))
        import numpy as np

        self.assertEqual(values.to_plain(np.zeros(200_000))["type"], "unsupported")
        with self.assertRaises(ValueError):
            values.from_plain({"type": "array", "shape": [3], "orientation": "column", "values": [1, 2], "unit": None})

    def test_frames_and_unsupported(self):
        import polars as pl

        p = values.to_plain(pl.DataFrame({"a": [1, 2], "b": ["x", None]}))
        self.assertEqual(p["columns"][0]["data"], {"type": "number", "values": [1.0, 2.0]})
        self.assertEqual(p["columns"][1]["data"], {"type": "text", "values": ["x", None]})
        back = values.from_plain(p)
        self.assertEqual(back.shape, (2, 2))
        self.assertEqual(values.to_plain(lambda: 1)["type"], "unsupported")


class Run(unittest.TestCase):
    def setUp(self):
        main.STORE.clear()

    def test_inputs_defines_stdout_and_last_expression(self):
        r = main.run(
            {"cell": "A", "source": "print('hi')\nM = w * L**2 / 8\nM.to('kip*ft')", "defines": ["M"],
             "inputs": {"w": num(1.5, KIP_PER_FT), "L": num(26, FT)}},
            [],
        )
        self.assertEqual(r["status"], "done", r["error"])
        self.assertEqual(r["stdout"], "hi\n")
        self.assertEqual(r["defines"][0]["name"], "M")
        self.assertIn("126.75", r["outputs"][0]["text"])
        # A later cell reads M from the worker, not from the app.
        r2 = main.run({"cell": "B", "source": "M2 = 2 * M", "defines": ["M2"], "python_inputs": {"M": ""}}, [])
        self.assertEqual(r2["status"], "done", r2["error"])
        self.assertIn("M2", main.STORE)

    def test_a_python_input_must_be_from_the_run_the_document_shows(self):
        # ADR-0032 ENG-1: A ran with x = 1 (key k1), then with x = 2 (key k2). The document
        # shows A's stored run for k1 while the worker holds a = 4 from k2: B must not get 4.
        main.run({"cell": "A", "source": "a = x * 2", "defines": ["a"], "key": "k1", "inputs": {"x": num(1)}}, [])
        main.run({"cell": "A", "source": "a = x * 2", "defines": ["a"], "key": "k2", "inputs": {"x": num(2)}}, [])
        self.assertEqual(main.STORE["a"][0], "k2")
        with self.assertRaises(main.StaleInput):
            main.run({"cell": "B", "source": "b = a + 10", "defines": ["b"], "key": "kb", "python_inputs": {"a": "k1"}}, [])
        r = main.run({"cell": "B", "source": "b = a + 10", "defines": ["b"], "key": "kb", "python_inputs": {"a": "k2"}}, [])
        self.assertEqual((r["status"], r["defines"][0]["summary"]), ("done", "14"), r["error"])
        self.assertEqual(main.STORE["b"][0], "kb", "kept with the key of the run that made it")
        # A name the worker never computed is refused the same way, not run as a cell error.
        with self.assertRaises(main.StaleInput):
            main.run({"cell": "C", "source": "c = z", "defines": ["c"], "python_inputs": {"z": "kz"}}, [])
        # The old form (a list of names, no keys) is refused loudly.
        with self.assertRaises(TypeError):
            main.run({"cell": "C", "source": "c = a", "defines": ["c"], "python_inputs": ["a"]}, [])

    def _mutated_by_a_reader(self, define, mutate, read):
        """A defines ``v``; B reads it and mutates it; C reads ``v`` and returns ``read(v)``."""
        r = main.run({"cell": "A", "source": define, "defines": ["v"], "key": "ka"}, [])
        self.assertEqual(r["status"], "done", r["error"])
        r = main.run({"cell": "B", "source": mutate, "defines": ["out"], "key": "kb", "python_inputs": {"v": "ka"}}, [])
        self.assertEqual(r["status"], "done", r["error"])
        r = main.run({"cell": "C", "source": f"seen = {read}", "defines": ["seen"], "key": "kc", "python_inputs": {"v": "ka"}}, [])
        self.assertEqual(r["status"], "done", r["error"])
        return main.STORE["seen"][1]

    def test_a_cell_cannot_change_a_value_another_cell_defined(self):
        # ADR-0032 package 7: values are copies, so C sees what A defined, whatever B did.
        self.assertEqual(self._mutated_by_a_reader("v = [1, 2, 3]", "v.append(4)\nv[0] = 9\nout = len(v)", "list(v)"), [1, 2, 3])
        self.assertEqual(self._mutated_by_a_reader("v = [[1], [2]]", "v[0].append(5)\nout = 1", "v[0]"), [1])
        self.assertEqual(self._mutated_by_a_reader("v = {'a': 1}", "v['a'] = 2\nv['b'] = 3\nout = 1", "dict(v)"), {"a": 1})
        self.assertEqual(self._mutated_by_a_reader("v = {'a': [1]}", "v['a'].append(2)\nout = 1", "v['a']"), [1])
        self.assertEqual(self._mutated_by_a_reader("import numpy as np\nv = np.arange(4.0)", "v *= 10\nv[0] = -1\nout = 1", "v.tolist()"), [0.0, 1.0, 2.0, 3.0])
        self.assertEqual(
            self._mutated_by_a_reader("from cruncha import Q_\nimport numpy as np\nv = Q_(np.arange(3.0), 'm')", "from cruncha import Q_\nv *= 2\nv[0] = Q_(7, 'm')\nout = 1", "(v.magnitude.tolist(), str(v.units))"),
            ([0.0, 1.0, 2.0], "meter"),
        )
        self.assertEqual(
            self._mutated_by_a_reader("import polars as pl\nv = pl.DataFrame({'a': [1, 2]})", "import polars as pl\nv[0, 'a'] = 99\nv.insert_column(1, pl.Series('b', [3, 4]))\nout = 1", "(v.columns, v['a'].to_list())"),
            (["a"], [1, 2]),
        )

    def test_a_function_a_cell_defined_cannot_change_its_value_for_others(self):
        # The function's globals are A's namespace; what other cells read is a copy kept apart.
        main.run({"cell": "A", "source": "v = [1]\ndef grow():\n    v.append(2)", "defines": ["v", "grow"], "key": "ka"}, [])
        r = main.run({"cell": "B", "source": "grow()\nout = 1", "defines": ["out"], "key": "kb", "python_inputs": {"grow": "ka"}}, [])
        self.assertEqual(r["status"], "done", r["error"])
        r = main.run({"cell": "C", "source": "seen = list(v)", "defines": ["seen"], "key": "kc", "python_inputs": {"v": "ka"}}, [])
        self.assertEqual(main.STORE["seen"][1], [1])

    def test_a_value_that_cannot_be_copied_fails_its_reader_loudly(self):
        main.run({"cell": "A", "source": "v = (i for i in range(3))", "defines": ["v"], "key": "ka"}, [])
        r = main.run({"cell": "B", "source": "out = next(v)", "defines": ["out"], "key": "kb", "python_inputs": {"v": "ka"}}, [])
        self.assertEqual(r["status"], "error")
        self.assertIn("v (generator) can't be copied", r["error"]["message"])

    def test_cells_see_only_what_they_read(self):
        main.run({"cell": "A", "source": "secret = 1", "defines": ["secret"]}, [])
        r = main.run({"cell": "B", "source": "y = secret", "defines": ["y"]}, [])
        self.assertEqual(r["status"], "error")
        self.assertEqual(r["error"]["type"], "NameError")

    def test_a_cell_that_ignores_interrupts_does_not_make_the_next_one_unstoppable(self):
        # ADR-0038: a cell may set SIG_IGN or block SIGINT for itself; the next cell can be
        # interrupted again (otherwise only killing its worker would stop it).
        # Windows has no signal masks (it interrupts by message, ADR-0030): only SIG_IGN there.
        import signal
        # Blocking a signal is Unix only (no `pthread_sigmask` on Windows, where a cell is
        # interrupted by a message, ADR-0030); ignoring it exists everywhere.
        mask = hasattr(signal, "pthread_sigmask")
        block = "signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGINT})\n" if mask else ""
        try:
            r = main.run({"cell": "A", "source": "import signal\nsignal.signal(signal.SIGINT, signal.SIG_IGN)\n"
                          + block + "x = 1", "defines": ["x"]}, [])
            self.assertEqual(r["status"], "done", r["error"])
            self.assertIs(signal.getsignal(signal.SIGINT), signal.default_int_handler)
            if mask:
                self.assertNotIn(signal.SIGINT, signal.pthread_sigmask(signal.SIG_BLOCK, set()))
        finally:
            signal.signal(signal.SIGINT, signal.default_int_handler)
            if mask:
                signal.pthread_sigmask(signal.SIG_UNBLOCK, {signal.SIGINT})

    def test_errors_point_at_the_cell_line(self):
        r = main.run({"cell": "A", "source": "a = 1\nb = a / 0\n", "defines": ["a", "b"]}, [])
        self.assertEqual(r["status"], "error")
        self.assertEqual((r["error"]["type"], r["error"]["line"]), ("ZeroDivisionError", 2))
        self.assertIn("line 2: b = a / 0", r["error"]["traceback"])
        self.assertNotIn("a", main.STORE, "a failed cell defines nothing")
        r = main.run({"cell": "A", "source": "raise SystemExit(3)", "defines": []}, [])
        self.assertEqual(r["error"]["type"], "SystemExit")

    def test_figures_and_tables(self):
        blobs = []
        r = main.run({"cell": "P", "source": "import matplotlib.pyplot as plt\nplt.plot([1, 2, 3])\nimport polars as pl\npl.DataFrame({'a': range(100)})", "defines": []}, blobs)
        self.assertEqual(r["status"], "done", r["error"])
        kinds = [o["kind"] for o in r["outputs"]]
        self.assertEqual(kinds, ["image", "table"])
        self.assertTrue(blobs[0].startswith(b"\x89PNG"))
        self.assertEqual((len(r["outputs"][1]["rows"]), r["outputs"][1]["total_rows"]), (50, 100))


class Figures(unittest.TestCase):
    """ADR-0017: Plotly figures become JSON specs (never HTML), with units, uids and a summary."""

    @classmethod
    def setUpClass(cls):
        figures.install()

    def run_cell(self, source, cell="F"):
        blobs = []
        r = main.run({"cell": cell, "source": source, "defines": []}, blobs)
        self.assertEqual(r["status"], "done", r.get("error"))
        return r, blobs

    BEAM = (
        "import numpy as np\nimport plotly.graph_objects as go\nfrom cruncha import Q_\n"
        "x = Q_(np.linspace(0, 20, 41), 'ft')\nM = (x * (Q_(20, 'ft') - x) * Q_(1, 'kip/ft')).to('kip*ft')\n"
    )

    def test_last_expression_is_a_figure_with_units_and_stable_uids(self):
        import json
        r, blobs = self.run_cell(self.BEAM + "fig = go.Figure(go.Scatter(x=x, y=M, name='M'))\nfig.update_layout(title='Bending moment')\nfig")
        figs = [o for o in r["outputs"] if o["kind"] == "figure"]
        self.assertEqual(len(figs), 1, r["outputs"])
        f = figs[0]
        self.assertEqual(f["mime"], figures.PLOTLY)
        spec = json.loads(blobs[f["blob"]])
        self.assertEqual(spec["layout"]["xaxis"]["title"]["text"], "ft")
        self.assertEqual(spec["layout"]["yaxis"]["title"]["text"], "M (ft·kip)")
        self.assertEqual(spec["data"][0]["uid"], "F-0-0")
        self.assertNotIn("meta", spec["data"][0])
        self.assertEqual(spec["layout"]["template"]["layout"]["font"]["family"], figures.FONT, "the cruncha template")
        self.assertEqual(f["summary"], "Bending moment: M (ft·kip) vs ft; 1 trace: M (scatter, 41 points)")
        self.assertEqual(f["ranges"][0]["x"], [0.0, 20.0])
        self.assertEqual(f["ranges"][0]["y"], [0.0, 100.0])
        self.assertEqual(r["stderr"], "", "no unit-stripped warnings")
        # The same cell gives the same spec.
        r2, blobs2 = self.run_cell(self.BEAM + "fig = go.Figure(go.Scatter(x=x, y=M, name='M'))\nfig.update_layout(title='Bending moment')\nfig")
        self.assertEqual(blobs2[r2["outputs"][0]["blob"]], blobs[f["blob"]])

    def test_show_express_and_several_figures(self):
        r, blobs = self.run_cell(
            self.BEAM + "import plotly.express as px\nimport cruncha\n"
            "a = px.line(x=x, y=M, title='px')\na.show()\nb = go.Figure(go.Bar(x=[1, 2], y=[3, 4]))\n"
            "cruncha.show(b, a)\na"
        )
        figs = [o for o in r["outputs"] if o["kind"] == "figure"]
        self.assertEqual(len(figs), 2, "a shown once despite show(), cruncha.show and the last expression")
        self.assertTrue(figs[0]["summary"].startswith("px: y (ft·kip) vs x (ft)"), figs[0]["summary"])
        self.assertEqual(figs[1]["ranges"][0]["points"], 2)

    def test_show_never_opens_a_browser_and_plotly_io_show_is_captured(self):
        r, _ = self.run_cell("import plotly.io as pio\npio.show({'data': [{'type': 'bar', 'y': [1, 2]}], 'layout': {}})")
        self.assertEqual([o["kind"] for o in r["outputs"]], ["figure"])

    def test_html_and_unknown_objects_are_refused(self):
        blobs = []
        src = ("import cruncha\nclass H:\n    def _repr_mimebundle_(self, include=None, exclude=None):\n"
               "        return {'text/html': '<script>alert(1)</script>'}\ncruncha.show(H())")
        r = main.run({"cell": "H", "source": src, "defines": []}, blobs)
        self.assertEqual(r["status"], "error")
        self.assertIn("text/html", r["error"]["message"])
        self.assertFalse(any(o["kind"] == "figure" for o in r["outputs"]))
        # Left as the last expression, an HTML-only object is shown as its repr, not as HTML.
        r = main.run({"cell": "H", "source": src.replace("cruncha.show(H())", "H()"), "defines": []}, [])
        self.assertEqual([o["kind"] for o in r["outputs"]], ["text"])

    def test_allowlisted_mimebundle_and_static(self):
        import json
        src = ("import cruncha\nclass V:\n    def _repr_mimebundle_(self, include=None, exclude=None):\n"
               "        return {'application/vnd.vegalite.v5+json': {'mark': 'bar', 'title': 'Loads'}, 'text/html': '<b>x</b>'}\n"
               "cruncha.show(V(), static=b'\\x89PNG....')")
        r, blobs = self.run_cell(src)
        f = r["outputs"][0]
        self.assertEqual((f["mime"], f["summary"], f["static_mime"]), (figures.VEGALITE, "Loads (bar)", "image/png"))
        self.assertEqual(json.loads(blobs[f["blob"]])["mark"], "bar")

    def test_specs_over_8_mb_are_refused(self):
        r, blobs = self.run_cell("import numpy as np\nimport plotly.graph_objects as go\n"
                                 "go.Figure(go.Scatter(x=np.arange(600_000).astype(str), y=np.arange(600_000)))")
        self.assertEqual(blobs, [])
        self.assertIn("over the 8 MB limit", r["outputs"][0]["text"])


class Protocol(unittest.TestCase):
    def test_framing_round_trip(self):
        buf = io.BytesIO()
        protocol.write_message(buf, {"op": "x", "n": 1}, [b"abc", b""])
        buf.seek(0)
        h, blobs = protocol.read_message(buf)
        self.assertEqual((h["op"], h["blobs"], blobs), ("x", 2, [b"abc", b""]))

    def test_worker_process(self):
        p = subprocess.Popen([sys.executable, "-E", "-s", "-m", "cruncha_worker"], cwd=HERE,
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        protocol.write_message(p.stdin, {"id": 1, "op": "hello"})
        h, _ = protocol.read_message(p.stdout)
        self.assertTrue(h["ok"])
        # A cell printing to the real fd 1 (as C code would) can't corrupt the channel.
        protocol.write_message(p.stdin, {"id": 2, "op": "run", "cell": "X", "source": "import os\nos.write(1, b'noise')\nv = 7", "defines": ["v"]})
        h, _ = protocol.read_message(p.stdout)
        self.assertEqual((h["id"], h["status"]), (2, "done"))
        protocol.write_message(p.stdin, {"id": 3, "op": "shutdown"})
        protocol.read_message(p.stdout)
        p.wait(5)
        self.assertIn(b"noise", p.stderr.read())
        for f in (p.stdin, p.stdout, p.stderr):
            f.close()


class Symbolic(unittest.TestCase):
    """ADR-0046 §3: trees in, trees out; SymPy never parses the document's text."""

    @classmethod
    def setUpClass(cls):
        from cruncha_worker import symbolic

        cls.sym = symbolic

    def ask(self, expr):
        return self.sym.symbolic({"expr": expr})

    @staticmethod
    def s(name):
        return {"s": name}

    @staticmethod
    def n(v):
        return {"n": str(v)}

    @staticmethod
    def f(name, *args):
        return {"f": name, "a": list(args)}

    def test_derivative_integral_and_friends(self):
        f, s, n = self.f, self.s, self.n
        # d/dx (w x^2 / 2) = w x
        r = self.ask(f("derivative", f("/", f("*", s("w"), f("^", s("x"), n(2))), n(2)), s("x")))
        self.assertEqual(r["tree"], f("*", s("w"), s("x")))
        # ∫ b y dy from 0 to h = b h^2 / 2
        r = self.ask(f("integral", f("*", s("b"), s("y")), s("y"), n(0), s("h")))
        self.assertEqual(r["tree"], f("*", n("1/2"), s("b"), f("^", s("h"), n(2))))
        # An indefinite integral, simplify, expand, factor, substitute, limit, series.
        self.assertEqual(self.ask(f("integral", f("cos", s("x")), s("x")))["tree"], f("sin", s("x")))
        self.assertEqual(self.ask(f("simplify", f("+", f("^", f("sin", s("x")), n(2)), f("^", f("cos", s("x")), n(2)))))["tree"], n(1))
        self.assertEqual(self.ask(f("factor", f("-", f("^", s("x"), n(2)), n(1))))["tree"],
                         f("*", f("+", s("x"), n(-1)), f("+", s("x"), n(1))))
        self.assertEqual(self.ask(f("+", n(1), s("x")))["tree"], f("+", s("x"), n(1)))
        self.assertEqual(self.ask(f("substitute", f("*", s("a"), s("x")), s("x"), n(3)))["tree"], f("*", n(3), s("a")))
        self.assertEqual(self.ask(f("limit", f("/", f("sin", s("x")), s("x")), s("x"), n(0)))["tree"], n(1))
        self.assertIn("tree", self.ask(f("series", f("exp", s("x")), s("x"), n(0), n(3))))
        # solve gives a list.
        r = self.ask(f("solve", f("==", f("-", f("^", s("x"), n(2)), n(4)), n(0)), s("x")))
        self.assertEqual(r["tree"], f("list", n(-2), n(2)))
        self.assertTrue(r["sympy"])

    def test_what_cannot_be_written_back_says_so(self):
        f, s, n = self.f, self.s, self.n
        # ∫ e^(-x^2) dx is erf, which the calc language can't write.
        r = self.ask(f("integral", f("exp", f("neg", f("^", s("x"), n(2)))), s("x")))
        self.assertIn("error", r)
        self.assertIn("can't write", r["error"])
        self.assertIn("isn't available", self.ask(f("gamma", s("x")))["error"])
        self.assertIn("malformed", self.ask("x**2")["error"])

    def test_the_bridge_never_parses_text(self):
        with open(os.path.join(HERE, "cruncha_worker", "symbolic.py"), encoding="utf-8") as fh:
            source = fh.read()
        code = "\n".join(line.split("#")[0] for line in source.splitlines() if not line.lstrip().startswith(("#", '"""', "-", "``")))
        for banned in ("sympify(", "parse_expr(", "lambdify(", "eval(", "exec(", "S("):
            self.assertNotIn(banned, code, banned)


if __name__ == "__main__":
    unittest.main()
