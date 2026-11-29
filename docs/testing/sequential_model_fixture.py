"""Two fixed loopback-only model responders for the real R14 orchestration replay."""

from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import re
import select
import socket
import threading
import time


AZURE = "r14-azure"
EMBER = "r14-ember"
BRIEF = "Design one 390×844 mobile dashboard for a neighborhood library"
CASES = ("serial", "queued", "cancel", "parallel", "layout", "style", "creative",
         "skip", "failed", "five", "six")


def lineage_from_prompt(prompt):
    match = re.search(r"Variation ([A-F]), predecessor ([A-F]) \(the last committed result\)", prompt)
    if not match:
        return None
    mode = re.search(r"Iteration mode: (layout|style|creative)\.", prompt).group(1)
    roots, _ = json.JSONDecoder().raw_decode(prompt.split("Predecessor layers (editable IDs):\n", 1)[1])
    return match[1], match[2], mode, roots


def find_named(nodes, name):
    for node in nodes:
        if node.get("name") == name:
            return node
        child = find_named(node.get("children", []), name)
        if child:
            return child
    return None


def iteration_reply(lineage, planner, family, case, title, color):
    slot, _, mode, roots = lineage
    if planner:
        return json.dumps({"summary": f"Edit the inherited Library Overview using {mode}",
                           "inspiration": "museum wayfinding" if mode == "creative" else None})
    section = find_named(roots, "Library Overview")
    assert section and section["id"], roots
    if case == "failed" and slot == "B":
        return f'D({json.dumps(roots[0]["id"])});'
    if mode == "layout":
        node = section
        fields = {"gap": 31 + (ord(slot) - 65) * 7}
    elif mode == "style":
        node = section
        fields = {"fill": "#E18966" if slot == "B" else color}
    else:
        node = find_named(roots, "Title")
        fields = {"content": f"{title} {case} {slot}" if family == "14"
                  else f'{node["content"]} → exhibit {slot}'}
    return f'U({json.dumps(node["id"])}, {json.dumps(fields)});'


class Trace:
    def __init__(self):
        self.lock = threading.Lock()
        self.t0 = time.monotonic_ns()
        self.rows = []
        self.live = set()
        self.holds = set()
        self.peak = {}

    def hold(self, case, *directions):
        with self.lock:
            self.holds.update((case, slot) for slot in directions)

    def release(self, case):
        with self.lock:
            self.holds = {key for key in self.holds if key[0] != case}

    def start(self, case, slot, model, phase):
        with self.lock:
            req = len(self.rows)
            self.live.add((case, req))
            count = sum(active_case == case for active_case, _ in self.live)
            self.peak[case] = max(count, self.peak.get(case, 0))
            self.rows.append({"event":"start", "ms":self.ms(), "case":case,
                              "slot":slot, "model":model, "phase":phase, "request":req, "inflight":count})
            return req

    def is_held(self, case, slot):
        with self.lock:
            return (case, slot) in self.holds

    def finish(self, case, req, outcome):
        with self.lock:
            self.live.remove((case, req))
            self.rows.append({"event":outcome, "ms":self.ms(), "case":case, "request":req,
                              "inflight":sum(c == case for c, _ in self.live)})

    def ms(self):
        return (time.monotonic_ns() - self.t0) / 1_000_000

    def snapshot(self):
        with self.lock:
            return {"peak":dict(self.peak), "events":list(self.rows), "active":sorted(self.live)}

    def starts(self, case):
        return [row for row in self.snapshot()["events"] if row["case"] == case and row["event"] == "start"]


def server_for(trace, model, title, color, observe=None):
    class Handler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, *_):
            return

        def do_POST(self):
            size = int(self.headers["Content-Length"])
            body = json.loads(self.rfile.read(size))
            prompt = "\n".join(m.get("content","") for m in body["messages"] if isinstance(m.get("content"), str))
            label = re.search(r"R(14|269)-([a-z]+)\b", prompt)
            direction = re.search(r"This is ONE independent design direction \(Direction ([A-F])\)", prompt)
            lineage = lineage_from_prompt(prompt)
            if (self.path != "/v1/chat/completions" or body["model"] != model or not label
                    or label[2] not in CASES or not (direction or lineage)):
                self.send_error(400, "Unexpected local fixture request")
                return
            family, case = label[1], label[2]
            slot = lineage[0] if lineage else direction[1]
            planner = "PLAN OUTPUT SHAPE" in prompt or "Plan one variation of the editable predecessor" in prompt
            if observe is not None:
                observe(case, slot, model, "planner" if planner else "generator", prompt)
            req = trace.start(case, slot, model, "planner" if planner else "generator")
            outcome = "response-complete"
            self.close_connection = True
            try:
                if lineage:
                    text = iteration_reply(lineage, planner, family, case, title, color)
                elif planner:
                    text = json.dumps({
                        "rootFrame":{"id":"root", "name":"Library", "width":390, "height":844,
                                     "layout":"vertical", "fill":[{"type":"solid","color":"#FFFFFF"}]},
                        "sharedContext":{},
                        "subtasks":[{"id":"hero","label":"Library Overview","region":{"width":390,"height":250}}],
                    })
                else:
                    section = {"type":"frame", "name":"Library Overview", "x":0,"y":0,"width":390,"height":250,
                               "layout":"vertical","padding":24,"gap":12,
                               "fill":[{"type":"solid","color":color}],
                               "children":[{"type":"text","name":"Title","content":f"{title} {case} {slot}",
                                            "fontSize":24,"fill":"#FFFFFF"},
                                           {"type":"text","name":"Detail","content":"Local library dashboard",
                                            "fontSize":16,"fill":"#FFFFFF"}]}
                    text = f"I(null, {json.dumps(section)});"
                data = json.dumps({"choices":[{"delta":{"content": text}}]})
                sse = f"data: {data}\n\ndata: [DONE]\n\n".encode()
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.send_header("Content-Length", str(len(sse)))
                self.send_header("Connection", "close")
                self.end_headers()
                # A real response stays in flight until released or the
                # transport closes the socket. Log that peer-close separately.
                limit = time.monotonic() + 18
                while not planner and trace.is_held(case, slot) and time.monotonic() < limit:
                    readable, _, _ = select.select([self.connection], [], [], .01)
                    if readable and self.connection.recv(1, socket.MSG_PEEK) == b"":
                        outcome = "peer-closed"
                        return
                time.sleep(.04)
                self.wfile.write(sse)
                self.wfile.flush()
            except (BrokenPipeError, ConnectionResetError):
                outcome = "peer-closed"
            finally:
                trace.finish(case, req, outcome)

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    server.daemon_threads = True
    config = {"id":model, "preset":"custom","kind":"openai-compat",
              "api_key":"local-fixture-not-a-secret","display_name":title,
              "model":model,"base_url":f"http://127.0.0.1:{server.server_port}/v1",
              "enabled":True}
    return server, config


@contextmanager
def local_models(observe=None):
    trace = Trace()
    servers, configs = zip(*(server_for(trace, model, title, color, observe) for model,title,color in [
        (AZURE,"Azure Library","#37538C"), (EMBER,"Ember Library","#8C4937"),
    ]))
    workers = [threading.Thread(target=server.serve_forever, daemon=True) for server in servers]
    try:
        for worker in workers:
            worker.start()
        yield trace, configs
    finally:
        for case in CASES:
            trace.release(case)
        for server in servers:
            server.shutdown()
            server.server_close()
        for worker in workers:
            worker.join(timeout=2)
