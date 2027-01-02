<script lang="ts">
  interface Props {
    open: boolean;
    tokenInput: string;
    message: string | null;
    onTokenInput: (val: string) => void;
    onSave: () => void;
    onClose: () => void;
  }

  let { open, tokenInput, message, onTokenInput, onSave, onClose }: Props = $props();
  let dialogEl = $state<HTMLDialogElement | null>(null);

  $effect(() => {
    if (!dialogEl) return;
    if (open && !dialogEl.open) dialogEl.showModal();
    else if (!open && dialogEl.open) dialogEl.close();
  });
</script>

<dialog
  bind:this={dialogEl}
  class="token-dialog"
  aria-label="Local API Authentication Token"
  onclose={() => {
    if (open) onClose();
  }}
  onclick={(e) => {
    if (e.target === dialogEl) onClose();
  }}
>
  <form
    class="token-panel"
    onsubmit={(e) => {
      e.preventDefault();
      onSave();
    }}
  >
    <div class="token-head">
      <h3>{message ?? 'Connect to your local server'}</h3>
      <p>
        Run <code>cat core-rs/data/.api_auth_token</code> and paste the token below. It is stored
        only in this browser.
      </p>
    </div>

    <label class="sr-only" for="api-auth-token">Local API authentication token</label>
    <input
      id="api-auth-token"
      type="password"
      value={tokenInput}
      oninput={(e) => onTokenInput((e.currentTarget as HTMLInputElement).value)}
      placeholder="Paste API_AUTH_TOKEN"
    />

    <div class="token-actions">
      <button type="button" class="btn-ghost" onclick={onClose}>Cancel</button>
      <button type="submit" class="btn-accent">Connect</button>
    </div>
  </form>
</dialog>

<style>
  .token-dialog {
    padding: 0;
    border: none;
    background: transparent;
    color: var(--ink-primary);
    width: min(460px, calc(100vw - 2rem));
  }

  .token-dialog::backdrop {
    background: oklch(4% 0.01 260 / 0.65);
    backdrop-filter: blur(4px);
  }

  .token-panel {
    background: var(--bg-modal);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-overlay);
    padding: 1.25rem;
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  .token-head h3 {
    margin: 0 0 0.35rem;
    font-size: 1.05rem;
    color: var(--ink-primary);
  }

  .token-head p {
    margin: 0;
    font-size: 0.88rem;
    color: var(--ink-secondary);
    line-height: 1.45;
  }

  .token-panel input {
    width: 100%;
    padding: 0.55rem 0.7rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-input);
    background: var(--bg-canvas);
    color: var(--ink-primary);
    font-family: var(--font-mono);
    font-size: 0.9rem;
  }

  .token-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }

  .btn-ghost {
    border-radius: var(--radius-sm);
    padding: 0.45rem 0.85rem;
    border: 1px solid var(--border-strong);
    background: var(--bg-elevated);
    color: var(--ink-secondary);
    font-size: 0.88rem;
    font-weight: 500;
  }

  .btn-accent {
    border-radius: var(--radius-sm);
    padding: 0.45rem 0.95rem;
    border: 1px solid var(--state-action);
    background: var(--state-action);
    color: var(--bg-canvas);
    font-size: 0.88rem;
    font-weight: 600;
  }
</style>
