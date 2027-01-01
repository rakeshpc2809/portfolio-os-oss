<script lang="ts">
  import SetupRebalancePanel from './lib/components/SetupRebalancePanel.svelte';
  import { getAuthToken, isDesktopApp, setAuthToken } from './lib/desktop-api';

  let tokenInput = $state(getAuthToken());
  let hasToken = $state(Boolean(getAuthToken()));
  let showTokenBar = $state(!isDesktopApp() && !getAuthToken());
  let authRequiredMsg = $state<string | null>(null);
  let zenMode = $state(false);
  let reconnectKey = $state(0);

  function saveToken() {
    setAuthToken(tokenInput);
    hasToken = Boolean(tokenInput.trim());
    showTokenBar = false;
    authRequiredMsg = null;
    reconnectKey += 1;
  }

  function handleAuthRequired() {
    showTokenBar = true;
    authRequiredMsg = 'Enter your local API token to unlock Portfolio OS.';
  }
</script>

<div class="app-shell" data-quiet={zenMode ? 'true' : 'false'}>
  <header class="app-header">
    <div class="brand">
      <h1>Portfolio OS</h1>
      <span class="mode-badge">{isDesktopApp() ? 'Desktop App' : 'Local Browser'}</span>
    </div>

    <div class="header-actions">
      {#if !isDesktopApp()}
        <button
          type="button"
          class="header-btn"
          onclick={() => {
            tokenInput = getAuthToken();
            showTokenBar = !showTokenBar;
          }}
        >
          {hasToken ? 'API Token' : 'Set API Token'}
        </button>
      {/if}
      <button
        type="button"
        class="header-btn"
        class:zen-active={zenMode}
        aria-pressed={zenMode}
        onclick={() => (zenMode = !zenMode)}
      >
        {zenMode ? 'Show Amounts' : 'Zen Blur'}
      </button>
    </div>
  </header>

  {#if !isDesktopApp() && showTokenBar}
    <form
      class="token-bar anim-rise"
      onsubmit={(e) => {
        e.preventDefault();
        saveToken();
      }}
    >
      <div class="token-copy">
        <strong>{authRequiredMsg ?? 'Connect to your local server'}</strong>
        <span>
          Run <code>cat core-rs/data/.api_auth_token</code> and paste the token here (stored only
          in this browser).
        </span>
      </div>
      <div class="token-controls">
        <label class="sr-only" for="api-auth-token">Local API authentication token</label>
        <input
          id="api-auth-token"
          type="password"
          bind:value={tokenInput}
          placeholder="Paste API_AUTH_TOKEN"
        />
        <button type="submit" class="header-btn primary">Connect</button>
      </div>
    </form>
  {/if}

  <main class="app-main">
    <SetupRebalancePanel bind:zenMode {reconnectKey} onAuthRequired={handleAuthRequired} />
  </main>
</div>

<style>
  .app-shell {
    max-width: var(--container);
    margin: 0 auto;
    padding: 1.25rem var(--gutter) 2.5rem;
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
  }

  .app-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 1rem;
    padding-bottom: 0.9rem;
    border-bottom: 1px solid var(--border-hair);
    flex-wrap: wrap;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 0.65rem;
  }

  .brand h1 {
    margin: 0;
    font-size: 1.2rem;
    font-weight: 650;
    letter-spacing: -0.02em;
    color: var(--ink-primary);
  }

  .mode-badge {
    font-size: 0.7rem;
    font-weight: 500;
    padding: 0.18rem 0.5rem;
    border-radius: var(--radius-xs);
    background: var(--bg-elevated);
    color: var(--ink-secondary);
  }

  .header-actions {
    display: flex;
    gap: 0.5rem;
    align-items: center;
  }

  .header-btn {
    border-radius: var(--radius-sm);
    padding: 0.4rem 0.78rem;
    cursor: pointer;
    border: 1px solid var(--border-strong);
    background: var(--bg-surface);
    color: var(--ink-secondary);
    font-size: 0.82rem;
    font-weight: 500;
  }

  @media (hover: hover) {
    .header-btn:hover {
      color: var(--ink-primary);
      background: var(--bg-elevated);
    }
  }

  .header-btn.zen-active {
    background: var(--state-warn-soft);
    border-color: color-mix(in oklch, var(--state-warn) 45%, transparent);
    color: var(--state-warn);
  }

  .header-btn.primary {
    background: var(--state-action);
    color: var(--bg-canvas);
    border-color: var(--state-action);
    font-weight: 600;
  }

  @media (hover: hover) {
    .header-btn.primary:hover {
      background: var(--accent-cyan-bright);
      border-color: var(--accent-cyan-bright);
      color: var(--bg-canvas);
    }
  }

  .token-bar {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.95rem 1.15rem;
    border: 1px solid color-mix(in oklch, var(--state-action) 38%, transparent);
    border-radius: var(--radius-md);
    background: var(--state-action-soft);
    font-size: 0.85rem;
  }

  .token-copy {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    color: var(--ink-primary);
  }

  .token-copy span {
    color: var(--ink-secondary);
  }

  .token-controls {
    display: flex;
    gap: 0.6rem;
    flex-wrap: wrap;
  }

  .token-controls input {
    flex: 1 1 220px;
    min-width: 0;
    padding: 0.45rem 0.65rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-input);
    background: var(--bg-canvas);
    color: var(--ink-primary);
    font-family: var(--font-mono);
  }

  .app-main {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  @media (max-width: 640px) {
    .app-shell {
      padding: 1rem 1rem 2rem;
    }
    .token-controls .header-btn.primary {
      width: 100%;
    }
  }
</style>
