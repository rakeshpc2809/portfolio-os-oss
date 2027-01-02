<script lang="ts">
  import SetupRebalancePanel from './lib/components/SetupRebalancePanel.svelte';
  import TokenDialog from './lib/components/shell/TokenDialog.svelte';
  import ToastViewport from './lib/components/shell/ToastViewport.svelte';
  import { getAuthToken, isDesktopApp, setAuthToken } from './lib/desktop-api';

  let tokenInput = $state(getAuthToken());
  let hasToken = $state(Boolean(getAuthToken()));
  let showTokenDialog = $state(!isDesktopApp() && !getAuthToken());
  let authRequiredMsg = $state<string | null>(null);
  let zenMode = $state(false);
  let reconnectKey = $state(0);

  function saveToken() {
    setAuthToken(tokenInput);
    hasToken = Boolean(tokenInput.trim());
    showTokenDialog = false;
    authRequiredMsg = null;
    reconnectKey += 1;
  }

  function handleAuthRequired() {
    showTokenDialog = true;
    authRequiredMsg = 'Enter your local API token to unlock Portfolio OS.';
  }

  function openTokenDialog() {
    tokenInput = getAuthToken();
    showTokenDialog = true;
  }
</script>

<div class="cockpit-root" data-quiet={zenMode ? 'true' : 'false'}>
  <SetupRebalancePanel
    bind:zenMode
    {reconnectKey}
    {hasToken}
    onAuthRequired={handleAuthRequired}
    onOpenToken={openTokenDialog}
  />

  {#if !isDesktopApp()}
    <TokenDialog
      open={showTokenDialog}
      {tokenInput}
      message={authRequiredMsg}
      onTokenInput={(val) => (tokenInput = val)}
      onSave={saveToken}
      onClose={() => (showTokenDialog = false)}
    />
  {/if}

  <ToastViewport />
</div>

<style>
  .cockpit-root {
    width: 100vw;
    height: 100dvh;
    overflow: hidden;
    background: var(--bg-canvas);
    color: var(--ink-primary);
  }
</style>
