# Reviewer A probe (ENG-1): the worker keeps Python values by NAME (STORE). A request names its
# upstream Python inputs (`python_inputs`) but not which run of the upstream cell they must
# come from, so the worker hands over whatever the name last held.
# Usage: <env>/bin/python -B worker_store.py <copy>/python
import sys
sys.path.insert(0, sys.argv[1])
from cruncha_worker import main

def run(cell, source, defines, inputs=None, python_inputs=()):
    r, _ = main.handle({"op": "run", "cell": cell, "source": source, "defines": defines,
                        "inputs": inputs or {}, "python_inputs": list(python_inputs)}, [])
    return r

num = lambda v: {"type": "number", "value": {"type": "exact", "num": str(v), "den": "1"}}
print("1. A with x = 1:", [d["summary"] for d in run("A", "a = x * 2", ["a"], {"x": num(1)})["defines"]])
print("2. A with x = 2:", [d["summary"] for d in run("A", "a = x * 2", ["a"], {"x": num(2)})["defines"]])
print("   (the document goes back to x = 1; the app shows A's STORED result a = 2 and sends no run for A)")
r = run("B", "b = a + 10", ["b"], python_inputs=["a"])
print("3. B = a + 10, reading a from the worker:", r["status"], [d["summary"] for d in r["defines"]], "(the document shows a = 2, so b should be 12)")
main.handle({"op": "reset"}, [])
r = run("B", "b = a + 10", ["b"], python_inputs=["a"])
print("4. after a worker restart (or a reopen):", r["status"], r["error"]["message"] if r.get("error") else "")
