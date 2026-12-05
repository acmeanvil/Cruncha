# SPDX-License-Identifier: GPL-3.0-or-later
"""The worker loop: read a request, answer it, repeat.

Requests (``op``): ``hello``, ``scan``, ``rename``, ``run``, ``drop``, ``reset``, ``echo`` (protocol
tests and benchmarks), ``shutdown``. Every response carries the request's ``id`` and ``ok``.

A cell runs in a **fresh namespace** holding only what it reads: values from calcs (sent with
the request) and values defined by other Python cells (kept here, in ``STORE``). What it
defines goes back into ``STORE``. So a cell can't depend on anything the graph doesn't know.

Values are not shared between cells (ADR-0032, package 7): ``STORE`` keeps a copy of what a
cell defined, taken when its run ends, and a cell that reads it gets a copy of its own
(``private_copy``). A cell that mutates an array, a quantity, a list or a frame it read changes
only its copy, and a function a cell defines, which still sees that cell's namespace, can't
reach the value ``STORE`` holds. A value that can't be copied (a generator, an open file) is
kept, but a cell that reads it fails with a message saying why.

Each value in ``STORE`` is kept with the ``key`` of the run that made it (the app's input hash
of that run, ADR-0018). A request names each Python input with the key the document shows for
it (``python_inputs``: name -> key), and a value from any other run is refused (ADR-0032,
ENG-1): the app never gets a result computed from a value the document doesn't show.

The app cancels a cell by interrupting it, which raises ``KeyboardInterrupt`` in the running
cell; the worker reports it as ``interrupted`` and keeps running. The first argument after the
worker directory picks how: ``signal`` (SIGINT, Unix) or ``message`` (an ``interrupt`` request
on stdin, read by a thread while the cell runs; Windows can't signal another process).
"""

import _thread
import ast
import builtins
import contextlib
import copy
import io
import os
import queue
import signal
import sys
import threading
import time
import traceback

from . import PROTOCOL_VERSION, figures, outputs, protocol, rename, scan, values

STORE = {}  # name -> (key of the run that defined it, value)
MAX_CAPTURE = 200_000


def _channels():
    """The protocol's binary stdin/stdout; afterwards fd 0 reads nothing and fd 1 is stderr,
    so prints from C extensions can't corrupt the channel."""
    inp = os.fdopen(os.dup(0), "rb", buffering=0)
    out = os.fdopen(os.dup(1), "wb")
    # An empty pipe rather than os.devnull: Windows' AppContainer can't open NUL.
    r, w = os.pipe()
    os.close(w)
    os.dup2(r, 0)
    os.close(r)
    os.dup2(2, 1)
    sys.stdin = open(0, closefd=False)
    return inp, out


class _Cap(io.StringIO):
    def write(self, s):
        if self.tell() < MAX_CAPTURE:
            return super().write(s)
        return len(s)


def _cell_frames(tb, cell):
    """Traceback lines from the cell's own code only."""
    frames = [f for f in traceback.extract_tb(tb) if f.filename == f"<cell {cell}>"]
    return frames


def _error(e, cell, source):
    lines = source.splitlines()
    if isinstance(e, SyntaxError) and e.filename == f"<cell {cell}>":
        return {"type": "SyntaxError", "message": e.msg, "line": e.lineno, "traceback": ""}
    frames = _cell_frames(e.__traceback__, cell)
    line = frames[-1].lineno if frames else None
    tb = []
    for f in frames:
        code = lines[f.lineno - 1].strip() if f.lineno and 0 < f.lineno <= len(lines) else ""
        where = "" if f.name == "<module>" else f" in {f.name}"
        tb.append(f"  line {f.lineno}{where}: {code}")
    tb.append("".join(traceback.format_exception_only(type(e), e)).strip())
    return {"type": type(e).__name__, "message": str(e), "line": line, "traceback": "\n".join(tb)}


class StaleInput(Exception):
    """A Python input isn't held here as the run the app named. Not a cell error: the request
    is refused (``ok: false``), so nothing is shown or stored as the cell's result."""


def python_inputs(req):
    """The values of the Python inputs ``req`` names, each checked against the key the app
    expects for it."""
    wanted = req.get("python_inputs", {})
    if not isinstance(wanted, dict):
        raise TypeError("python_inputs must map each name to the key of the run that defined it")
    found = {}
    for name, key in wanted.items():
        if name not in STORE:
            raise StaleInput(f"{name} isn't in the Python worker (its cell hasn't run here)")
        held, value = STORE[name]
        if held != key:
            raise StaleInput(f"{name} in the Python worker is from another run of its cell than the one the document shows")
        found[name] = value
    return found


class Uncopyable(Exception):
    """A value another cell defined can't be copied, so no cell can read it."""


# Immutable values a shallow copy of a list, tuple or dict may share.
_ATOMS = frozenset((int, float, complex, bool, str, bytes, type(None)))


def private_copy(name, value):
    """A copy of ``value`` that nothing else holds: what a cell does to it stays in that cell.

    NumPy arrays and pint quantities are copied (a 1e6-element float array takes a few
    milliseconds, about as long as one element-wise operation on it),
    Polars frames and series are cloned (their buffers are immutable and shared), and a list,
    tuple or dict of plain numbers and strings is copied shallowly, which is enough. Anything
    else goes through ``copy.deepcopy``.
    """
    t = type(value)
    if t in _ATOMS:
        return value
    if t in (list, tuple) and _ATOMS.issuperset(map(type, value)):
        return list(value) if t is list else value
    if t is dict and _ATOMS.issuperset(map(type, value.values())):
        return dict(value)
    try:
        return copy.deepcopy(value)
    except Exception as e:
        raise Uncopyable(
            f"{name} ({t.__name__}) can't be copied for this cell ({e}); a value one cell defines "
            "is read by others as a copy, so it has to be one that can be copied"
        ) from None


def run(req, blobs_out):
    cell, source = req["cell"], req["source"]
    defines = req.get("defines", [])
    key = req.get("key", "")
    ns = {"__name__": "__cruncha__", "__builtins__": builtins}
    started = time.perf_counter()
    held = python_inputs(req)
    figures.begin(cell)
    try:
        for name, value in held.items():
            ns[name] = private_copy(name, value)
    except KeyboardInterrupt:
        return {"status": "interrupted", "error": {"type": "KeyboardInterrupt", "message": "stopped", "line": None, "traceback": ""}}
    except Exception as e:
        return {"status": "error", "error": {"type": type(e).__name__, "message": str(e), "line": None, "traceback": ""}}
    try:
        for name, plain in req.get("inputs", {}).items():
            ns[name] = values.from_plain(plain)
    except Exception as e:
        return {"status": "error", "error": {"type": type(e).__name__, "message": f"couldn't pass a calc value to Python: {e}", "line": None, "traceback": ""}}
    for name in defines:
        STORE.pop(name, None)

    out, err = _Cap(), _Cap()
    last = None
    status, error = "done", None
    try:
        tree = ast.parse(source, f"<cell {cell}>", "exec")
        tail = None
        if tree.body and isinstance(tree.body[-1], ast.Expr):
            tail = ast.Expression(tree.body.pop().value)
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            exec(compile(tree, f"<cell {cell}>", "exec"), ns)
            if tail is not None:
                last = eval(compile(tail, f"<cell {cell}>", "eval"), ns)
    except KeyboardInterrupt:
        status, error = "interrupted", {"type": "KeyboardInterrupt", "message": "stopped", "line": None, "traceback": ""}
    except BaseException as e:  # SystemExit too: a cell can't end the worker
        status, error = "error", _error(e, cell, source)
    finally:
        # A cell may ignore or replace SIGINT for itself (Stop then kills its worker after a
        # grace period, ADR-0038); the next cell starts interruptible again.
        _restore_interrupts()

    shown = []
    try:
        if status == "done" and last is not None and figures.offer(last):
            last = None
        shown = outputs.figures(blobs_out) + figures.collect(blobs_out)
        shown += outputs.display(last, blobs_out) if status == "done" else []
    except Exception as e:
        shown.append({"kind": "text", "text": f"(couldn't show output: {e})"})

    defined = []
    for name in defines:
        if status == "done" and name in ns:
            v = ns[name]
            # A copy, so a function this cell defined (its globals are this namespace) can't
            # change what other cells read. One that can't be copied is kept as it is; a cell
            # that reads it fails, saying why (``private_copy``).
            try:
                kept = private_copy(name, v)
            except Uncopyable:
                kept = v
            STORE[name] = (key, kept)
            try:
                plain = values.to_plain(v)
            except Exception as e:
                plain = {"type": "unsupported", "kind": type(v).__name__, "summary": f"(couldn't convert: {e})"}
            defined.append({"name": name, "summary": values.summary(v), "plain": plain})
        elif status == "done":
            status, error = "error", {"type": "NameError", "message": f"the cell didn't define {name}", "line": None, "traceback": ""}
    return {
        "status": status,
        "defines": defined,
        "stdout": out.getvalue(),
        "stderr": err.getvalue(),
        "outputs": shown,
        "error": error,
        "ms": (time.perf_counter() - started) * 1000,
    }


def handle(req, blobs_in):
    op = req.get("op")
    blobs_out = []
    if op == "hello":
        return {"protocol": PROTOCOL_VERSION, "python": sys.version.split()[0], "executable": sys.executable, "pid": os.getpid()}, blobs_out
    if op == "scan":
        return scan.scan(req["source"]), blobs_out
    if op == "rename":
        return rename.rename(req["source"], req["names"]), blobs_out
    if op == "symbolic":
        # Imported here: SymPy loads only for a document that asks for a symbolic result.
        from . import symbolic

        return symbolic.symbolic(req), blobs_out
    if op == "run":
        return run(req, blobs_out), blobs_out
    if op == "drop":
        for n in req.get("names", []):
            STORE.pop(n, None)
        return {}, blobs_out
    if op == "reset":
        STORE.clear()
        return {}, blobs_out
    if op == "echo":
        return {"n": len(blobs_in)}, list(blobs_in)
    if op == "arrow_roundtrip":
        from . import bench

        return bench.arrow_roundtrip(blobs_in)
    raise ValueError(f"unknown op {op!r}")


def _restore_interrupts():
    """SIGINT raises ``KeyboardInterrupt`` again, whatever the last cell set."""
    try:
        signal.signal(signal.SIGINT, signal.default_int_handler)
        if hasattr(signal, "pthread_sigmask"):
            signal.pthread_sigmask(signal.SIG_UNBLOCK, {signal.SIGINT})
    except (OSError, ValueError, KeyboardInterrupt):
        pass


def _interrupt_main():
    """SIGINT for the main thread, as a real signal so a blocking call (``time.sleep``, a
    wait) wakes too; ``_thread.interrupt_main`` alone only sets Python's flag."""
    try:
        if hasattr(signal, "pthread_kill"):
            signal.pthread_kill(threading.main_thread().ident, signal.SIGINT)
        else:
            # Windows: the C handler runs in this thread; it flags the interrupt and sets the
            # event the main thread's sleeps and waits watch.
            signal.raise_signal(signal.SIGINT)
    except (OSError, ValueError):
        _thread.interrupt_main()


class _Reader:
    """Requests read by a thread (``message`` mode): an ``interrupt`` interrupts the main
    thread at once, everything else waits in a queue for the loop."""

    POLL = 0.2

    def __init__(self, inp):
        self.q = queue.Queue()
        threading.Thread(target=self._run, args=(inp,), name="cruncha-reader", daemon=True).start()

    def _run(self, inp):
        while True:
            try:
                msg = protocol.read_message(inp)
            except BaseException as e:  # Closed, or a broken frame: the loop ends either way
                self.q.put(e)
                return
            if msg[0].get("op") == "interrupt":
                _interrupt_main()
            else:
                self.q.put(msg)

    def read(self):
        # A timed wait, so an interrupt that arrives between cells is raised (and dropped)
        # while waiting rather than in the next cell.
        while True:
            try:
                msg = self.q.get(timeout=self.POLL)
            except queue.Empty:
                continue
            if isinstance(msg, BaseException):
                raise protocol.Closed() from msg
            return msg


# Starting another program: refused by the sandbox (macOS: no process-fork or exec but the
# interpreter; Windows: the Job Object's process limit), and refused here first with a message
# that says why instead of an errno. The hook can't be removed; it is a message, not the
# boundary (ADR-0032 SBX-6).
_SPAWN_EVENTS = frozenset(
    {"subprocess.Popen", "os.system", "os.posix_spawn", "os.spawn", "os.exec", "os.fork", "os.forkpty", "os.startfile",
     "_winapi.CreateProcess"}
)
NO_PROGRAMS = "Python cells can't start other programs (the sandbox doesn't allow it)"


def _refuse_programs(event, _args):
    if event in _SPAWN_EVENTS:
        raise PermissionError(NO_PROGRAMS)


def _no_fork_exec(*_args, **_kwargs):
    raise PermissionError(NO_PROGRAMS)


def _refuse_spawning():
    sys.addaudithook(_refuse_programs)
    # `_posixsubprocess.fork_exec` (what `subprocess` and `multiprocessing` start programs
    # with) raises no audit event of its own.
    try:
        import _posixsubprocess
    except ImportError:  # Windows
        return
    _posixsubprocess.fork_exec = _no_fork_exec


def main(argv=None):
    argv = sys.argv[2:] if argv is None else argv
    mode = argv[0] if argv else "signal"
    _refuse_spawning()
    outputs.setup()
    figures.install()
    inp, out = _channels()
    signal.signal(signal.SIGINT, signal.default_int_handler)
    if mode == "message":
        read = _Reader(inp).read
    else:
        def read():
            while True:
                req, blobs = protocol.read_message(inp)
                if req.get("op") != "interrupt":  # nothing running: nothing to interrupt
                    return req, blobs

    while True:
        try:
            req, blobs = read()
        except protocol.Closed:
            return
        except KeyboardInterrupt:
            continue  # an interrupt that arrived between cells
        if req.get("op") == "shutdown":
            protocol.write_message(out, {"id": req.get("id"), "ok": True})
            return
        try:
            res, blobs_out = handle(req, blobs)
            protocol.write_message(out, {"id": req.get("id"), "ok": True, **res}, blobs_out)
        except KeyboardInterrupt:
            protocol.write_message(out, {"id": req.get("id"), "ok": False, "error": "interrupted"})
        except Exception as e:
            protocol.write_message(out, {"id": req.get("id"), "ok": False, "error": f"{type(e).__name__}: {e}"})


if __name__ == "__main__":
    main()
