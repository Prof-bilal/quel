import json, time, sys
from http.server import ThreadingHTTPServer, BaseHTTPRequestHandler

import os
LOG = open(os.environ.get('MOCK_LOG', '/tmp/quel-mock-e2e/ws/mock_requests.log'), 'a', buffering=1)

class H(BaseHTTPRequestHandler):
    def log_message(self, fmt, *args): pass
    def _read(self):
        n = int(self.headers.get('content-length', 0) or 0)
        return self.rfile.read(n) if n else b''
    def do_GET(self):
        if self.path.endswith('/models') or self.path == '/v1/models':
            body = json.dumps({"object":"list","data":[{"id":"mock-model","object":"model","created":0,"owned_by":"local"}]}).encode()
            self.send_response(200); self.send_header('content-type','application/json'); self.send_header('content-length',str(len(body))); self.end_headers(); self.wfile.write(body); return
        self.send_response(404); self.end_headers()
    def do_POST(self):
        raw = self._read()
        LOG.write(json.dumps({"path": self.path, "body": raw[:5000].decode('utf-8','replace')}) + "\n"); LOG.flush()
        try: req = json.loads(raw or b'{}')
        except Exception: req = {}
        if '/chat/completions' in self.path:
            stream = bool(req.get('stream'))
            text = "This mock project is a small demo repository. It contains top level files and a README that describes its purpose. The mock response verifies the shared opencode serve daemon pool works end to end with streaming deltas, tool events, and clean shutdown. " * 2
            words = text.split(' ')
            if stream:
                self.send_response(200)
                self.send_header('content-type','text/event-stream'); self.send_header('cache-control','no-cache'); self.end_headers()
                base = {"id":"chatcmpl-mock","object":"chat.completion.chunk","created":int(time.time()),"model":"mock-model"}
                # first chunk role
                def send(obj):
                    self.wfile.write(("data: " + json.dumps(obj) + "\n\n").encode()); self.wfile.flush()
                send({**base, "choices":[{"index":0,"delta":{"role":"assistant","content":""},"finish_reason":None}]})
                for w in words:
                    send({**base, "choices":[{"index":0,"delta":{"content":w+" "},"finish_reason":None}]})
                    time.sleep(0.01)
                send({**base, "choices":[{"index":0,"delta":{},"finish_reason":"stop"}]})
                def send_usage():
                    send({**base, "choices":[],"usage":{"prompt_tokens":10,"completion_tokens":20,"total_tokens":30}})
                send_usage()
                self.wfile.write(b"data: [DONE]\n\n"); self.wfile.flush()
            else:
                body = json.dumps({"id":"chatcmpl-mock","object":"chat.completion","created":int(time.time()),"model":"mock-model","choices":[{"index":0,"message":{"role":"assistant","content":text},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":20,"total_tokens":30}}).encode()
                self.send_response(200); self.send_header('content-type','application/json'); self.send_header('content-length',str(len(body))); self.end_headers(); self.wfile.write(body)
            return
        if '/responses' in self.path:
            text = "This mock project is a small demo repository. It contains top level files and a README that describes its purpose. The mock response verifies the shared opencode serve daemon pool works end to end with streaming deltas, tool events, and clean shutdown. " * 2
            resp_id = "resp_mock_" + str(int(time.time()*1000))
            item_id = "msg_mock_" + str(int(time.time()*1000))
            model = req.get("model", "mock-model")
            if req.get("stream"):
                self.send_response(200)
                self.send_header('content-type','text/event-stream')
                self.send_header('cache-control','no-cache')
                self.end_headers()
                seq = 0
                def emit(etype, obj):
                    nonlocal seq
                    obj = {"type": etype, "sequence_number": seq, **obj}
                    seq += 1
                    self.wfile.write(("event: " + etype + "\ndata: " + json.dumps(obj) + "\n\n").encode())
                    self.wfile.flush()
                def resp(status, output, usage=None):
                    r = {"id": resp_id, "object": "response", "created_at": int(time.time()), "status": status, "model": model, "output": output, "error": None, "incomplete_details": None, "instructions": None, "metadata": {}, "parallel_tool_calls": False, "temperature": 1.0, "tool_choice": "auto", "tools": [], "top_p": 1.0}
                    if usage: r["usage"] = usage
                    return r
                msg_item = {"id": item_id, "type": "message", "status": "in_progress", "role": "assistant", "content": []}
                emit("response.created", {"response": resp("in_progress", [])})
                emit("response.in_progress", {"response": resp("in_progress", [])})
                emit("response.output_item.added", {"output_index": 0, "item": msg_item})
                emit("response.content_part.added", {"item_id": item_id, "output_index": 0, "content_index": 0, "part": {"type": "output_text", "text": "", "annotations": []}})
                for w in text.split(' '):
                    emit("response.output_text.delta", {"item_id": item_id, "output_index": 0, "content_index": 0, "delta": w + " ", "logprobs": []})
                    time.sleep(0.01)
                full = text + " " if not text.endswith(" ") else text
                emit("response.output_text.done", {"item_id": item_id, "output_index": 0, "content_index": 0, "text": full, "logprobs": []})
                emit("response.content_part.done", {"item_id": item_id, "output_index": 0, "content_index": 0, "part": {"type": "output_text", "text": full, "annotations": []}})
                done_item = {"id": item_id, "type": "message", "status": "completed", "role": "assistant", "content": [{"type": "output_text", "text": full, "annotations": []}]}
                emit("response.output_item.done", {"output_index": 0, "item": done_item})
                usage = {"input_tokens": 10, "input_tokens_details": {"cached_tokens": 0}, "output_tokens": 20, "output_tokens_details": {"reasoning_tokens": 0}, "total_tokens": 30}
                emit("response.completed", {"response": resp("completed", [done_item], usage)})
                self.wfile.write(b"data: [DONE]\n\n"); self.wfile.flush()
            else:
                body = json.dumps({"id": resp_id, "object": "response", "created_at": int(time.time()), "status": "completed", "model": model, "output": [{"type": "message", "id": item_id, "status": "completed", "role": "assistant", "content": [{"type": "output_text", "text": text, "annotations": []}]}], "usage": {"input_tokens": 10, "output_tokens": 20, "total_tokens": 30}}).encode()
                self.send_response(200); self.send_header('content-type','application/json'); self.send_header('content-length',str(len(body))); self.end_headers(); self.wfile.write(body)
            return
        if '/messages' in self.path:
            body = json.dumps({"id":"msg_mock","type":"message","role":"assistant","model":"mock-model","content":[{"type":"text","text":"Mock anthropic response."}],"stop_reason":"end_turn","usage":{"input_tokens":10,"output_tokens":5}}).encode()
            self.send_response(200); self.send_header('content-type','application/json'); self.send_header('content-length',str(len(body))); self.end_headers(); self.wfile.write(body); return
        self.send_response(404); self.end_headers()

port = int(sys.argv[1]) if len(sys.argv) > 1 else 47970
ThreadingHTTPServer(('127.0.0.1', port), H).serve_forever()
