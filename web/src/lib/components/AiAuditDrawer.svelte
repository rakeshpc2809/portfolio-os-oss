<script lang="ts">
  import { onMount } from 'svelte';
  import { Sparkles, X, Send, ShieldCheck, AlertTriangle } from '@lucide/svelte';
  import { fetchJson } from '../api';

  interface Props {
    onclose: () => void;
  }

  let { onclose }: Props = $props();

  let question = $state('Summarize my 5/25 drift, Sec 198 (112A) tax status, and FIRE readiness.');
  let loading = $state(false);
  let aiStatus = $state<{ engine: string; status: string } | null>(null);
  let result = $state<{
    engine: string;
    report: {
      headline: string;
      drift_actions: string[];
      tax_actions: string[];
      risk_warnings: string[];
    };
  } | null>(null);
  let error = $state<string | null>(null);

  async function checkStatus() {
    try {
      aiStatus = await fetchJson('/ai/status');
    } catch {
      aiStatus = { engine: 'NoLlama (Qwen3-8B-int4)', status: 'OFFLINE' };
    }
  }

  async function runAudit() {
    loading = true;
    error = null;
    try {
      result = await fetchJson('/ai/audit', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ question })
      });
    } catch (e: any) {
      error = e?.message || 'AI Audit request failed';
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    checkStatus();
    runAudit();
  });
</script>

<div
  class="ai-backdrop"
  role="presentation"
  onclick={onclose}
  onkeydown={(e) => { if (e.key === 'Escape') onclose(); }}
>
  <div
    class="ai-drawer"
    role="dialog"
    aria-modal="true"
    aria-label="AI Portfolio Audit"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <div class="ai-header">
      <div class="ai-title-wrap">
        <Sparkles size={18} class="ai-icon" />
        <div>
          <h3>Read-Only AI Audit</h3>
          <span class="ai-sub">
            {aiStatus?.engine ?? 'NoLlama Qwen3-8B-int4'} · <strong>{aiStatus?.status ?? 'CHECKING'}</strong>
          </span>
        </div>
      </div>
      <button type="button" class="ai-close" onclick={onclose} aria-label="Close AI Audit">
        <X size={16} />
      </button>
    </div>

    <div class="ai-body">
      <div class="ai-prompt-row">
        <input
          type="text"
          bind:value={question}
          placeholder="Ask about drift, ITA 2025 taxes, or FIRE..."
          onkeydown={(e) => { if (e.key === 'Enter') runAudit(); }}
        />
        <button type="button" class="ai-run-btn" onclick={runAudit} disabled={loading}>
          <Send size={14} />
          <span>{loading ? 'Auditing...' : 'Audit'}</span>
        </button>
      </div>

      {#if error}
        <div class="ai-error"><AlertTriangle size={14} /> {error}</div>
      {:else if loading && !result}
        <div class="ai-loading">Running grounded audit via NoLlama (OpenVINO GPU)...</div>
      {:else if result}
        <div class="ai-engine-pill">
          <ShieldCheck size={13} />
          <span>Engine: {result.engine} · Grounded on Java DTOs (Read-Only)</span>
        </div>

        <div class="ai-card">
          <h4>{result.report.headline}</h4>
        </div>

        {#if result.report.drift_actions?.length}
          <div class="ai-section">
            <h5>5/25 Drift &amp; Rebalance</h5>
            <ul>{#each result.report.drift_actions as item}<li>{item}</li>{/each}</ul>
          </div>
        {/if}

        {#if result.report.tax_actions?.length}
          <div class="ai-section">
            <h5>Tax &amp; Lot Actions</h5>
            <ul>{#each result.report.tax_actions as item}<li>{item}</li>{/each}</ul>
          </div>
        {/if}

        {#if result.report.risk_warnings?.length}
          <div class="ai-section">
            <h5>Risk &amp; FIRE Notes</h5>
            <ul>{#each result.report.risk_warnings as item}<li>{item}</li>{/each}</ul>
          </div>
        {/if}
      {/if}
    </div>
  </div>
</div>

<style>
  .ai-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(5, 8, 15, 0.72);
    backdrop-filter: blur(6px);
    z-index: 60;
    display: flex;
    justify-content: flex-end;
  }
  .ai-drawer {
    width: min(460px, 100vw);
    height: 100%;
    background: var(--bg-surface, #0f141e);
    border-left: 1px solid var(--border-hairline, rgba(255, 255, 255, 0.1));
    display: flex;
    flex-direction: column;
    padding: 1.25rem;
    gap: 1rem;
    overflow-y: auto;
  }
  .ai-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .ai-title-wrap {
    display: flex;
    align-items: center;
    gap: 0.65rem;
  }
  .ai-title-wrap h3 {
    margin: 0;
    font-size: 1rem;
  }
  .ai-sub {
    font-size: 0.72rem;
    color: var(--text-muted, #94a3b8);
  }
  .ai-close {
    background: none;
    border: 1px solid var(--border-hairline, rgba(255, 255, 255, 0.12));
    color: inherit;
    border-radius: 6px;
    padding: 0.35rem;
    cursor: pointer;
  }
  .ai-body {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
  }
  .ai-prompt-row {
    display: flex;
    gap: 0.5rem;
  }
  .ai-prompt-row input {
    flex: 1;
    padding: 0.55rem 0.7rem;
    border-radius: 6px;
    border: 1px solid var(--border-hairline, rgba(255, 255, 255, 0.14));
    background: rgba(255, 255, 255, 0.04);
    color: inherit;
    font-size: 0.82rem;
  }
  .ai-run-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.55rem 0.85rem;
    border-radius: 6px;
    border: none;
    background: var(--accent-cyan, #22d3ee);
    color: #061018;
    font-weight: 600;
    font-size: 0.8rem;
    cursor: pointer;
  }
  .ai-engine-pill {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.72rem;
    color: var(--accent-emerald-bright, #34d399);
    background: rgba(16, 185, 129, 0.1);
    padding: 0.35rem 0.6rem;
    border-radius: 6px;
  }
  .ai-card {
    padding: 0.85rem;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.03);
    border: 1px solid var(--border-hairline, rgba(255, 255, 255, 0.1));
  }
  .ai-card h4 {
    margin: 0;
    font-size: 0.9rem;
    line-height: 1.4;
  }
  .ai-section h5 {
    margin: 0 0 0.4rem 0;
    font-size: 0.75rem;
    text-transform: uppercase;
    color: var(--text-muted, #94a3b8);
  }
  .ai-section ul {
    margin: 0;
    padding-left: 1.1rem;
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    font-size: 0.82rem;
    line-height: 1.45;
  }
  .ai-loading, .ai-error {
    font-size: 0.82rem;
    padding: 0.75rem;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.03);
  }
  .ai-error {
    color: var(--state-warn, #f59e0b);
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }
</style>
