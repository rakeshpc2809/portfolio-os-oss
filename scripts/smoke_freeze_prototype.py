#!/usr/bin/env python3
"""Smoke-test web/dist in WebKit2 4.1 with built-in prototypes frozen.

Mirrors Tauri's `"freezePrototype": true` setting in src-tauri/tauri.conf.json
so dependencies like d3-color that mutate Object.prototype heirs fail loudly
before release.
"""

from __future__ import annotations

import http.server
import json
import sys
import threading
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("WebKit2", "4.1")
from gi.repository import GLib, Gtk, WebKit2  # noqa: E402

FREEZE_JS = """
(() => {
  Object.freeze(Object.prototype);
  Object.freeze(Array.prototype);
  Object.freeze(Function.prototype);
  Object.freeze(String.prototype);
  Object.freeze(Number.prototype);
  window.__smokeErrors = [];
  window.addEventListener('error', (e) => window.__smokeErrors.push(e.message || String(e)));
  window.addEventListener('unhandledrejection', (e) => window.__smokeErrors.push(String(e.reason)));
})();
"""


def main() -> int:
    dist_dir = Path(sys.argv[1] if len(sys.argv) > 1 else "web/dist").resolve()
    if not (dist_dir / "index.html").is_file():
        print(f"ERROR: {dist_dir / 'index.html'} not found", file=sys.stderr)
        return 2

    class QuietHandler(http.server.SimpleHTTPRequestHandler):
        def __init__(self, *args, **kwargs):
            super().__init__(*args, directory=str(dist_dir), **kwargs)

        def log_message(self, format, *args):  # noqa: A002
            pass

    httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), QuietHandler)
    port = httpd.server_address[1]
    threading.Thread(target=httpd.serve_forever, daemon=True).start()

    result = {"ok": False, "detail": "timed out"}

    ucm = WebKit2.UserContentManager()
    ucm.add_script(
        WebKit2.UserScript(
            FREEZE_JS,
            WebKit2.UserContentInjectedFrames.TOP_FRAME,
            WebKit2.UserScriptInjectionTime.START,
            None,
            None,
        )
    )

    wv = WebKit2.WebView.new_with_user_content_manager(ucm)

    def check() -> bool:
        js = (
            "JSON.stringify({"
            "len: (document.getElementById('app')?.innerHTML || '').length, "
            "errors: window.__smokeErrors || []"
            "})"
        )

        def on_res(view, res, _data):
            raw = view.evaluate_javascript_finish(res).to_string()
            data = json.loads(raw)
            result["detail"] = raw
            result["ok"] = data["len"] > 0 and len(data["errors"]) == 0
            Gtk.main_quit()

        wv.evaluate_javascript(js, -1, None, None, None, on_res, None)
        return False

    def on_load(_view, event):
        if event == WebKit2.LoadEvent.FINISHED:
            GLib.timeout_add(800, check)

    wv.connect("load-changed", on_load)
    wv.load_uri(f"http://127.0.0.1:{port}/index.html")
    GLib.timeout_add(15000, lambda: (Gtk.main_quit(), False)[1])
    Gtk.main()
    httpd.shutdown()

    print(f"freezePrototype smoke test: {result['detail']}")
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
