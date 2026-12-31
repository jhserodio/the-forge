#!/usr/bin/python3 -I
"""Simulated server that is not an inference engine, like ComfyUI.

`queue.json` in HOME is what `/queue` answers; `crash-server` makes it exit at once.
Jobs work as in ComfyUI: `jobs.log` keeps what arrived, `picture.png` is what every job
delivers, `job-error` makes jobs fail `job-slow` keeps them running and `view-slow` delays the files.
"""
import json, os, re, sys, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

home = os.environ["HOME"]
print("server in", os.getcwd(), *sys.argv[1:], flush=True)
if os.path.exists(f"{home}/crash-server"):
    sys.exit("no module named torch")
time.sleep(0.3)


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        data = self.rfile.read(int(self.headers["Content-Length"]))
        if self.path == "/api/upload/image":
            name = re.search(rb'filename="([^"]+)"', data)[1].decode()
            content = data.split(b"\r\n\r\n", 2)[2].rsplit(b"\r\n--", 1)[0]
            open(f"{home}/upload-{name}", "wb").write(content)
            return self.answer({"name": name})
        with open(f"{home}/jobs.log", "a") as log:
            log.write(json.dumps([self.path, json.loads(data)]) + "\n")
        if self.path == "/api/prompt" and b"refuse me" in data:
            error = {"message": "Value not in list", "details": "ckpt_name: 'x'"}
            return self.answer({"error": {}, "node_errors": {"1": {"errors": [error]}}}, 400)
        self.answer({"prompt_id": "ticket"})

    def answer(self, body, code=200):
        data = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def job(self):
        if os.path.exists(f"{home}/job-slow"):
            return {}
        if os.path.exists(f"{home}/job-error"):
            why = ["execution_error", {"exception_message": "out of memory\n"}]
            return {"ticket": {"status": {"status_str": "error", "messages": [why]}}}
        jobs = [json.loads(line) for line in open(f"{home}/jobs.log")]
        nodes = [body["prompt"] for path, body in jobs if path == "/api/prompt"][-1]
        files = [{"filename": f"out {i}.png", "subfolder": "", "type": "output"}
                 for i in range(nodes["size"]["inputs"]["batch"])]
        outputs = {n: {"images": files} for n in ("save", "cut") if n in nodes}
        return {"ticket": {"status": {"status_str": "success"}, "outputs": outputs}}

    def do_GET(self):
        if self.path.startswith("/api/view?"):
            open(f"{home}/viewed", "w").close()
            if os.path.exists(f"{home}/view-slow"):
                time.sleep(0.7)
            return self.answer(open(f"{home}/picture.png", "rb").read())
        if self.path.startswith("/api/history/"):
            return self.answer(self.job())
        body = {"/stats": {}, "/queue": {"running": []}}.get(self.path)
        if self.path == "/queue" and os.path.exists(f"{home}/queue.json"):
            body = json.load(open(f"{home}/queue.json"))
        self.answer(body, 404 if body is None else 200)


port = int(sys.argv[sys.argv.index("--port") + 1])
ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
