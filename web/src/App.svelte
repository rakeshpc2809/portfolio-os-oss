<script lang="ts">
  import SetupRebalancePanel from './lib/components/SetupRebalancePanel.svelte';
  import { getAuthToken, isDesktopApp, setAuthToken } from './lib/desktop-api';

  let tokenInput = $state(getAuthToken());
  let showTokenBar = $state(!isDesktopApp() && !getAuthToken());
  let authRequiredMsg = $state<string | null>(null);
  let zenMode = $state(false);

  function saveToken() {
    setAuthToken(tokenInput);
    showTokenBar = false;
    authRequiredMsg = null;
    window.location.reload();
  }

  function handleAuthRequired() {
    showTokenBar = true;
    authRequiredMsg = 'Enter your local API token to unlock Portfolio OS.';
  }
</script>

<div class="app-shell">
  <header class="app-header">
    <div class="brand">
      <span class="brand-dot" aria-hidden="true"></span>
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
          {getAuthToken() ? 'API Token' : 'Set API Token'}
        </button>
      {/if}
      <button type="button" class="header-btn" onclick={() => (zenMode = !zenMode)}>
        {zenMode ? 'Show Amounts' : 'Zen Blur'}
      </button>
    </div>
  </header>

  {#if !isDesktopApp() && showTokenBar}
    <form
      class="token-bar"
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
    <SetupRebalancePanel bind:zenMode onAuthRequired={handleAuthRequired} />
  </main>
</div>

<style>
  .app-shell {
    max-width: 1120px;
    margin: 0 auto;
    padding: 1.25rem 1.5rem 2.5rem;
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
    border-bottom: 1px solid rgba(255, 255, 255, 0.12);
    flex-wrap: wrap;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 0.65rem;
  }
  .brand-dot {
    width: 10px;
    height: 10px;
    border-radius: 999px;
    background: #73dac6;
  }
  .brand h1 {
    margin: 0;
    font-size: 1.25rem;
    font-weight: 700;
    letter-spacing: -0.01em;
  }
  .mode-badge {
    font-size: 0.72rem;
    padding: 0.18rem 0.5rem;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.18);
    opacity: 0.8;
  }
  .header-actions {
    display: flex;
    gap: 0.5rem;
    align-items: center;
  }
  .header-btn {
    border-radius: 0.5rem;
    padding: 0.4rem 0.75rem;
    cursor: pointer;
    border: 1px solid rgba(255, 255, 255, 0.2);
    background: transparent;
    color: inherit;
    font-size: 0.84rem;
  }
  .header-btn.primary {
    background: #73dac6;
    color: #13141c;
    border-color: #73dac6;
    font-weight: 600;
  }
  .token-bar {
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
    padding: 0.9rem 1.1rem;
    border: 1px solid rgba(115, 218, 198, 0.4);
    border-radius: 0.75rem;
    background: rgba(115, 218, 198, 0.06);
    font-size: 0.85rem;
  }
  .token-copy {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }
  .token-copy span {
    opacity: 0.85;
  }
  .token-controls {
    display: flex;
    gap: 0.6rem;
    flex-wrap: wrap;
  }
  .token-controls input {
    flex: 1;
    min-width: 220px;
    padding: 0.42rem 0.65rem;
    border-radius: 0.45rem;
    border: 1px solid rgba(255, 255, 255, 0.2);
    background: rgba(0, 0, 0, 0.25);
    color: inherit;
    font-family: monospace;
  }
  .app-main {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }
</style>
