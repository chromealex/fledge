"""`fledge dap` over the Debug Adapter Protocol (tests/debug.sh): launch a .fdg file, a breakpoint, the call
stack, scopes and variables, a step, evaluate, continue to the end; and a program that does not compile.
Usage: python3 dap.py FLEDGE DIR"""
import json
import os
import subprocess
import sys
import threading
import queue

fledge, out = sys.argv[1], sys.argv[2]
here = os.path.dirname(os.path.abspath(__file__))
bad = 0


def fail(m):
    global bad
    print("FAIL dap: " + m)
    bad = 1


def line_of(file, mark):
    for i, l in enumerate(open(os.path.join(here, file)), 1):
        if mark in l:
            return i


class Client:
    def __init__(self):
        env = dict(os.environ, FLEDGE_DEBUG_DIR=out)
        self.p = subprocess.Popen([fledge, "dap"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=env)
        self.seq = 0
        self.msgs = queue.Queue()
        threading.Thread(target=self.read, daemon=True).start()
        self.kept = []

    def read(self):
        f = self.p.stdout
        while True:
            n = None
            while True:
                line = f.readline()
                if not line:
                    self.msgs.put(None)
                    return
                line = line.strip()
                if not line:
                    break
                k, _, v = line.decode().partition(":")
                if k.lower() == "content-length":
                    n = int(v)
            self.msgs.put(json.loads(f.read(n)))

    def send(self, command, args=None):
        self.seq += 1
        m = {"seq": self.seq, "type": "request", "command": command, "arguments": args or {}}
        b = json.dumps(m).encode()
        self.p.stdin.write(b"Content-Length: %d\r\n\r\n" % len(b) + b)
        self.p.stdin.flush()
        return self.seq

    def wait(self, pred, what, timeout=60):
        for i, m in enumerate(self.kept):
            if pred(m):
                return self.kept.pop(i)
        while True:
            try:
                m = self.msgs.get(timeout=timeout)
            except queue.Empty:
                fail("no %s within %d s" % (what, timeout))
                raise SystemExit(1)
            if m is None:
                fail("the adapter ended while waiting for " + what)
                raise SystemExit(1)
            if pred(m):
                return m
            self.kept.append(m)

    def response(self, seq, what):
        return self.wait(lambda m: m.get("type") == "response" and m.get("request_seq") == seq, what + " response")

    def event(self, name):
        return self.wait(lambda m: m.get("type") == "event" and m.get("event") == name, name + " event")

    def call(self, command, args=None):
        r = self.response(self.send(command, args), command)
        if not r.get("success"):
            fail("%s failed: %s" % (command, r.get("message") or r.get("body")))
        return r.get("body", {})


main_line = line_of("prog.fdg", "BREAK-MAIN")
prog = os.path.join(here, "prog.fdg")
c = Client()
caps = c.call("initialize", {"clientID": "test", "adapterID": "fledge", "linesStartAt1": True, "columnsStartAt1": True, "pathFormat": "path"})
if not caps.get("supportsConfigurationDoneRequest"):
    fail("initialize: no supportsConfigurationDoneRequest")
launch = c.send("launch", {"program": prog, "cwd": out, "stopOnEntry": False})
c.event("initialized")
bp = c.call("setBreakpoints", {"source": {"path": prog}, "breakpoints": [{"line": main_line}]})
if not bp.get("breakpoints") or not bp["breakpoints"][0].get("verified"):
    fail("setBreakpoints: not verified: %s" % bp)
c.call("configurationDone")
r = c.response(launch, "launch")
if not r.get("success"):
    fail("launch failed: %s" % r.get("message"))
stop = c.event("stopped")["body"]
if stop.get("reason") != "breakpoint":
    fail("stopped for %s, not at the breakpoint" % stop.get("reason"))
thread = stop.get("threadId") or c.call("threads")["threads"][0]["id"]
frames = c.call("stackTrace", {"threadId": thread, "startFrame": 0, "levels": 20})["stackFrames"]
top = frames[0]
if not top.get("source", {}).get("path", "").endswith("prog.fdg") or top.get("line") != main_line:
    fail("top frame is %s:%s, not prog.fdg:%d" % (top.get("source", {}).get("path"), top.get("line"), main_line))
if "main" not in top.get("name", ""):
    fail("top frame is %r, not main" % top.get("name"))
scopes = c.call("scopes", {"frameId": top["id"]})["scopes"]
local = next((s for s in scopes if s["name"].lower().startswith("local")), None)
if not local:
    fail("no Locals scope: %s" % scopes)
else:
    vs = {v["name"]: v for v in c.call("variables", {"variablesReference": local["variablesReference"]})["variables"]}
    want = {"count": "42", "total": "7", "ratio": "2.5", "flag": "true", "c": "Green"}
    for k, v in want.items():
        if k not in vs or vs[k]["value"] != v:
            fail("variable %s is %s, not %s" % (k, vs.get(k, {}).get("value"), v))
    for k, v in {"greeting": '"hello"', "found": "some(1)", "word": '"yes"', "gone": "none", "missing": "none", "s": "Rect(2, 3)", "nums": "len=3"}.items():
        if k not in vs or v not in vs[k]["value"]:
            fail("variable %s is %s, should show %s" % (k, vs.get(k, {}).get("value"), v))
    if any(n.startswith("t") and n[1:].isdigit() for n in vs):
        fail("temporaries in Locals: %s" % sorted(vs))
    nums = vs.get("nums", {}).get("variablesReference", 0)
    items = c.call("variables", {"variablesReference": nums})["variables"] if nums else []
    if [i["value"] for i in items[:3]] != ["1", "2", "3"]:
        fail("items of nums: %s" % [(i["name"], i["value"]) for i in items])
    ages = vs.get("ages", {}).get("variablesReference", 0)
    ents = c.call("variables", {"variablesReference": ages})["variables"] if ages else []
    if [(e["name"], e["value"]) for e in ents] != [('["ann"]', "31"), ('["bob"]', "42")]:
        fail("entries of ages: %s" % [(e["name"], e["value"]) for e in ents])
c.call("next", {"threadId": thread})
stop = c.event("stopped")["body"]
frames = c.call("stackTrace", {"threadId": thread, "startFrame": 0, "levels": 1})["stackFrames"]
if frames[0].get("line") != main_line + 1:
    fail("after next: line %s, not %d" % (frames[0].get("line"), main_line + 1))
ev = c.call("evaluate", {"expression": "total", "frameId": frames[0]["id"], "context": "watch"})
if ev.get("result") != "49":
    fail("evaluate total: %s" % ev.get("result"))
c.call("continue", {"threadId": thread})
c.event("exited")
c.call("disconnect", {"terminateDebuggee": True})
c.p.stdin.close()
c.p.wait(timeout=30)

# a program with an error: the launch fails with the message of the compiler
broken = os.path.join(out, "broken.fdg")
open(broken, "w").write("fn main() {\n\tprint(nope)\n}\n")
c = Client()
c.call("initialize", {"clientID": "test", "adapterID": "fledge"})  # without the optional pathFormat
r = c.response(c.send("launch", {"program": broken}), "launch")
if r.get("success") or "FDG" not in r.get("message", "") or "line 2" not in r.get("message", ""):
    fail("launch of a broken program: %s" % r)
c.p.stdin.close()
c.p.wait(timeout=30)
sys.exit(bad)
