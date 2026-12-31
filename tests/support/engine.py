#!/usr/bin/python3 -I
"""Simulated inference engine: `engine serve FILE --alias NAME --port N`.

Files in HOME change its behaviour: `crash-<alias>` makes it exit while starting,
`busy` holds a request open until the file is removed, `answer` is what the model says.
"""
import json, os, sys, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

home = os.environ["HOME"]
flag = lambda name: sys.argv[sys.argv.index(name) + 1]
alias, port = flag("--alias"), int(flag("--port"))
print("engine", *sys.argv[1:], flush=True)
if os.path.exists(f"{home}/crash-{alias}"):
    sys.exit(f"cannot allocate memory for {alias}")
state = {"asleep": False, "paused": False}
ready_at = time.time() + 0.8
busy = lambda: os.path.exists(f"{home}/busy")


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def answer(self, code, body):
        data = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path == "/health":
            # Like Basalt: 200 before the load begins, 503 during it, 200 after it.
            if time.time() < ready_at - 0.4:
                return self.answer(200, {"status": "ok", "loaded": False, "loading": False})
            if time.time() < ready_at:
                return self.answer(503, {"status": "loading", "loaded": False, "loading": True, "percent": 42.0})
            return self.answer(200, {"status": "ok", "loaded": True, "loading": False})
        if self.path == "/v1/models":
            return self.answer(200, {"data": [{"id": alias}]})
        if self.path == "/v1/status":
            return self.answer(200, {"external_sleep": state["asleep"]})
        if self.path == "/metrics":
            try:
                return self.answer(200, json.load(open(f"{home}/metrics.json")))
            except FileNotFoundError:
                totals = {"requests": 3, "prompt": 40, "written": 589}
                live = {"state": "asleep" if state["asleep"] else "idle"}
                return self.answer(200, {"live": live, "totals": totals})
        self.answer(404, {})

    def do_POST(self):
        size = int(self.headers.get("Content-Length", 0))
        body = json.loads(self.rfile.read(size) or b"{}")
        with open(f"{home}/engine-calls", "a") as f:
            f.write(f"{alias} {self.path} {json.dumps(body)}\n")
        if self.path == "/v1/chat/completions":
            text = open(f"{home}/answer").read()
            choice = {"message": {"role": "assistant", "content": text}, "finish_reason": "stop"}
            return self.answer(200, {"choices": [choice], "usage": {"prompt_tokens": 9, "completion_tokens": 2}})
        if self.path == "/pause":
            state["paused"] = True
            return self.answer(200, {"unload": "busy" if busy() else "unloaded"})
        if self.path == "/sleep":
            if busy():
                return self.answer(409, {"status": "busy", "reason": "a request is running"})
            state["asleep"] = True
            return self.answer(200, {"status": "asleep"})
        if self.path == "/wake":
            state.update(asleep=False, paused=False)
            return self.answer(200, {"status": "awake"})
        self.answer(404, {})


ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
