#!/usr/bin/python3 -I
"""Simulated server that is not an inference engine, like ComfyUI.

`queue.json` in HOME is what `/queue` answers; `crash-server` makes it exit at once.
"""
import json, os, sys, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

home = os.environ["HOME"]
print("server in", os.getcwd(), *sys.argv[1:], flush=True)
if os.path.exists(f"{home}/crash-server"):
    sys.exit("no module named torch")
time.sleep(0.3)


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        body = {"/stats": {}, "/queue": {"running": []}}.get(self.path)
        if self.path == "/queue" and os.path.exists(f"{home}/queue.json"):
            body = json.load(open(f"{home}/queue.json"))
        data = json.dumps(body).encode()
        self.send_response(404 if body is None else 200)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


port = int(sys.argv[sys.argv.index("--port") + 1])
ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
