<script lang="ts">
  import { onMount } from 'svelte';
  import { Search, RefreshCw, Eye, EyeOff, KeyRound, Sun, Moon } from '@lucide/svelte';
  import OverviewTab from './tabs/OverviewTab.svelte';
  import BucketsTab from './tabs/BucketsTab.svelte';
  import ImportTab from './tabs/ImportTab.svelte';
  import TaxLotsTab from './tabs/TaxLotsTab.svelte';
  import ProjectionsTab from './tabs/ProjectionsTab.svelte';
  import SidebarRail, { type WorkspaceTab } from './shell/SidebarRail.svelte';
  import CommandPalette from './shell/CommandPalette.svelte';
  import { toasts } from '../state/toast.svelte';
  import { applyTheme, getInitialTheme, type ThemeMode } from '../state/theme';
  import {
    computeRealValuations,
    detectRecurringSip,
    groupTaxLots
  } from '../state/portfolio-helpers';
  import {
    AuthError,
    getPolicy,
    getWorkspaceSnapshot,
    savePolicy,
    planFreshInflow,
    buildTrimWaterfall,
    getNavCacheStatus,
    getFifoTaxSummary,
    syncAmfiNavs,
    isDesktopApp,
    type PolicyConfig,
    type RebalancePlan,
    type WaterfallResult,
    type NavCacheStatus,
    type FifoTaxSummary,
    type BucketValuation
  } from '../desktop-api';

  interface Props {
    initialValuations?: BucketValuation[];
    zenMode?: boolean;
    reconnectKey?: number;
    hasToken?: boolean;
    onAuthRequired?: () => void;
    onOpenToken?: () => void;
  }

  let {
    initialValuations = [],
    zenMode = $bindable(false),
    reconnectKey = 0,
    hasToken = false,
    onAuthRequired,
    onOpenToken
  }: Props = $props();

  let activeTab = $state<WorkspaceTab>('overview');
  let theme = $state<ThemeMode>(getInitialTheme());
  let manualCollapsed = $state(
    typeof window !== 'undefined' ? window.localStorage.getItem('pos_rail_collapsed') === '1' : false
  );

  function toggleTheme() {
    theme = theme === 'dark' ? 'light' : 'dark';
    applyTheme(theme);
  }
  let viewportWidth = $state(typeof window !== 'undefined' ? window.innerWidth : 1280);
  const railCollapsed = $derived(manualCollapsed || (viewportWidth >= 760 && viewportWidth < 1120));
  let paletteOpen = $state(false);
  let loading = $state(true);
  let policy = $state<PolicyConfig | null>(null);
  let planRequestSeq = 0;
  let sliderDebounceTimer: ReturnType<typeof setTimeout> | null = null;
  let navStatus = $state<NavCacheStatus | null>(null);
  let fifoSummary = $state<FifoTaxSummary | null>(null);
  let useSampleData = $state(false);
  let plan = $state<RebalancePlan | null>(null);
  let waterfall = $state<WaterfallResult | null>(null);
  let inflowInr = $state(0);
  let statusMessage = $state<string | null>(null);
  let errorMessage = $state<string | null>(null);

  let syncingNavs = $state(false);
  let discoveredSchemes = $state<Array<{ isin: string; name: string }>>([]);

  const hasRealHoldings = $derived(
    initialValuations.length > 0 || (fifoSummary?.open_lots.length ?? 0) > 0
  );
  const allMappedIsins = $derived.by(() => {
    const set = new Set<string>();
    for (const b of policy?.buckets ?? []) {
      for (const s of b.schemes) set.add(s.isin);
    }
    return set;
  });
  const discoveredUnmappedIsins = $derived.by(() => {
    const map = new Map<string, string>();
    for (const s of discoveredSchemes) {
      if (!allMappedIsins.has(s.isin)) map.set(s.isin, s.name || s.isin);
    }
    for (const isin of fifoSummary?.unmapped_isins ?? []) {
      if (!allMappedIsins.has(isin) && !map.has(isin)) map.set(isin, isin);
    }
    return Array.from(map.entries()).map(([isin, name]) => ({ isin, name }));
  });
  const schemeNameByIsin = $derived.by(() => {
    const map = new Map<string, string>();
    for (const b of policy?.buckets ?? []) {
      for (const s of b.schemes) map.set(s.isin, s.name);
    }
    for (const s of discoveredSchemes) {
      if (!map.has(s.isin)) map.set(s.isin, s.name);
    }
    return map;
  });
  const groupedTaxLots = $derived(groupTaxLots(fifoSummary?.open_lots ?? [], schemeNameByIsin));
  const detectedSip = $derived(detectRecurringSip(fifoSummary?.open_lots ?? [], schemeNameByIsin));

  function handleError(err: unknown) {
    if (err instanceof AuthError && onAuthRequired) {
      onAuthRequired();
      errorMessage = null;
      return;
    }
    const raw = err instanceof Error ? err.message : String(err);
    errorMessage = raw.includes('<!DOCTYPE') || raw.includes('<html')
      ? 'Local API server is unreachable (received HTML instead of JSON). Start core-rs or connect your API token.'
      : raw;
  }

  function todayIstIso(): string {
    return new Date(Date.now() + 19_800_000).toISOString().slice(0, 10);
  }

  async function refreshPlan() {
    if (!policy) return;
    if (!hasRealHoldings && !useSampleData) {
      plan = null;
      waterfall = null;
      return;
    }
    const seq = ++planRequestSeq;
    try {
      const vals: BucketValuation[] = hasRealHoldings
        ? computeRealValuations(policy, fifoSummary?.open_lots ?? [], initialValuations)
        : policy.buckets
            .filter((b) => b.role === 'ACTIVE')
            .map((b, idx) => ({
              bucket_id: b.id,
              name: b.name,
              current_value_paise: idx === 1 ? 21000000 : 35000000
            }));
      const nextPlan = await planFreshInflow(vals, Math.round(inflowInr * 100));
      if (seq !== planRequestSeq) return;
      plan = nextPlan;
      const totalSell = hasRealHoldings
        ? nextPlan.rows.reduce((sum, r) => sum + r.suggested_sell_paise, 0)
        : 0;
      if (hasRealHoldings && totalSell > 0) {
        const nextWf = await buildTrimWaterfall(todayIstIso(), totalSell, false, true);
        if (seq !== planRequestSeq) return;
        waterfall = nextWf;
      } else {
        waterfall = null;
      }
    } catch (err) {
      if (seq === planRequestSeq) handleError(err);
    }
  }

  function scheduleRefreshPlan() {
    if (sliderDebounceTimer) clearTimeout(sliderDebounceTimer);
    sliderDebounceTimer = setTimeout(() => {
      void refreshPlan();
    }, 80);
  }

  async function reloadFifo() {
    fifoSummary = await getFifoTaxSummary(todayIstIso());
    if (fifoSummary.reconciliation_errors?.length) {
      errorMessage = fifoSummary.reconciliation_errors[0];
    }
    await refreshPlan();
  }

  async function loadWorkspace() {
    loading = true;
    errorMessage = null;
    try {
      const snap = await getWorkspaceSnapshot(todayIstIso(), Math.round(inflowInr * 100));
      policy = snap.policy;
      navStatus = snap.nav_status;
      fifoSummary = snap.fifo_summary;
      plan = snap.plan;
      waterfall = snap.waterfall;
      if (snap.fifo_summary.reconciliation_errors?.length) {
        errorMessage = snap.fifo_summary.reconciliation_errors[0];
      }
    } catch (err) {
      try {
        const [loadedPolicy, loadedNav] = await Promise.all([getPolicy(), getNavCacheStatus()]);
        policy = loadedPolicy;
        navStatus = loadedNav;
      } catch {
        // Keep original snapshot error.
      }
      handleError(err);
    } finally {
      loading = false;
    }
  }

  async function handleSavePolicy(nextPolicy: PolicyConfig) {
    errorMessage = null;
    statusMessage = null;
    try {
      policy = await savePolicy(nextPolicy);
      statusMessage = 'Buckets & scheme mappings saved locally to SQLite.';
      toasts.push('Policy saved to local SQLite.', 'ok');
      await reloadFifo();
    } catch (err) {
      handleError(err);
    }
  }

  async function handleLedgerChanged(msg: string, nextNav?: NavCacheStatus) {
    errorMessage = null;
    statusMessage = msg;
    if (nextNav) navStatus = nextNav;
    await reloadFifo();
  }

  async function handleSyncNavs() {
    syncingNavs = true;
    errorMessage = null;
    statusMessage = null;
    try {
      navStatus = await syncAmfiNavs();
      statusMessage = `Synced ${navStatus.cached_count} AMFI NAV entries (latest: ${navStatus.latest_nav_date ?? 'unknown'}).`;
      toasts.push(`Synced ${navStatus.cached_count} AMFI NAVs.`, 'ok');
      await reloadFifo();
    } catch (err) {
      handleError(err);
    } finally {
      syncingNavs = false;
    }
  }

  const TAB_TITLES: Record<WorkspaceTab, string> = {
    overview: 'Overview',
    tax: 'Tax Lots (FIFO)',
    projections: 'Projections',
    buckets: 'Buckets & Schemes',
    import: 'Import'
  };

  const statusPill = $derived.by<{ label: string; tone: 'ok' | 'action' | 'warn' }>(() => {
    if (navStatus?.stale) return { label: 'Stale NAV', tone: 'warn' };
    if (plan?.verdict?.startsWith('Balanced')) return { label: 'Balanced', tone: 'ok' };
    if (plan?.rows?.some((r) => r.status === 'OVERWEIGHT')) return { label: 'Overweight', tone: 'warn' };
    if (plan?.rows?.some((r) => r.status === 'UNDERWEIGHT')) return { label: 'Underweight', tone: 'action' };
    return { label: navStatus?.latest_nav_date ? 'Synced' : 'Setup', tone: 'action' };
  });

  const paletteSchemes = $derived.by(() =>
    Array.from(schemeNameByIsin.entries()).map(([isin, name]) => ({ isin, name }))
  );

  function toggleSidebar() {
    manualCollapsed = !manualCollapsed;
    try {
      window.localStorage.setItem('pos_rail_collapsed', manualCollapsed ? '1' : '0');
    } catch {
      // ignore storage errors
    }
  }

  function switchTab(nextTab: WorkspaceTab) {
    if (activeTab === nextTab) return;
    activeTab = nextTab;
    if (nextTab === 'overview') void refreshPlan();
  }

  function handleGlobalKeydown(e: KeyboardEvent) {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      paletteOpen = !paletteOpen;
      return;
    }
    const target = e.target as HTMLElement | null;
    if (
      target &&
      (target.tagName === 'INPUT' ||
        target.tagName === 'TEXTAREA' ||
        target.tagName === 'SELECT' ||
        target.isContentEditable)
    ) {
      return;
    }
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.key === '1') switchTab('overview');
    else if (e.key === '2') switchTab('tax');
    else if (e.key === '3') switchTab('projections');
    else if (e.key === '4') switchTab('buckets');
    else if (e.key === '5') switchTab('import');
    else if (e.key.toLowerCase() === 'z') zenMode = !zenMode;
    else if (e.key === '[') toggleSidebar();
  }

  let lastReconnectKey = 0;
  $effect(() => {
    if (reconnectKey !== lastReconnectKey) {
      lastReconnectKey = reconnectKey;
      void loadWorkspace();
    }
  });

  onMount(() => {
    void loadWorkspace();
  });
</script>

<svelte:window bind:innerWidth={viewportWidth} onkeydown={handleGlobalKeydown} />

<div class="shell-grid" style="--active-rail-w: {railCollapsed ? '68px' : '224px'}">
  <SidebarRail
    {activeTab}
    collapsed={railCollapsed}
    unmappedCount={discoveredUnmappedIsins.length}
    {navStatus}
    isDesktop={isDesktopApp()}
    onNavigate={switchTab}
    onToggleCollapse={toggleSidebar}
  />

  <div class="shell-main">
    <header class="topbar">
      <div class="topbar-left">
        <h1 class="view-title">{TAB_TITLES[activeTab]}</h1>
        <span class="status-pill status-{statusPill.tone}">{statusPill.label}</span>
      </div>

      <div class="topbar-right">
        <button
          type="button"
          class="cmd-trigger"
          onclick={() => (paletteOpen = true)}
          aria-label="Open command palette"
        >
          <Search size={14} strokeWidth={2} aria-hidden="true" />
          <span class="cmd-trigger-text">Search…</span>
          <kbd class="cmd-trigger-kbd">⌘K</kbd>
        </button>

        <button
          type="button"
          class="bar-btn"
          disabled={syncingNavs}
          onclick={handleSyncNavs}
        >
          <span class="bar-icon" class:spin={syncingNavs} aria-hidden="true">
            <RefreshCw size={14} strokeWidth={2} />
          </span>
          <span class="bar-btn-label">{syncingNavs ? 'Syncing…' : 'Sync NAVs'}</span>
        </button>

        {#if !isDesktopApp() && onOpenToken}
          <button
            type="button"
            class="bar-btn"
            onclick={onOpenToken}
          >
            <KeyRound size={14} strokeWidth={2} aria-hidden="true" />
            <span class="bar-btn-label">{hasToken ? 'Token' : 'Set Token'}</span>
          </button>
        {/if}

        <button
          type="button"
          class="bar-btn"
          aria-pressed={theme === 'light'}
          title={theme === 'dark' ? 'Switch to light mode' : 'Switch to dark mode'}
          onclick={toggleTheme}
        >
          {#if theme === 'dark'}
            <Sun size={14} strokeWidth={2} aria-hidden="true" />
          {:else}
            <Moon size={14} strokeWidth={2} aria-hidden="true" />
          {/if}
          <span class="bar-btn-label">{theme === 'dark' ? 'Light' : 'Dark'}</span>
        </button>

        <button
          type="button"
          class="bar-btn"
          class:zen-active={zenMode}
          aria-pressed={zenMode}
          title="Toggle Zen Blur (Z)"
          onclick={() => (zenMode = !zenMode)}
        >
          {#if zenMode}
            <Eye size={14} strokeWidth={2} aria-hidden="true" />
          {:else}
            <EyeOff size={14} strokeWidth={2} aria-hidden="true" />
          {/if}
          <span class="bar-btn-label">{zenMode ? 'Show' : 'Zen'}</span>
        </button>
      </div>
    </header>

    <main class="scroll-pane">
      <div class="canvas-inner panel">
        {#if errorMessage}
          <div class="alert alert-error" role="alert">{errorMessage}</div>
        {/if}
        {#if fifoSummary?.reconciliation_errors?.length && !errorMessage}
          <div class="alert alert-error" role="alert">
            Reconciliation mismatch: {fifoSummary.reconciliation_errors[0]}
          </div>
        {/if}
        {#if statusMessage}
          <div class="alert alert-ok" role="status">{statusMessage}</div>
        {/if}

        {#if loading}
          <div class="card" role="status" aria-live="polite">
            <p class="subtitle">Loading local portfolio ledger…</p>
          </div>
        {:else}
          <div id="panel-overview" role="tabpanel" aria-labelledby="tab-overview" hidden={activeTab !== 'overview'}>
            <OverviewTab
              {policy} {fifoSummary} {plan} {waterfall} {hasRealHoldings} {useSampleData}
              {inflowInr} {detectedSip} {schemeNameByIsin} {zenMode}
              onNavigate={(tab) => switchTab(tab)}
              onInflowChange={(next) => { inflowInr = next; scheduleRefreshPlan(); }}
              onToggleSampleData={(enabled) => { useSampleData = enabled; refreshPlan(); }}
              onRefreshPlan={refreshPlan}
            />
          </div>
          <div id="panel-buckets" role="tabpanel" aria-labelledby="tab-buckets" hidden={activeTab !== 'buckets'}>
            {#if policy}
              <BucketsTab
                {policy}
                openLots={fifoSummary?.open_lots ?? []}
                {discoveredUnmappedIsins}
                onSavePolicy={handleSavePolicy}
                onValidationError={(msg) => (errorMessage = msg)}
              />
            {:else}
              <div class="card"><p class="subtitle">Unable to load policy configuration.</p></div>
            {/if}
          </div>
          <div id="panel-import" role="tabpanel" aria-labelledby="tab-import" hidden={activeTab !== 'import'}>
            <ImportTab
              {syncingNavs}
              onLedgerChanged={handleLedgerChanged}
              onDiscoveredSchemes={(schemes) => (discoveredSchemes = schemes)}
              onError={handleError}
            />
          </div>
          <div id="panel-tax" role="tabpanel" aria-labelledby="tab-tax" hidden={activeTab !== 'tax'}>
            {#if fifoSummary}
              <TaxLotsTab
                {fifoSummary} {groupedTaxLots}
                currency={policy?.base_currency || 'INR'} {zenMode}
              />
            {:else}
              <div class="card"><p class="subtitle">Tax summary unavailable — check the alert above or import transactions first.</p></div>
            {/if}
          </div>
          <div id="panel-projections" role="tabpanel" aria-labelledby="tab-projections" hidden={activeTab !== 'projections'}>
            <ProjectionsTab
              initialCorpusPaise={fifoSummary?.total_current_value_paise ?? 0}
              initialCostBasisPaise={fifoSummary?.total_invested_paise ?? 0}
              detectedMonthlySipPaise={detectedSip.totalMonthlyPaise}
              currency={policy?.base_currency || 'INR'}
              {zenMode}
            />
          </div>
        {/if}
      </div>
    </main>
  </div>
</div>

<CommandPalette
  open={paletteOpen}
  schemes={paletteSchemes}
  {zenMode}
  {theme}
  onClose={() => (paletteOpen = false)}
  onNavigate={(tab) => switchTab(tab)}
  onSyncNavs={() => void handleSyncNavs()}
  onToggleZen={() => (zenMode = !zenMode)}
  onToggleTheme={toggleTheme}
  onToggleSidebar={toggleSidebar}
/>

<style>
  .shell-grid {
    display: grid;
    grid-template-columns: var(--active-rail-w) minmax(0, 1fr);
    height: 100dvh;
    width: 100%;
    overflow: hidden;
  }

  .shell-main {
    display: grid;
    grid-template-rows: var(--topbar-h) minmax(0, 1fr);
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }

  .topbar {
    height: var(--topbar-h);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    padding: 0 1.75rem;
    border-bottom: 1px solid var(--border-hair);
    background: color-mix(in oklch, var(--bg-canvas) 88%, transparent);
    backdrop-filter: blur(10px);
    min-width: 0;
  }

  .topbar-left {
    display: flex;
    align-items: center;
    gap: 0.7rem;
    min-width: 0;
  }

  .view-title {
    margin: 0;
    font-size: 1.05rem;
    font-weight: 650;
    letter-spacing: -0.02em;
    color: var(--ink-primary);
    white-space: nowrap;
  }

  .status-pill {
    font-size: 0.75rem;
    font-weight: 600;
    padding: 0.16rem 0.55rem;
    border-radius: var(--radius-pill);
    white-space: nowrap;
  }

  .status-ok {
    background: var(--state-ok-soft);
    color: var(--state-ok);
  }

  .status-action {
    background: var(--state-action-soft);
    color: var(--state-action);
  }

  .status-warn {
    background: var(--state-warn-soft);
    color: var(--state-warn);
  }

  .topbar-right {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    flex-shrink: 0;
  }

  .cmd-trigger {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    padding: 0.34rem 0.6rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-hair);
    background: var(--bg-surface);
    color: var(--ink-muted);
    font-size: 0.84rem;
  }

  @media (hover: hover) {
    .cmd-trigger:hover {
      border-color: var(--border-strong);
      color: var(--ink-primary);
    }
  }

  .cmd-trigger-kbd {
    font-family: var(--font-mono);
    font-size: 0.75rem;
    padding: 0.04rem 0.32rem;
    border-radius: var(--radius-xs);
    background: var(--bg-elevated);
    color: var(--ink-secondary);
    line-height: 1.25;
  }

  .bar-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.36rem 0.68rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg-surface);
    color: var(--ink-secondary);
    font-size: 0.84rem;
    font-weight: 500;
    white-space: nowrap;
  }

  @media (hover: hover) {
    .bar-btn:hover:not(:disabled) {
      background: var(--bg-elevated);
      color: var(--ink-primary);
    }
  }

  .bar-btn.zen-active {
    background: var(--state-warn-soft);
    border-color: color-mix(in oklch, var(--state-warn) 45%, transparent);
    color: var(--state-warn);
  }

  .bar-icon {
    display: grid;
    place-items: center;
  }

  @keyframes spin360 {
    to {
      transform: rotate(360deg);
    }
  }

  .spin {
    animation: spin360 900ms linear infinite;
  }

  .scroll-pane {
    overflow-y: auto;
    scrollbar-gutter: stable;
    padding: 1.5rem 2rem 3rem;
    min-width: 0;
  }

  .canvas-inner {
    width: 100%;
    max-width: var(--container);
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
  }

  @media (max-width: 759px) {
    .shell-grid {
      grid-template-columns: 1fr;
      grid-template-rows: auto minmax(0, 1fr);
    }
    .topbar {
      padding: 0 1rem;
    }
    .cmd-trigger-text,
    .cmd-trigger-kbd,
    .bar-btn-label {
      display: none;
    }
    .scroll-pane {
      padding: 1rem 1rem 2.25rem;
    }
  }
</style>
