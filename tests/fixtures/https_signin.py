"""A sign-in site on 127.0.0.1 over HTTPS, for tests/live.rs. Takes a certificate and its key, prints its port, then
a line per event the test checks: `focus <element id>` on /login, `secure <n>` when session n is served the signed-in
page.

Made-up credentials only. It never prints a cookie or a typed value."""

import http.server
import secrets
import ssl
import sys
from urllib.parse import parse_qs

USER, PASSWORD = "fixture-user", "fixture-password"
SESSIONS = {}  # sid -> its number, which is what gets printed

LOGIN = """<!doctype html><title>Sign in</title>
<a id="skip" href="#form">Skip to content</a> <a id="home" href="/">Home</a> <a id="about" href="/about">About</a>
<form id="form" method="post" action="/authenticate">
<input id="username" name="username" aria-label="Username">
<input id="password" name="password" type="password" aria-label="Password">
<button type="submit">Sign in</button>
</form>
<script>addEventListener("focusin", e => fetch("/focus?el=" + encodeURIComponent(e.target.id)))</script>"""
HOME = "<!doctype html><title>Home</title><p>Welcome. You are not signed in.</p>"
SECURE = '<!doctype html><title>Secure</title><p id="signed-in">Signed in to the fixture</p>'


class Handler(http.server.BaseHTTPRequestHandler):
    def reply(self, status, body="", headers=()):
        data = body.encode()
        self.send_response(status)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        for name, value in headers:
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(data)

    def session(self):
        for cookie in self.headers.get("Cookie", "").split(";"):
            number = SESSIONS.get(cookie.strip().removeprefix("sid="))
            if number:
                return number
        return None

    def do_GET(self):
        if self.path == "/":
            self.reply(200, HOME)
        elif self.path == "/login":
            self.reply(200, LOGIN)
        elif self.path.startswith("/focus?el="):
            print("focus", self.path.removeprefix("/focus?el="), flush=True)
            self.reply(204)
        elif self.path == "/secure":
            number = self.session()
            if number:
                print("secure", number, flush=True)
                self.reply(200, SECURE)
            else:
                self.reply(302, headers=[("Location", "/login")])
        else:
            self.reply(404)

    def do_POST(self):
        length = int(self.headers.get("Content-Length", 0))
        form = parse_qs(self.rfile.read(length).decode())
        if self.path == "/authenticate" and form.get("username") == [USER] and form.get("password") == [PASSWORD]:
            sid = secrets.token_urlsafe(24)
            SESSIONS[sid] = len(SESSIONS) + 1
            self.reply(303, headers=[("Set-Cookie", f"sid={sid}; Path=/; HttpOnly"), ("Location", "/secure")])
        else:
            self.reply(303, headers=[("Location", "/login")])

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
context.load_cert_chain(sys.argv[1], sys.argv[2])
server.socket = context.wrap_socket(server.socket, server_side=True)
print(server.server_port, flush=True)
server.serve_forever()
