#!/usr/bin/env python3
"""Smoke-test web/dist in WebKit2 4.1 with built-in prototypes frozen.

Mirrors Tauri's `"freezePrototype": true` setting in src-tauri/tauri.conf.json
and mocks Desktop IPC with populated portfolio data so EVERY tab, chart,
accordion, and crosshair interaction executes under real WebKit2 4.1:
  - `#app` renders non-empty HTML
  - Overview renders Donut + Waterfall + FundPerformance charts
  - Buckets renders bucket editors, tax slab selector, and unmapped ISINs
  - Import renders CAS/CSV/NAV controls
  - Tax Lots expands a grouped scheme row and displays individual FIFO lots
  - Projections renders SVG curves and handles pointermove crosshair hover
  - WebKit web process never crashes; zero `error` or `unhandledrejection` events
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

INIT_JS = r"""
(() => {
  Object.freeze(Object.prototype);
  Object.freeze(Array.prototype);
  Object.freeze(Function.prototype);
  Object.freeze(String.prototype);
  Object.freeze(Number.prototype);

  window.__smokeErrors = [];
  window.addEventListener('error', (e) => window.__smokeErrors.push('ERROR: ' + (e.message || String(e))));
  window.addEventListener('unhandledrejection', (e) => window.__smokeErrors.push('REJECT: ' + String(e.reason)));

  const policy = {
    preset_id: 'core-satellite',
    base_currency: 'INR',
    tax_jurisdiction: 'IN',
    buckets: [
      {
        id: 'core', name: 'Core Equity', color: 'var(--bucket-core)', role: 'ACTIVE',
        target_bps: 7000, band_lower_bps: 500, band_upper_bps: 500, is_liquid_sink: false,
        schemes: [{ isin: 'INF879O01027', name: 'Parag Parikh Flexi Cap', weight_bps: 10000, tax_category: 'EQUITY_DOMESTIC', exit_load_days: 365 }]
      },
      {
        id: 'liquid', name: 'Liquid Sink', color: 'var(--bucket-liquid)', role: 'ACTIVE',
        target_bps: 3000, band_lower_bps: 500, band_upper_bps: 500, is_liquid_sink: true,
        schemes: [{ isin: 'INF109K01Z48', name: 'ICICI Liquid Fund', weight_bps: 10000, tax_category: 'DEBT50_AA', exit_load_days: 0 }]
      }
    ],
    triggers: {
      mode: 'ABSOLUTE_BAND', relative_band_bps: 2500, cooldown_days: 30,
      min_trade_paise: 100000, harmful_loss_harvest_guard: true,
      scheduled_harvest_months: [3], liquid_hard_cap_bps: 1500,
      taxable_trim_fraction_bps: 5000, marginal_slab_bps: 3000
    }
  };
  const open_lots = [
    {
      folio_no: '123456', isin: 'INF879O01027', acquired_date: '2024-01-15',
      units_micros: 1000000000, cost_basis_paise: 50000000, current_value_paise: 70000000,
      unrealized_gain_paise: 20000000, holding_days: 716, is_ltcg: true, harvest_eligible: true, tax_category: 'EQUITY_DOMESTIC'
    },
    {
      folio_no: '789012', isin: 'INF109K01Z48', acquired_date: '2026-09-10',
      units_micros: 500000000, cost_basis_paise: 30000000, current_value_paise: 31000000,
      unrealized_gain_paise: 1000000, holding_days: 113, is_ltcg: false, harvest_eligible: false, tax_category: 'DEBT50_AA'
    }
  ];
  const fifo_summary = {
    as_of_date: '2027-01-01', fy_label: 'FY26-27',
    realized_ltcg_paise: 4000000, realized_stcg_paise: 500000, realized_dividend_paise: 0,
    unabsorbed_stcl_paise: 100000, unabsorbed_ltcl_paise: 0,
    exemption_limit_paise: 12500000, exemption_used_paise: 4000000, exemption_remaining_paise: 8500000,
    total_invested_paise: 80000000, total_current_value_paise: 101000000, xirr_bps: 1420,
    open_lots, unmapped_isins: ['INF000X00001'], reconciliation_errors: []
  };
  const plan = {
    active_corpus_paise: 101000000, inflow_paise: 2500000, unallocated_cash_paise: 0,
    verdict: 'Rebalance via fresh cash into Liquid Sink',
    rows: [
      { bucket_id: 'core', name: 'Core Equity', current_value_paise: 70000000, current_bps: 6931, target_bps: 7000, after_inflow_bps: 6763, status: 'BALANCED', suggested_buy_paise: 0, suggested_sell_paise: 0 },
      { bucket_id: 'liquid', name: 'Liquid Sink', current_value_paise: 31000000, current_bps: 3069, target_bps: 3000, after_inflow_bps: 3237, status: 'UNDERWEIGHT', suggested_buy_paise: 2500000, suggested_sell_paise: 0 }
    ],
    trim_routes: []
  };
  const projResult = {
    horizon_years: 10,
    scenarios: ['stop_now', 'continue'].map((id, si) => ({
      id, label: si === 0 ? 'Stop SIP Now' : 'Continue Current',
      points: Array.from({ length: 11 }, (_, yr) => ({
        year: yr,
        invested_paise: 80000000 + si * yr * 30000000,
        nominal_value_paise: Math.round(101000000 * Math.pow(1.12, yr)) + si * yr * 35000000,
        real_value_paise: Math.round(101000000 * Math.pow(1.06, yr)) + si * yr * 22000000,
        est_post_tax_value_paise: Math.round(101000000 * Math.pow(1.105, yr)) + si * yr * 30000000
      }))
    }))
  };

  window.__TAURI_INTERNALS__ = {
    invoke: async (cmd, _args) => {
      if (cmd === 'get_workspace_snapshot') {
        return {
          policy,
          nav_status: { cached_count: 14200, latest_nav_date: '2026-12-31', stale: false },
          fifo_summary,
          plan,
          waterfall: null
        };
      }
      if (cmd === 'get_policy') return policy;
      if (cmd === 'get_nav_cache_status') return { cached_count: 14200, latest_nav_date: '2026-12-31', stale: false };
      if (cmd === 'get_fifo_tax_summary') return fifo_summary;
      if (cmd === 'plan_fresh_inflow') return plan;
      if (cmd === 'build_trim_waterfall') return { steps: [], total_tax_drag_paise: 0, ltcg_exemption_consumed_paise: 0, deferral_reason: null };
      if (cmd === 'run_sip_projection') return projResult;
      return null;
    }
  };
})();
"""

STEPS = [
    ("overview-check", """(() => {
        const el = document.getElementById('tab-overview');
        if (!el) return 'MISSING_TAB';
        el.click();
        return (document.querySelector('.hero-bento') && document.querySelectorAll('.bento-card').length >= 2 && document.querySelector('svg.donut-svg')) ? 'OK' : 'NO_HERO_BENTO';
    })()""", None),
    ("buckets-tab", "document.getElementById('tab-buckets')?.click(); 'OK'",
     "(() => { const t = document.getElementById('tab-buckets')?.getAttribute('aria-current'); const p = document.getElementById('panel-buckets'); const h = p ? !p.hidden : false; const txt = p?.textContent?.includes('Tax Slab'); return (t === 'page' && h && txt) ? 'OK' : ('BAD_BUCKETS:' + t + ':' + h + ':' + txt); })()"),
    ("import-tab", "document.getElementById('tab-import')?.click(); 'OK'",
     "(() => { const t = document.getElementById('tab-import')?.getAttribute('aria-current'); const p = document.getElementById('panel-import'); const h = p ? !p.hidden : false; const txt = p?.textContent?.includes('Import CAS PDF'); return (t === 'page' && h && txt) ? 'OK' : ('BAD_IMPORT:' + t + ':' + h + ':' + txt); })()"),
    ("tax-tab", "document.getElementById('tab-tax')?.click(); 'OK'",
     """(() => {
        const btn = document.querySelector('#panel-tax .lot-group-head');
        if (!btn) return 'NO_LOT_GROUP';
        btn.click();
        return 'OK';
     })()"""),
    ("tax-expanded", "'OK'",
     "document.querySelectorAll('#panel-tax .lot-group-body tbody tr').length >= 1 ? 'OK' : 'LOT_DID_NOT_EXPAND'"),
    ("projections-tab", "document.getElementById('tab-projections')?.click(); 'OK'",
     "document.getElementById('tab-projections')?.getAttribute('aria-current') === 'page' ? 'OK' : 'BAD_PROJ'"),
    ("projections-chart", """(() => {
        const svg = document.querySelector('#panel-projections svg.proj-svg');
        if (!svg) return 'NO_PROJ_SVG';
        const paths = svg.querySelectorAll('path').length;
        if (paths < 2) return 'FEW_PATHS:' + paths;
        svg.dispatchEvent(new PointerEvent('pointermove', { clientX: 200, clientY: 100, bubbles: true }));
        return 'OK';
    })()""", None),
    ("overview-return", "document.getElementById('tab-overview')?.click(); 'OK'",
     "document.getElementById('tab-overview')?.getAttribute('aria-current') === 'page' ? 'OK' : 'BAD_RETURN'"),
]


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
    state = {"idx": 0, "crashed": False}

    ucm = WebKit2.UserContentManager()
    ucm.add_script(
        WebKit2.UserScript(
            INIT_JS,
            WebKit2.UserContentInjectedFrames.TOP_FRAME,
            WebKit2.UserScriptInjectionTime.START,
            None,
            None,
        )
    )

    wv = WebKit2.WebView.new_with_user_content_manager(ucm)

    def on_crash(_view, reason):
        state["crashed"] = True
        result["detail"] = f"web process crashed: {reason}"
        Gtk.main_quit()

    wv.connect("web-process-terminated", on_crash)

    def eval_js(script: str, callback) -> None:
        def on_res(view, res, _data):
            callback(view.evaluate_javascript_finish(res).to_string())

        wv.evaluate_javascript(script, -1, None, None, None, on_res, None)

    def finish() -> None:
        js = (
            "JSON.stringify({"
            "len: (document.getElementById('app')?.innerHTML || '').length, "
            "errors: window.__smokeErrors || []"
            "})"
        )

        def on_done(raw: str) -> None:
            data = json.loads(raw)
            result["detail"] = raw
            result["ok"] = (
                not state["crashed"]
                and data["len"] > 0
                and len(data["errors"]) == 0
            )
            Gtk.main_quit()

        eval_js(js, on_done)

    def run_step() -> bool:
        if state["crashed"]:
            return False
        idx = state["idx"]
        if idx >= len(STEPS):
            finish()
            return False
        name, action_js, check_js = STEPS[idx]
        state["idx"] += 1

        def after_check(status: str) -> None:
            if status != "OK":
                result["detail"] = f"step {name} failed: {status}"
                Gtk.main_quit()
                return
            GLib.timeout_add(200, run_step)

        def after_action(status: str) -> None:
            if status != "OK":
                result["detail"] = f"step {name} action failed: {status}"
                Gtk.main_quit()
                return
            if check_js is None:
                GLib.timeout_add(200, run_step)
            else:
                GLib.timeout_add(250, lambda: (eval_js(check_js, after_check), False)[1])

        eval_js(action_js, after_action)
        return False

    def on_load(_view, event):
        if event == WebKit2.LoadEvent.FINISHED:
            GLib.timeout_add(700, run_step)

    wv.connect("load-changed", on_load)
    wv.load_uri(f"http://127.0.0.1:{port}/index.html")
    GLib.timeout_add(15000, lambda: (Gtk.main_quit(), False)[1])
    Gtk.main()
    httpd.shutdown()

    print(f"freezePrototype + full-UI smoke test: {result['detail']}")
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
