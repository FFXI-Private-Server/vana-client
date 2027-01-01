#!/usr/bin/env python3
"""A test server for the browser client, for this computer only: the page from web/dist and the game's files (read
only) from an installed copy.   web/serve.py GAME_FOLDER [PORT]   GAME_FOLDER holds "FINAL FANTASY XI"."""
import http.server, os, re, socket, sys, threading, urllib.parse
from pathlib import Path

HERE = Path(__file__).resolve().parent / "dist"
GAME = Path(sys.argv[1]).resolve()
PORT = int(sys.argv[2]) if len(sys.argv) > 2 else 8099


def manifest():
    out = []
    for d, _, files in os.walk(GAME / "FINAL FANTASY XI"):
        for f in files:
            p = Path(d, f)
            out.append(f"{p.stat().st_size} {p.relative_to(GAME).as_posix()}")
    return "\n".join(sorted(out)).encode()


class Handler(http.server.SimpleHTTPRequestHandler):
    extensions_map = {**http.server.SimpleHTTPRequestHandler.extensions_map, ".wasm": "application/wasm", ".js": "text/javascript"}
    protocol_version = "HTTP/1.1"

    def translate_path(self, path):
        p = urllib.parse.unquote(urllib.parse.urlsplit(path).path).lstrip("/")
        p = re.sub(r"^files/v\d+/", "files/", p)
        root, rel = (GAME, p[6:]) if p.startswith("files/") else (HERE, p or "index.html")
        full = (root / rel).resolve()
        return str(full if full.is_relative_to(root) else root / "missing")

    def tunnel(self):
        """The page's sockets, to web/bridge.py on the next port up."""
        s = socket.create_connection(("127.0.0.1", PORT + 1))
        head = [self.requestline] + [f"{k}: {v}" for k, v in self.headers.items()]
        s.sendall("\r\n".join(head + ["", ""]).encode("latin-1"))

        def back():
            while b := s.recv(65536):
                self.wfile.write(b)

        threading.Thread(target=back, daemon=True).start()
        while b := self.rfile.read1(65536):
            s.sendall(b)
        s.close()
        self.close_connection = True

    def do_POST(self):
        """The website's part (the players' files), from the site on this computer."""
        import urllib.error, urllib.request
        body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        try:
            a = urllib.request.urlopen(urllib.request.Request("http://127.0.0.1:3100" + self.path, body, {"Content-Type": "application/json", "X-Forwarded-Host": self.headers["Host"], "X-Forwarded-For": os.environ.get("PLAYER_IP", "127.0.0.1"), **{k: self.headers[k] for k in ("Origin", "Cookie") if self.headers[k]}}))
        except urllib.error.HTTPError as e:
            a = e
        b = a.read()
        self.send_response(a.status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(b)))
        for c in a.headers.get_all("Set-Cookie") or []:
            self.send_header("Set-Cookie", c)
        self.end_headers()
        self.wfile.write(b)

    def do_GET(self):
        if self.path.startswith("/play/net/"):
            return self.tunnel()
        if self.path == "/files/manifest.txt":
            b = manifest()
            self.send_response(200)
            self.send_header("Content-Length", str(len(b)))
            self.end_headers()
            self.wfile.write(b)
        elif r := re.fullmatch(r"bytes=(\d+)-(\d+)", self.headers.get("Range", "")):
            try:
                with open(self.translate_path(self.path), "rb") as f:
                    size = os.fstat(f.fileno()).st_size
                    f.seek(int(r[1]))
                    b = f.read(int(r[2]) - int(r[1]) + 1)
            except OSError:
                return self.send_error(404)
            self.send_response(206)
            self.send_header("Content-Range", f"bytes {r[1]}-{int(r[1]) + len(b) - 1}/{size}")
            self.send_header("Content-Length", str(len(b)))
            self.end_headers()
            self.wfile.write(b)
        else:
            super().do_GET()

    def end_headers(self):
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
        self.send_header("Cache-Control", "no-cache")
        super().end_headers()

    def handle(self):
        # A page closed half-way through a file.
        try:
            super().handle()
        except (ConnectionError, TimeoutError):
            pass

    def log_message(self, fmt, *a):
        if os.environ.get("LOG_ALL") or len(a) > 1 and str(a[1]) not in ("200", "304"):
            super().log_message(fmt, *a)


http.server.ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
