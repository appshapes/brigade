"""Offline only: a local connector and a local stand-in for the gateway's listener."""
import http.client
import io
import json
import os
import socket
import tempfile
import threading
import time
import unittest
import urllib.error
import urllib.request
from contextlib import redirect_stderr
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import connector

SECRET = b"0123456789abcdef0123456789abcdef"
TOKEN = b"T0ken-for_tests-0123456789abcdefgh"
# What internal/gateway/webhook.Sign printed for these inputs (go run, 2026-12-22).
GO_BODY = b'{"text":"hi","to":"abcde"}'
GO_SIGNATURE = "v1=8e5f2da1225c22260b5acad64b3bb3656dd64cc33596d45905f9a6278de55bd4"
GO_SIGNATURE_EMPTY = "v1=609d5314d8d96b6a17b76c12c57b276c572c69f7917e23c4cc56c651a738d55c"


def payload(delivery="m-1", body="review my PR?"):
    return {
        "type": "brigade.message", "version": 1, "delivery_id": delivery,
        "message": {"message_id": delivery, "body": body, "hop_count": 0,
                    "from": {"session_id": "s-alice", "session_name": "alice"}},
        "gateway": {"session_id": "s-gw"}, "notice": "…",
    }


class FakeGateway(BaseHTTPRequestHandler):
    """The gateway's listener: refuses a bad signature, keeps what it was sent."""
    got = []
    answer = (202, {"ok": True, "message_id": "m-9", "waiting": ["offline"]})

    def log_message(self, *args):
        pass

    def handle_any(self):
        raw = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        signed = connector.verify(SECRET, self.headers.get("X-Brigade-Timestamp"), self.headers.get("X-Brigade-Signature"), raw)
        status, out = self.answer if signed else (401, {"error": {"code": "unauthenticated"}})
        if signed:
            FakeGateway.got.append((self.command, self.path, raw))
        data = json.dumps(out).encode()
        self.send_response(status)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    do_GET = do_POST = handle_any


def serve(handler):
    server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server, "http://127.0.0.1:%d" % server.server_address[1]


def request(url, body=None, headers=None, method=None):
    req = urllib.request.Request(url, data=body, headers=headers or {}, method=method)
    try:
        with urllib.request.urlopen(req, timeout=5) as resp:
            return resp.status, resp.read()
    except urllib.error.HTTPError as e:
        with e:
            return e.code, e.read()


class SignatureTests(unittest.TestCase):
    def test_sign_is_the_gateways_own(self):
        self.assertEqual(connector.sign(SECRET, 1766400000, GO_BODY), GO_SIGNATURE)
        self.assertEqual(connector.sign(SECRET, 1766400000, b""), GO_SIGNATURE_EMPTY)

    def test_verify(self):
        now = 1766400000
        ok = lambda ts, sig, secret=SECRET, at=now: connector.verify(secret, ts, sig, GO_BODY, now=at)
        self.assertTrue(ok(str(now), GO_SIGNATURE))
        self.assertTrue(ok(str(now), GO_SIGNATURE, at=now + 300))
        self.assertFalse(ok(str(now), GO_SIGNATURE, at=now + 301))
        self.assertFalse(ok(str(now), GO_SIGNATURE, at=now - 301))
        self.assertFalse(ok(str(now), GO_SIGNATURE, secret=b"another-secret-another-secret-0123"))
        self.assertFalse(ok(str(now), GO_SIGNATURE_EMPTY))
        # Each of these is inside the window for int(): only the digit and length checks refuse it.
        for bad_ts in ("", None, "abc", "+" + str(now), " " + str(now), str(now) + "\n", "000" + str(now), "١٧٦٦٤٠٠٠٠٠"):
            self.assertFalse(ok(bad_ts, GO_SIGNATURE), bad_ts)
        for bad_sig in ("", None, "v1=zz", "v2=" + GO_SIGNATURE[3:], "é"):
            self.assertFalse(ok(str(now), bad_sig), bad_sig)


class ConnectorTests(unittest.TestCase):
    def setUp(self):
        FakeGateway.got = []
        FakeGateway.answer = (202, {"ok": True, "message_id": "m-9", "waiting": ["offline"]})
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        gateway, gateway_url = serve(FakeGateway)
        self.inbox = connector.Inbox(os.path.join(self.dir.name, "inbox.json"))
        self.connector = connector.Connector(SECRET, TOKEN, self.inbox, gateway_url, "Frank's Duet")
        server, self.url = serve(connector.make_handler(self.connector))
        for s in (gateway, server):
            self.addCleanup(s.server_close)
            self.addCleanup(s.shutdown)
        self.mcp = self.url + "/mcp/" + TOKEN.decode()

    def hook(self, doc, secret=SECRET, ts=None):
        raw = json.dumps(doc).encode()
        ts = int(time.time()) if ts is None else ts
        return request(self.url + "/hook", raw, {"X-Brigade-Timestamp": str(ts), "X-Brigade-Signature": connector.sign(secret, ts, raw)})

    def rpc(self, method, params=None, url=None, **extra):
        msg = dict({"jsonrpc": "2.0", "id": 1, "method": method}, **extra)
        if params is not None:
            msg["params"] = params
        status, raw = request(url or self.mcp, json.dumps(msg).encode(), {"Content-Type": "application/json"})
        return status, json.loads(raw) if raw else None

    def tool(self, name, args=None):
        status, out = self.rpc("tools/call", {"name": name, "arguments": args or {}})
        self.assertEqual(status, 200)
        return out["result"]["content"][0]["text"], out["result"]["isError"]

    def test_the_hook_keeps_a_signed_message_once(self):
        self.assertEqual(self.hook(payload())[0], 204)
        self.assertEqual(self.hook(payload())[0], 204)  # the gateway's retry of one delivery
        with open(self.inbox.path, encoding="utf-8") as f:
            self.assertEqual([i["delivery_id"] for i in json.load(f)], ["m-1"])
        self.assertEqual(os.stat(self.inbox.path).st_mode & 0o777, 0o600)

    def test_the_hook_refuses_what_is_not_the_gateways(self):
        self.assertEqual(self.hook(payload(), secret=b"another-secret-another-secret-0123")[0], 401)
        self.assertEqual(self.hook(payload(), ts=int(time.time()) - 301)[0], 401)
        self.assertEqual(request(self.url + "/hook", b"{}")[0], 401)
        self.assertEqual(self.hook({"type": "other"})[0], 400)
        self.assertEqual(self.hook([1])[0], 400)
        # Headers only: the connector refuses on the length, before any body is sent.
        conn = http.client.HTTPConnection(self.url[len("http://"):], timeout=5)
        self.addCleanup(conn.close)
        conn.putrequest("POST", "/hook")
        conn.putheader("Content-Length", str(connector.MAX_HOOK_BYTES + 1))
        conn.endheaders()
        self.assertEqual(conn.getresponse().status, 413)
        self.assertFalse(os.path.exists(self.inbox.path))

    def test_only_the_token_opens_the_mcp_path(self):
        for url in (self.url + "/mcp/", self.url + "/mcp/" + "x" * len(TOKEN), self.mcp + "x", self.url + "/"):
            self.assertEqual(self.rpc("tools/list", url=url)[0], 404, url)
        self.assertEqual(request(self.mcp)[0], 405)
        self.assertEqual(request(self.url + "/healthz"), (200, b'{"ok":true}'))

    def test_the_mcp_handshake(self):
        status, out = self.rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}})
        self.assertEqual((status, out["result"]["protocolVersion"]), (200, "2025-06-18"))
        self.assertEqual(self.rpc("initialize", {"protocolVersion": "1999-01-01"})[1]["result"]["protocolVersion"], connector.PROTOCOLS[0])
        status, raw = request(self.mcp, json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}).encode())
        self.assertEqual((status, raw), (202, b""))
        self.assertEqual(self.rpc("ping")[1]["result"], {})
        tools = self.rpc("tools/list")[1]["result"]["tools"]
        self.assertEqual([t["name"] for t in tools], ["brigade_sessions", "brigade_send", "brigade_inbox"])
        self.assertEqual(self.rpc("nope")[1]["error"]["code"], -32601)
        self.assertEqual(self.rpc("tools/call", {"name": "nope"})[1]["error"]["code"], -32602)
        self.assertEqual(self.rpc("tools/list", [1])[1]["error"]["code"], -32602)
        self.assertEqual(request(self.mcp, b"not json")[0], 400)
        self.assertEqual(json.loads(request(self.mcp, b"[]")[1])["error"]["code"], -32600)

    def test_the_inbox_gives_each_message_once_with_the_notice(self):
        self.assertEqual(self.tool("brigade_inbox"), ("No new Brigade messages.", False))
        for n in range(connector.MAX_PER_CALL + 1):
            self.hook(payload("m-%d" % n, "text %d" % n))
        text, is_error = self.tool("brigade_inbox")
        first = json.loads(text)
        self.assertFalse(is_error)
        self.assertEqual(first["notice"], connector.NOTICE)
        self.assertEqual([m["message_id"] for m in first["messages"]], ["m-%d" % n for n in range(connector.MAX_PER_CALL)])
        self.assertEqual((first["messages"][0]["body"], first["messages"][0]["from"]["session_name"], first["more_waiting"]), ("text 0", "alice", 1))
        self.assertEqual([m["message_id"] for m in json.loads(self.tool("brigade_inbox")[0])["messages"]], ["m-%d" % connector.MAX_PER_CALL])
        self.assertEqual(self.tool("brigade_inbox")[0], "No new Brigade messages.")

    def test_send_and_sessions_reach_the_gateway_signed(self):
        text, is_error = self.tool("brigade_send", {"member": "Whiskey", "text": "On it.", "summary": ""})
        self.assertEqual((json.loads(text)["waiting"], is_error), (["offline"], False))
        self.assertFalse(self.tool("brigade_sessions")[1])
        (m1, p1, raw1), (m2, p2, raw2) = FakeGateway.got  # the stand-in kept only what verified
        self.assertEqual((m1, p1, json.loads(raw1)), ("POST", "/v1/messages", {"member": "Whiskey", "text": "On it.", "from": "Frank's Duet"}))
        self.assertEqual((m2, p2, raw2), ("GET", "/v1/sessions", b""))

    def test_send_refuses_fields_that_are_not_its_own(self):
        for args in ({"text": "x", "from": "the owner"}, {"text": "x", "id": "1"}, {"text": 5}, [1]):
            self.assertTrue(self.rpc("tools/call", {"name": "brigade_send", "arguments": args})[1]["result"]["isError"], args)
        self.assertEqual(FakeGateway.got, [])

    def test_a_refusal_of_the_gateway_is_an_error_result(self):
        FakeGateway.answer = (404, {"error": {"code": "not_found", "message": "no such member"}})
        text, is_error = self.tool("brigade_send", {"member": "nobody", "text": "x"})
        self.assertEqual((json.loads(text)["error"]["code"], is_error), ("not_found", True))
        dead = connector.Connector(SECRET, TOKEN, self.inbox, "http://127.0.0.1:1", "x")
        self.assertEqual(dead.call_tool("brigade_sessions", {}), ("the Brigade gateway is not reachable", True))

    def test_the_log_never_has_the_token(self):
        err = io.StringIO()
        with redirect_stderr(err):
            self.rpc("tools/list")
            self.rpc("tools/list", url=self.mcp + "x")
            # A request line that the server cannot parse: its error text quotes the whole line.
            host, port = self.url[len("http://"):].split(":")
            with socket.create_connection((host, int(port)), timeout=5) as sock:
                sock.sendall(b"POST /mcp/" + TOKEN + b" x y HTTP/1.1\r\n\r\n")
                self.assertIn(b" 400 ", sock.recv(4096))
        self.assertIn("POST 200", err.getvalue())
        self.assertIn(" 400", err.getvalue())
        self.assertNotIn(TOKEN.decode(), err.getvalue())

    def test_an_inbox_file_that_is_not_usable_is_an_error_and_not_a_silence(self):
        with open(self.inbox.path, "w", encoding="utf-8") as f:
            f.write("{not json")
        self.assertEqual(self.hook(payload())[0], 500)  # a 5xx: the gateway tries again
        self.assertEqual(self.tool("brigade_inbox"), ("the inbox file of the connector is not usable", True))


class StartTests(unittest.TestCase):
    def test_a_short_secret_or_a_weak_token_stops_the_start(self):
        inbox = connector.Inbox("unused")
        for secret, token in ((b"short", TOKEN), (SECRET, b"short"), (SECRET, b"/" * 40), (SECRET, "é".encode() * 40)):
            with self.assertRaises(SystemExit):
                connector.Connector(secret, token, inbox, "http://127.0.0.1:1", "x")

    def test_a_secret_file_must_be_private(self):
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "secret")
            with open(path, "wb") as f:
                f.write(SECRET + b"\n")
            os.chmod(path, 0o644)
            with self.assertRaises(SystemExit):
                connector.read_private(path, "--secret-file")
            os.chmod(path, 0o600)
            self.assertEqual(connector.read_private(path, "--secret-file"), SECRET)
            with self.assertRaises(SystemExit):
                connector.read_private("secret", "--secret-file")
            os.symlink(path, path + ".link")
            with self.assertRaises(SystemExit):
                connector.read_private(path + ".link", "--secret-file")


if __name__ == "__main__":
    unittest.main()
