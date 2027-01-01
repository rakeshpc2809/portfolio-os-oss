<script lang="ts">
  import { onMount } from 'svelte';
  import OverviewTab from './tabs/OverviewTab.svelte';
  import BucketsTab from './tabs/BucketsTab.svelte';
  import ImportTab from './tabs/ImportTab.svelte';
  import TaxLotsTab from './tabs/TaxLotsTab.svelte';
  import ProjectionsTab from './tabs/ProjectionsTab.svelte';
  import {
    computeRealValuations,
    detectRecurringSip,
    groupTaxLots,
    mergeParsedCasResults
  } from '../state/portfolio-helpers';
  import {
    AuthError,
    getPolicy,
    getWorkspaceSnapshot,
    savePolicy,
    planFreshInflow,
    buildTrimWaterfall,
    previewCsvImport,
    commitCsvImport,
    commitParsedTransactions,
    undoImportBatch,
    clearAllTransactions,
    getNavCacheStatus,
    getFifoTaxSummary,
    syncAmfiNavs,
    ingestAmfiNavTxt,
    parseCasPdf,
    isDesktopApp,
    type BucketConfig,
    type PolicyConfig,
    type RebalancePlan,
    type WaterfallResult,
    type CsvImportPreview,
    type NavCacheStatus,
    type FifoTaxSummary,
    type BucketValuation,
    type ParsedCasText
  } from '../desktop-api';

  type WorkspaceTab = 'overview' | 'buckets' | 'import' | 'tax' | 'projections';

  const PALETTE = [
    'var(--bucket-core)',
    'var(--bucket-satellite)',
    'var(--bucket-gold)',
    'var(--bucket-liquid)',
    'var(--bucket-legacy)',
    'var(--state-action)'
  ];

  interface Props {
    initialValuations?: BucketValuation[];
    zenMode?: boolean;
    reconnectKey?: number;
    onAuthRequired?: () => void;
  }

  let {
    initialValuations = [],
    zenMode = $bindable(false),
    reconnectKey = 0,
    onAuthRequired
  }: Props = $props();

  let activeTab = $state<WorkspaceTab>('overview');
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

  // Import state
  let csvText = $state('');
  let csvPreview = $state<CsvImportPreview | null>(null);
  let lastBatchId = $state<string | null>(null);
  let casFiles = $state<File[]>([]);
  let casPassword = $state('');
  let casParsing = $state(false);
  let casCommitting = $state(false);
  let casResult = $state<ParsedCasText | null>(null);
  let syncingNavs = $state(false);
  let manualNavText = $state('');
  let confirmClearLedger = $state(false);

  const activeTargetSumBps = $derived(
    (policy?.buckets ?? [])
      .filter((b) => b.role === 'ACTIVE')
      .reduce((acc, b) => acc + Number(b.target_bps || 0), 0)
  );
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
    for (const s of casResult?.schemes ?? []) {
      if (!allMappedIsins.has(s.isin)) map.set(s.isin, s.scheme_name || s.isin);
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
    for (const s of casResult?.schemes ?? []) {
      if (!map.has(s.isin)) map.set(s.isin, s.scheme_name);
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

  function addBucket() {
    if (!policy) return;
    const idx = policy.buckets.length + 1;
    const next: BucketConfig = {
      id: `bucket_${Date.now().toString(36)}`,
      name: `New Bucket ${idx}`,
      color: PALETTE[(idx - 1) % PALETTE.length],
      role: 'ACTIVE',
      target_bps: 0,
      band_lower_bps: 500,
      band_upper_bps: 500,
      is_liquid_sink: false,
      schemes: []
    };
    policy.buckets = [...policy.buckets, next];
  }

  function removeBucket(id: string) {
    if (!policy) return;
    policy.buckets = policy.buckets.filter((b) => b.id !== id);
  }

  function assignSchemeToBucket(
    isin: string,
    name: string,
    bucketId: string,
    taxCategory = 'EQUITY_DOMESTIC',
    exitLoadDays = 0
  ) {
    if (!policy) return;
    const cleanIsin = isin.trim().toUpperCase();
    if (!cleanIsin || !bucketId) return;
    errorMessage = null;
    for (const b of policy.buckets) {
      b.schemes = b.schemes.filter((s) => s.isin !== cleanIsin);
    }
    const target = policy.buckets.find((b) => b.id === bucketId);
    if (!target) return;
    target.schemes = [
      ...target.schemes,
      {
        isin: cleanIsin,
        name: name.trim() || cleanIsin,
        weight_bps: 0,
        tax_category: taxCategory,
        exit_load_days: Math.max(0, Number(exitLoadDays) || 0)
      }
    ];
    statusMessage = `Assigned ${cleanIsin} to "${target.name}" — click Save Policy to persist.`;
  }

  function removeScheme(bucketId: string, isin: string) {
    const target = policy?.buckets.find((b) => b.id === bucketId);
    if (target) target.schemes = target.schemes.filter((s) => s.isin !== isin);
  }

  async function handleSavePolicy() {
    if (!policy) return;
    errorMessage = null;
    statusMessage = null;
    try {
      policy = await savePolicy(policy);
      statusMessage = 'Buckets & scheme mappings saved locally to SQLite.';
      await reloadFifo();
    } catch (err) {
      handleError(err);
    }
  }

  async function handlePreviewCsv() {
    errorMessage = null;
    statusMessage = null;
    try {
      csvPreview = await previewCsvImport(csvText);
    } catch (err) {
      handleError(err);
    }
  }

  async function handleCommitCsv() {
    errorMessage = null;
    try {
      const res = await commitCsvImport(csvText, 'generic_csv');
      if (res.inserted_count > 0) {
        lastBatchId = res.batch_id;
        statusMessage = `Imported ${res.inserted_count} new transactions (${res.skipped_duplicates} duplicates skipped).`;
        csvPreview = null;
        await reloadFifo();
      } else {
        statusMessage = `No new transactions to import (${res.skipped_duplicates} duplicates skipped).`;
      }
    } catch (err) {
      handleError(err);
    }
  }

  async function handleCommitCasTransactions() {
    if (!casResult || casResult.transactions.length === 0) return;
    casCommitting = true;
    errorMessage = null;
    statusMessage = null;
    try {
      const res = await commitParsedTransactions(casResult.transactions, 'cas_pdf');
      const baseMsg =
        res.inserted_count > 0
          ? `Merged ${res.inserted_count} new CAS transactions (${res.skipped_duplicates} overlapping duplicates skipped).`
          : `All ${res.skipped_duplicates} CAS transactions were already in your ledger (0 new rows added).`;
      if (res.inserted_count > 0) {
        lastBatchId = res.batch_id;
        casResult = null;
      }
      try {
        await reloadFifo();
        statusMessage = baseMsg;
      } catch (fifoErr) {
        const msg = fifoErr instanceof Error ? fifoErr.message : String(fifoErr);
        if (msg.toLowerCase().includes('sell exceeds holdings')) {
          statusMessage = `${baseMsg} Some sells are waiting on older purchases — upload your earlier CAS PDF now to complete the FIFO history.`;
          errorMessage = null;
        } else {
          throw fifoErr;
        }
      }
    } catch (err) {
      handleError(err);
    } finally {
      casCommitting = false;
    }
  }

  async function handleUndoLastImport() {
    if (!lastBatchId) return;
    errorMessage = null;
    try {
      const res = await undoImportBatch(lastBatchId);
      statusMessage = `Undid import batch (${res.deleted_transactions} transactions removed).`;
      lastBatchId = null;
      await reloadFifo();
    } catch (err) {
      handleError(err);
    }
  }

  async function handleClearAllTransactions() {
    errorMessage = null;
    statusMessage = null;
    try {
      const deleted = await clearAllTransactions();
      confirmClearLedger = false;
      lastBatchId = null;
      casResult = null;
      csvPreview = null;
      statusMessage = `Cleared ${deleted} transactions. Your buckets, scheme mappings, and NAV cache were kept intact.`;
      await reloadFifo();
    } catch (err) {
      handleError(err);
    }
  }

  async function handleSyncNavs() {
    syncingNavs = true;
    errorMessage = null;
    statusMessage = null;
    try {
      navStatus = await syncAmfiNavs();
      statusMessage = `Synced ${navStatus.cached_count} AMFI NAV entries (latest: ${navStatus.latest_nav_date ?? 'unknown'}).`;
      await reloadFifo();
    } catch (err) {
      handleError(err);
    } finally {
      syncingNavs = false;
    }
  }

  async function handleManualNavImport() {
    if (!manualNavText.trim()) return;
    syncingNavs = true;
    errorMessage = null;
    statusMessage = null;
    try {
      navStatus = await ingestAmfiNavTxt(manualNavText);
      manualNavText = '';
      statusMessage = `Imported ${navStatus.cached_count} AMFI NAV entries (latest: ${navStatus.latest_nav_date ?? 'unknown'}).`;
      await reloadFifo();
    } catch (err) {
      handleError(err);
    } finally {
      syncingNavs = false;
    }
  }

  async function handleParseCasPdf() {
    if (casFiles.length === 0) {
      errorMessage = 'Please select one or more CAS PDF files first.';
      return;
    }
    casParsing = true;
    casResult = null;
    errorMessage = null;
    statusMessage = null;
    try {
      const parsedList: ParsedCasText[] = [];
      for (const file of casFiles) {
        const bytes = new Uint8Array(await file.arrayBuffer());
        parsedList.push(await parseCasPdf(bytes, casPassword));
      }
      casResult = mergeParsedCasResults(parsedList);
      statusMessage = `Parsed ${casFiles.length} PDF${casFiles.length === 1 ? '' : 's'}: ${casResult.schemes.length} schemes and ${casResult.transactions.length} unique transactions ready to commit.`;
    } catch (err) {
      handleError(err);
    } finally {
      casPassword = '';
      casParsing = false;
    }
  }

  const TAB_ORDER: WorkspaceTab[] = ['overview', 'buckets', 'import', 'tax', 'projections'];
  function switchTab(nextTab: WorkspaceTab) {
    if (activeTab === nextTab) return;
    const apply = () => {
      activeTab = nextTab;
      if (nextTab === 'overview') void refreshPlan();
    };
    const reduceMotion =
      typeof window !== 'undefined' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    const doc = document as Document & { startViewTransition?: (cb: () => void) => unknown };
    if (!reduceMotion && typeof doc.startViewTransition === 'function') {
      doc.startViewTransition(apply);
    } else {
      apply();
    }
  }

  function handleTabKeydown(e: KeyboardEvent, idx: number) {
    let next = idx;
    if (e.key === 'ArrowRight') next = (idx + 1) % TAB_ORDER.length;
    else if (e.key === 'ArrowLeft') next = (idx - 1 + TAB_ORDER.length) % TAB_ORDER.length;
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = TAB_ORDER.length - 1;
    else return;
    e.preventDefault();
    switchTab(TAB_ORDER[next]);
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

<section class="panel" aria-label="Portfolio OS Workspace">
  <header class="panel-header">
    <div>
      <h2>Portfolio Workspace</h2>
      <p class="subtitle">
        {isDesktopApp() ? 'Desktop IPC (offline-first)' : 'Local browser mode'} ·
        {#if navStatus && navStatus.latest_nav_date}
          NAV: {navStatus.latest_nav_date} ({navStatus.cached_count} schemes{navStatus.stale ? ', stale' : ''})
        {:else}
          NAV cache empty
        {/if}
      </p>
    </div>
    <button type="button" class="btn-secondary" disabled={syncingNavs} onclick={handleSyncNavs}>
      {syncingNavs ? 'Syncing NAVs...' : 'Sync AMFI NAVs'}
    </button>
  </header>

  <div class="tabs" role="tablist" aria-label="Workspace Sections">
    <button
      id="tab-overview"
      type="button"
      role="tab"
      aria-selected={activeTab === 'overview'}
      aria-controls="panel-overview"
      tabindex={activeTab === 'overview' ? 0 : -1}
      class="tab"
      class:tab-active={activeTab === 'overview'}
      onclick={() => switchTab('overview')}
      onkeydown={(e) => handleTabKeydown(e, 0)}
    >
      Overview
    </button>
    <button
      id="tab-buckets"
      type="button"
      role="tab"
      aria-selected={activeTab === 'buckets'}
      aria-controls="panel-buckets"
      tabindex={activeTab === 'buckets' ? 0 : -1}
      class="tab"
      class:tab-active={activeTab === 'buckets'}
      onclick={() => switchTab('buckets')}
      onkeydown={(e) => handleTabKeydown(e, 1)}
    >
      Buckets &amp; Schemes
      {#if discoveredUnmappedIsins.length > 0}
        <span class="badge-warn">{discoveredUnmappedIsins.length}</span>
      {/if}
    </button>
    <button
      id="tab-import"
      type="button"
      role="tab"
      aria-selected={activeTab === 'import'}
      aria-controls="panel-import"
      tabindex={activeTab === 'import' ? 0 : -1}
      class="tab"
      class:tab-active={activeTab === 'import'}
      onclick={() => switchTab('import')}
      onkeydown={(e) => handleTabKeydown(e, 2)}
    >
      Import
    </button>
    <button
      id="tab-tax"
      type="button"
      role="tab"
      aria-selected={activeTab === 'tax'}
      aria-controls="panel-tax"
      tabindex={activeTab === 'tax' ? 0 : -1}
      class="tab"
      class:tab-active={activeTab === 'tax'}
      onclick={() => switchTab('tax')}
      onkeydown={(e) => handleTabKeydown(e, 3)}
    >
      Tax Lots (FIFO)
    </button>
    <button
      id="tab-projections"
      type="button"
      role="tab"
      aria-selected={activeTab === 'projections'}
      aria-controls="panel-projections"
      tabindex={activeTab === 'projections' ? 0 : -1}
      class="tab"
      class:tab-active={activeTab === 'projections'}
      onclick={() => switchTab('projections')}
      onkeydown={(e) => handleTabKeydown(e, 4)}
    >
      Projections
    </button>
  </div>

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
        onNavigate={(tab) => { activeTab = tab; if (tab === 'overview') refreshPlan(); }}
        onInflowChange={(next) => { inflowInr = next; scheduleRefreshPlan(); }}
        onToggleSampleData={(enabled) => { useSampleData = enabled; refreshPlan(); }}
        onRefreshPlan={refreshPlan}
      />
    </div>
    <div id="panel-buckets" role="tabpanel" aria-labelledby="tab-buckets" hidden={activeTab !== 'buckets'}>
      {#if policy}
        <BucketsTab
          {policy} {activeTargetSumBps} {discoveredUnmappedIsins}
          onAddBucket={addBucket} onRemoveBucket={removeBucket}
          onAssignScheme={assignSchemeToBucket} onRemoveScheme={removeScheme}
          onSavePolicy={handleSavePolicy}
          onValidationError={(msg) => (errorMessage = msg)}
        />
      {:else}
        <div class="card"><p class="subtitle">Unable to load policy configuration.</p></div>
      {/if}
    </div>
    <div id="panel-import" role="tabpanel" aria-labelledby="tab-import" hidden={activeTab !== 'import'}>
      <ImportTab
        {csvText} {csvPreview} {lastBatchId} {casFiles} {casPassword} {casParsing}
        {casCommitting} {casResult} {syncingNavs} {manualNavText} {confirmClearLedger}
        onCasFilesChange={(files) => (casFiles = files)}
        onCasPasswordChange={(pw) => (casPassword = pw)}
        onParseCasPdf={handleParseCasPdf}
        onCommitCasTransactions={handleCommitCasTransactions}
        onCsvTextChange={(text) => (csvText = text)}
        onPreviewCsv={handlePreviewCsv}
        onCommitCsv={handleCommitCsv}
        onUndoLastImport={handleUndoLastImport}
        onManualNavTextChange={(text) => (manualNavText = text)}
        onManualNavImport={handleManualNavImport}
        onSetConfirmClear={(val) => (confirmClearLedger = val)}
        onClearAllTransactions={handleClearAllTransactions}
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
</section>
