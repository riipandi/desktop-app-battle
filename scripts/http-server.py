#!/usr/bin/env python3
"""Local HTTP fixture server for the fetch benchmarks (stdlib only).

Serves files from a fixtures directory (see scripts/http-fixtures.sh).
Optional query parameter `delay_ms=<n>` (0-10000) delays the response to
simulate a slow network while keeping results reproducible.

Usage: scripts/http-server.py <fixtures-dir> [--port 8787]
"""

import argparse
import os
import sys
import time
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit


class Handler(SimpleHTTPRequestHandler):
    def do_GET(self):  # noqa: N802 (stdlib naming)
        query = parse_qs(urlsplit(self.path).query)
        try:
            delay = int(query.get("delay_ms", ["0"])[0])
        except ValueError:
            delay = 0
        if 0 < delay <= 10_000:
            time.sleep(delay / 1000)
        super().do_GET()

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def log_message(self, fmt, *args):  # keep benchmark output quiet
        pass


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("fixtures", help="directory created by http-fixtures.sh")
    parser.add_argument("--port", type=int, default=8787)
    args = parser.parse_args()

    if not os.path.isfile(os.path.join(args.fixtures, "items.json")):
        print(f"error: {args.fixtures}/items.json not found; run scripts/http-fixtures.sh first",
              file=sys.stderr)
        return 1

    ThreadingHTTPServer.daemon_threads = True
    ThreadingHTTPServer.request_queue_size = 256
    server = ThreadingHTTPServer(
        ("127.0.0.1", args.port), partial(Handler, directory=args.fixtures)
    )
    print(f"serving {args.fixtures} on http://127.0.0.1:{args.port}", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    return 0


if __name__ == "__main__":
    sys.exit(main())
