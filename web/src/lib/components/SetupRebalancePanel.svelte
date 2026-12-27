<script lang="ts">
  import { onMount } from 'svelte';
  import DashboardCharts from './DashboardCharts.svelte';
  import FundPerformanceCharts from './FundPerformanceCharts.svelte';
  import RebalanceWaterfall from './RebalanceWaterfall.svelte';
  import {
    AuthError,
    getPolicy,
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
    type BucketRole,
    type PolicyConfig,
    type RebalancePlan,
    type WaterfallResult,
    type CsvImportPreview,
    type NavCacheStatus,
    type FifoTaxSummary,
    type BucketValuation,
    type ParsedCasText
  } from '../desktop-api';

  type WorkspaceTab = 'overview' | 'buckets' | 'import' | 'tax';

  const TAX_CATEGORIES = [
    { value: 'EQUITY_DOMESTIC', label: 'Equity (12m / 112A)' },
    { value: 'HYBRID_MID', label: 'Hybrid (24m)' },
    { value: 'DEBT_50_AA', label: 'Debt Sec 50AA (Slab)' },
    { value: 'GOLD_SILVER_FOF', label: 'Gold/Silver FoF (24m)' },
    { value: 'OVERSEAS_FOF', label: 'Overseas FoF (24m)' },
    { value: 'CUSTOM', label: 'Custom (24m)' }
  ];

  const PALETTE = ['#7DCFFF', '#9D7CD8', '#E0AF68', '#73DAC6', '#F7768E', '#7AA2F7'];

  interface Props {
    initialValuations?: BucketValuation[];
    zenMode?: boolean;
    onAuthRequired?: () => void;
  }

  let { initialValuations = [], zenMode = $bindable(false), onAuthRequired }: Props = $props();

  let activeTab = $state<WorkspaceTab>('overview');
  let policy = $state<PolicyConfig | null>(null);
  let navStatus = $state<NavCacheStatus | null>(null);
  let fifoSummary = $state<FifoTaxSummary | null>(null);
  let expandedGroups = $state<Record<string, boolean>>({});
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

  // Manual scheme add form
  let newSchemeIsin = $state('');
  let newSchemeName = $state('');
  let newSchemeBucketId = $state('');
  let newSchemeTaxCategory = $state('EQUITY_DOMESTIC');
  let newSchemeExitLoadDays = $state(0);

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
      for (const s of b.schemes) {
        set.add(s.isin);
      }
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

  const groupedTaxLots = $derived.by(() => {
    const groups = new Map<
      string,
      {
        key: string;
        folio_no: string;
        isin: string;
        scheme_name: string;
        units_micros: number;
        cost_basis_paise: number;
        current_value_paise: number | null;
        unrealized_gain_paise: number | null;
        ltcg_count: number;
        stcg_count: number;
        harvest_count: number;
        lots: NonNullable<typeof fifoSummary>['open_lots'];
      }
    >();

    for (const lot of fifoSummary?.open_lots ?? []) {
      const key = `${lot.folio_no}||${lot.isin}`;
      let g = groups.get(key);
      if (!g) {
        g = {
          key,
          folio_no: lot.folio_no,
          isin: lot.isin,
          scheme_name: schemeNameByIsin.get(lot.isin) ?? lot.isin,
          units_micros: 0,
          cost_basis_paise: 0,
          current_value_paise: null,
          unrealized_gain_paise: null,
          ltcg_count: 0,
          stcg_count: 0,
          harvest_count: 0,
          lots: []
        };
        groups.set(key, g);
      }
      g.units_micros += lot.units_micros;
      g.cost_basis_paise += lot.cost_basis_paise;
      if (lot.current_value_paise !== null) {
        g.current_value_paise = (g.current_value_paise ?? 0) + lot.current_value_paise;
      }
      if (lot.unrealized_gain_paise !== null) {
        g.unrealized_gain_paise = (g.unrealized_gain_paise ?? 0) + lot.unrealized_gain_paise;
      }
      if (lot.is_ltcg) g.ltcg_count += 1;
      else g.stcg_count += 1;
      if (lot.harvest_eligible) g.harvest_count += 1;
      g.lots.push(lot);
    }

    return Array.from(groups.values()).sort((a, b) =>
      (b.current_value_paise ?? b.cost_basis_paise) - (a.current_value_paise ?? a.cost_basis_paise)
    );
  });

  // Detect recurring monthly SIP STRICTLY separately from one-off lump-sum inflows.
  // For each ISIN, we find the modal (most frequent) individual lot amount across distinct
  // calendar months (rounded to nearest ₹100 to absorb 0.005% stamp duty). Any extra buys
  // in the same month or different amounts are counted separately as lump-sum inflows.
  let showSipBreakdown = $state(false);
  const detectedSip = $derived.by(() => {
    const lots = fifoSummary?.open_lots ?? [];
    if (lots.length === 0) {
      return {
        totalMonthlyPaise: 0,
        recentLumpSumPaise: 0,
        monthsCount: 0,
        byScheme: [] as Array<{ isin: string; name: string; monthlyPaise: number; monthsHit: number }>
      };
    }

    const allMonths = new Set<string>();
    const lotsByIsin = new Map<string, Array<{ ym: string; paise: number }>>();
    for (const lot of lots) {
      const ym = lot.acquired_date.slice(0, 7);
      if (!/^\d{4}-\d{2}$/.test(ym) || lot.cost_basis_paise <= 0) continue;
      allMonths.add(ym);
      let list = lotsByIsin.get(lot.isin);
      if (!list) {
        list = [];
        lotsByIsin.set(lot.isin, list);
      }
      list.push({ ym, paise: lot.cost_basis_paise });
    }

    const recentMonths = Array.from(allMonths).sort().slice(-4);
    const recentSet = new Set(recentMonths);
    const byScheme: Array<{ isin: string; name: string; monthlyPaise: number; monthsHit: number }> = [];
    let recentLumpSumPaise = 0;

    for (const [isin, list] of lotsByIsin.entries()) {
      const recent = list.filter((x) => recentSet.has(x.ym));
      if (recent.length === 0) continue;

      // Map rounded ₹100 bucket -> distinct calendar months containing that single-lot amount.
      const bucketMonths = new Map<number, Set<string>>();
      const bucketSample = new Map<number, number>();
      for (const item of recent) {
        const bucket = Math.round(item.paise / 10_000) * 10_000;
        let ms = bucketMonths.get(bucket);
        if (!ms) {
          ms = new Set();
          bucketMonths.set(bucket, ms);
        }
        ms.add(item.ym);
        bucketSample.set(bucket, item.paise);
      }

      // Pick the single-lot amount appearing in the most distinct months (ties -> largest).
      let bestBucket = 0;
      let bestMonths = 0;
      for (const [bucket, ms] of bucketMonths.entries()) {
        if (ms.size > bestMonths || (ms.size === bestMonths && bucket > bestBucket)) {
          bestBucket = bucket;
          bestMonths = ms.size;
        }
      }

      if (bestMonths >= 2 && bestBucket > 0) {
        const sipPaise = bucketSample.get(bestBucket) ?? bestBucket;
        byScheme.push({
          isin,
          name: schemeNameByIsin.get(isin) ?? isin,
          monthlyPaise: sipPaise,
          monthsHit: bestMonths
        });

        // Count only non-matching amounts as separate lump-sum inflows (never combined with SIP).
        for (const item of recent) {
          const b = Math.round(item.paise / 10_000) * 10_000;
          if (b !== bestBucket) {
            recentLumpSumPaise += item.paise;
          }
        }
      } else {
        for (const item of recent) {
          recentLumpSumPaise += item.paise;
        }
      }
    }

    byScheme.sort((a, b) => b.monthlyPaise - a.monthlyPaise);
    const totalMonthlyPaise = byScheme.reduce((sum, s) => sum + s.monthlyPaise, 0);
    return { totalMonthlyPaise, recentLumpSumPaise, monthsCount: recentMonths.length, byScheme };
  });

  function toggleGroup(key: string) {
    expandedGroups = { ...expandedGroups, [key]: !expandedGroups[key] };
  }

  function handleError(err: unknown) {
    if (err instanceof AuthError && onAuthRequired) {
      onAuthRequired();
      errorMessage = null;
      return;
    }
    errorMessage = err instanceof Error ? err.message : String(err);
  }

  function fmtCurrency(paise: number): string {
    if (zenMode) return '₹ ••••••';
    return new Intl.NumberFormat('en-IN', {
      style: 'currency',
      currency: policy?.base_currency || 'INR',
      maximumFractionDigits: 0
    }).format(paise / 100);
  }

  function fmtUnits(micros: number): string {
    if (zenMode) return '••••';
    return (micros / 1_000_000).toFixed(3);
  }

  function fmtPct(bps: number): string {
    return `${(bps / 100).toFixed(1)}%`;
  }

  function computeRealValuations(): BucketValuation[] {
    if (!policy) return [];
    if (initialValuations.length > 0) return initialValuations;

    const bucketByIsin = new Map<string, string>();
    for (const bucket of policy.buckets) {
      for (const scheme of bucket.schemes) {
        bucketByIsin.set(scheme.isin, bucket.id);
      }
    }

    const totals = new Map<string, number>();
    for (const lot of fifoSummary?.open_lots ?? []) {
      const bucketId = bucketByIsin.get(lot.isin);
      if (!bucketId) continue;
      const value = lot.current_value_paise ?? lot.cost_basis_paise;
      totals.set(bucketId, (totals.get(bucketId) ?? 0) + value);
    }

    return policy.buckets
      .filter((b) => b.role === 'ACTIVE')
      .map((b) => ({
        bucket_id: b.id,
        name: b.name,
        current_value_paise: totals.get(b.id) ?? 0
      }));
  }

  async function refreshPlan() {
    if (!policy) return;
    if (!hasRealHoldings && !useSampleData) {
      plan = null;
      return;
    }
    try {
      const vals: BucketValuation[] = hasRealHoldings
        ? computeRealValuations()
        : policy.buckets
            .filter((b) => b.role === 'ACTIVE')
            .map((b, idx) => ({
              bucket_id: b.id,
              name: b.name,
              current_value_paise: idx === 1 ? 21000000 : 35000000
            }));
      plan = await planFreshInflow(vals, Math.round(inflowInr * 100));
      const totalSell = hasRealHoldings
        ? plan.rows.reduce((sum, r) => sum + r.suggested_sell_paise, 0)
        : 0;
      if (hasRealHoldings && totalSell > 0) {
        const todayIso = new Date().toISOString().slice(0, 10);
        waterfall = await buildTrimWaterfall(todayIso, totalSell, false, true);
      } else {
        waterfall = null;
      }
    } catch (err) {
      handleError(err);
    }
  }

  async function reloadFifo() {
    const todayIso = new Date().toISOString().slice(0, 10);
    fifoSummary = await getFifoTaxSummary(todayIso);
    await refreshPlan();
  }

  function addBucket() {
    if (!policy) return;
    const idx = policy.buckets.length + 1;
    const id = `bucket_${Date.now().toString(36)}`;
    const next: BucketConfig = {
      id,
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

    // Remove from any other bucket first (enforces strict 1 scheme -> 1 bucket).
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
    if (!policy) return;
    const target = policy.buckets.find((b) => b.id === bucketId);
    if (!target) return;
    target.schemes = target.schemes.filter((s) => s.isin !== isin);
  }

  function handleAddManualScheme() {
    if (!newSchemeIsin.trim() || !newSchemeBucketId) {
      errorMessage = 'Enter an ISIN and pick a bucket.';
      return;
    }
    errorMessage = null;
    assignSchemeToBucket(
      newSchemeIsin,
      newSchemeName,
      newSchemeBucketId,
      newSchemeTaxCategory,
      newSchemeExitLoadDays
    );
    newSchemeIsin = '';
    newSchemeName = '';
    newSchemeExitLoadDays = 0;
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
      const schemeMap = new Map<string, ParsedCasText['schemes'][number]>();
      const txCounts = new Map<string, number>();
      const mergedTx: ParsedCasText['transactions'] = [];
      const warnings: string[] = [];

      for (const file of casFiles) {
        const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
        const parsed = await parseCasPdf(bytes, casPassword);
        for (const s of parsed.schemes) {
          const sk = `${s.folio_no}||${s.isin}`;
          if (!schemeMap.has(sk)) schemeMap.set(sk, { ...s });
        }
        // Multiset merge across selected PDFs (preserves legitimate same-day SIPs,
        // deduplicates overlapping statements regardless of upload order).
        const fileOcc = new Map<string, number>();
        for (const tx of parsed.transactions) {
          const tk = `${tx.folio_no}||${tx.isin}||${tx.tx_date}||${tx.tx_type}||${tx.units_micros}||${tx.amount_paise}`;
          const occ = (fileOcc.get(tk) ?? 0) + 1;
          fileOcc.set(tk, occ);
          const have = txCounts.get(tk) ?? 0;
          if (occ > have) {
            txCounts.set(tk, occ);
            mergedTx.push(tx);
          }
        }
        warnings.push(...parsed.warnings);
      }

      casPassword = '';
      casResult = {
        schemes: Array.from(schemeMap.values()),
        transactions: mergedTx,
        warnings
      };
      statusMessage = `Parsed ${casFiles.length} PDF${casFiles.length === 1 ? '' : 's'}: ${casResult.schemes.length} schemes and ${casResult.transactions.length} unique transactions ready to commit.`;
    } catch (err) {
      handleError(err);
    } finally {
      casParsing = false;
    }
  }

  onMount(async () => {
    try {
      const todayIso = new Date().toISOString().slice(0, 10);
      const [loadedPolicy, loadedNav] = await Promise.all([
        getPolicy(),
        getNavCacheStatus()
      ]);
      policy = loadedPolicy;
      navStatus = loadedNav;
      if (loadedPolicy.buckets.length > 0) {
        newSchemeBucketId = loadedPolicy.buckets[0].id;
      }

      // Load FIFO independently so an incomplete import history never leaves `policy` null
      // or empties the Buckets & Schemes tab.
      try {
        fifoSummary = await getFifoTaxSummary(todayIso);
        await refreshPlan();
      } catch (fifoErr) {
        handleError(fifoErr);
      }
    } catch (err) {
      handleError(err);
    }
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

  <nav class="tabs" aria-label="Workspace Sections">
    <button
      type="button"
      class="tab"
      class:tab-active={activeTab === 'overview'}
      onclick={() => {
        activeTab = 'overview';
        refreshPlan();
      }}
    >
      Overview
    </button>
    <button
      type="button"
      class="tab"
      class:tab-active={activeTab === 'buckets'}
      onclick={() => (activeTab = 'buckets')}
    >
      Buckets &amp; Schemes
      {#if discoveredUnmappedIsins.length > 0}
        <span class="badge-warn">{discoveredUnmappedIsins.length}</span>
      {/if}
    </button>
    <button
      type="button"
      class="tab"
      class:tab-active={activeTab === 'import'}
      onclick={() => (activeTab = 'import')}
    >
      Import
    </button>
    <button
      type="button"
      class="tab"
      class:tab-active={activeTab === 'tax'}
      onclick={() => (activeTab = 'tax')}
    >
      Tax Lots (FIFO)
    </button>
  </nav>

  {#if errorMessage}
    <div class="alert alert-error" role="alert">{errorMessage}</div>
  {/if}
  {#if statusMessage}
    <div class="alert alert-ok" role="status">{statusMessage}</div>
  {/if}

  {#if activeTab === 'overview'}
    {#if !hasRealHoldings && !useSampleData}
      <div class="card empty-state">
        <h3>No portfolio data yet</h3>
        <p class="subtitle">
          Start by importing your CAS PDF or broker CSV, then assign your ISINs to buckets.
        </p>
        <div class="chips">
          <button type="button" class="btn-primary" onclick={() => (activeTab = 'import')}>
            Go to Import
          </button>
          <button type="button" class="btn-secondary" onclick={() => (activeTab = 'buckets')}>
            Configure Buckets
          </button>
          <button
            type="button"
            class="btn-secondary"
            onclick={() => {
              useSampleData = true;
              refreshPlan();
            }}
          >
            Preview with sample data
          </button>
        </div>
      </div>
    {:else if plan}
      {#if !hasRealHoldings && useSampleData}
        <div class="alert sample-banner" role="status">
          <span>Showing illustrative sample data — import your CAS PDF or CSV for real figures.</span>
          <button
            type="button"
            class="btn-secondary"
            onclick={() => {
              useSampleData = false;
              plan = null;
            }}
          >
            Hide sample data
          </button>
        </div>
      {/if}
      {#if fifoSummary && fifoSummary.unmapped_isins.length > 0 && hasRealHoldings}
        <div class="alert sample-banner" role="status">
          <span>
            {fifoSummary.unmapped_isins.length} imported ISIN(s) are not assigned to a bucket yet
            and are excluded from active drift math.
          </span>
          <button type="button" class="btn-secondary" onclick={() => (activeTab = 'buckets')}>
            Assign ISINs
          </button>
        </div>
      {/if}
      <DashboardCharts
        rows={plan.rows}
        investedPaise={hasRealHoldings ? (fifoSummary?.total_invested_paise ?? 0) : 0}
        currentTotalPaise={hasRealHoldings ? (fifoSummary?.total_current_value_paise ?? 0) : 0}
        xirrBps={hasRealHoldings ? (fifoSummary?.xirr_bps ?? null) : null}
        currency={policy?.base_currency || 'INR'}
        {zenMode}
      />
      {#if hasRealHoldings && fifoSummary && fifoSummary.open_lots.length > 0}
        <FundPerformanceCharts
          lots={fifoSummary.open_lots}
          {policy}
          schemeNames={schemeNameByIsin}
          {zenMode}
        />
      {/if}
      <div class="card">
        <div
          class="verdict-banner"
          class:verdict-ok={plan.verdict.startsWith('Balanced')}
          class:verdict-action={!plan.verdict.startsWith('Balanced')}
        >
          {plan.verdict}
        </div>
        {#if hasRealHoldings && detectedSip.totalMonthlyPaise > 0}
          <div class="sip-strip">
            <div style="flex:1;min-width:220px;">
              <div>
                <span class="subtitle" style="margin:0;">
                  Recurring SIP ({detectedSip.byScheme.length} scheme{detectedSip.byScheme.length === 1 ? '' : 's'}, separate from lump-sum inflows):
                </span>
                <strong class="val-cyan" style="margin-left:0.4rem;">
                  {fmtCurrency(detectedSip.totalMonthlyPaise)} / month
                </strong>
              </div>
              {#if detectedSip.recentLumpSumPaise > 0}
                <div class="subtitle" style="margin-top:0.15rem;">
                  Other non-SIP inflows (last {detectedSip.monthsCount} active months, excluded):
                  {fmtCurrency(detectedSip.recentLumpSumPaise)}
                </div>
              {/if}
              {#if showSipBreakdown}
                <ul class="scheme-list" style="margin-top:0.45rem;">
                  {#each detectedSip.byScheme as s (s.isin)}
                    <li>
                      <span class="mono">{s.isin}</span>
                      <span class="scheme-name">{s.name} ({s.monthsHit}/{detectedSip.monthsCount} mo)</span>
                      <strong class="val-cyan num">{fmtCurrency(s.monthlyPaise)}</strong>
                    </li>
                  {/each}
                </ul>
              {/if}
            </div>
            <div class="chips">
              <button
                type="button"
                class="chip"
                onclick={() => (showSipBreakdown = !showSipBreakdown)}
              >
                {showSipBreakdown ? 'Hide breakdown' : 'Show breakdown'}
              </button>
              <button
                type="button"
                class="chip"
                onclick={() => {
                  inflowInr = Math.round(detectedSip.totalMonthlyPaise / 100);
                  refreshPlan();
                }}
              >
                Use as inflow
              </button>
            </div>
          </div>
        {/if}
        <div class="inflow-controls">
          <label for="inflow-slider">
            Plan next investment: <strong>{fmtCurrency(inflowInr * 100)}</strong>
          </label>
          <input
            id="inflow-slider"
            type="range"
            min="0"
            max="200000"
            step="1000"
            bind:value={inflowInr}
            oninput={refreshPlan}
          />
          <div class="chips">
            {#each [0, 10000, 25000, 50000, 100000] as amt}
              <button
                type="button"
                class="chip"
                onclick={() => {
                  inflowInr = amt;
                  refreshPlan();
                }}
              >
                {fmtCurrency(amt * 100)}
              </button>
            {/each}
          </div>
        </div>
        <RebalanceWaterfall
          rows={plan.rows}
          inflowPaise={plan.inflow_paise}
          unallocatedCashPaise={plan.unallocated_cash_paise}
          currency={policy?.base_currency || 'INR'}
          {zenMode}
        />

        <!-- Plain-English Visual Explanation of the v3.0 Decision -->
        <div class="explain-box" aria-label="Why this plan is suggested">
          <div class="card-head-row">
            <h4>Why this plan? (v3.0 Decision Flow)</h4>
            <span class="subtitle">
              Rules: {policy?.triggers.cooldown_days ?? 30}d cooldown ·
              Min trade {fmtCurrency(policy?.triggers.min_trade_paise ?? 100000)} ·
              Liquid cap {((policy?.triggers.liquid_hard_cap_bps ?? 1500) / 100).toFixed(0)}% ·
              Taxable trim {((policy?.triggers.taxable_trim_fraction_bps ?? 5000) / 100).toFixed(0)}%
            </span>
          </div>

          <div class="flow-steps">
            <div class="flow-step flow-cyan">
              <span class="flow-num">1 · Check Bands</span>
              <p>
                Compare each active bucket against its allowed safe band. Legacy &amp; excluded
                buckets never distort these percentages.
              </p>
            </div>
            <span class="flow-arrow" aria-hidden="true">→</span>
            <div class="flow-step flow-emerald">
              <span class="flow-num">2 · Fresh Cash First</span>
              <p>
                Route your new investment into the most underweight buckets first — zero sells,
                zero taxes, zero exit load.
              </p>
            </div>
            <span class="flow-arrow" aria-hidden="true">→</span>
            <div class="flow-step flow-amber">
              <span class="flow-num">3 · Tax-Aware Trim Only If Needed</span>
              <p>
                If a bucket still breaches its upper ceiling, sell strictly FIFO in order:
                <strong>Legacy → Losses → ₹1.25L Exempt LTCG → 50% Taxable LTCG → Urgent STCG</strong>.
              </p>
            </div>
          </div>

          <ul class="why-list">
            {#each plan.rows as row (row.bucket_id)}
              {@const cfg = policy?.buckets.find((b) => b.id === row.bucket_id)}
              {@const lowBps = Math.max(0, row.target_bps - (cfg?.band_lower_bps ?? 0))}
              {@const highBps = row.target_bps + (cfg?.band_upper_bps ?? 0)}
              <li
                class:why-under={row.status === 'UNDERWEIGHT'}
                class:why-over={row.status === 'OVERWEIGHT'}
                class:why-ok={row.status === 'BALANCED'}
              >
                <div class="why-head">
                  <strong>{row.name}</strong>
                  <span class="pill" class:pill-harvest={row.status === 'UNDERWEIGHT'} class:pill-stcg={row.status === 'OVERWEIGHT'} class:pill-ltcg={row.status === 'BALANCED'}>
                    {row.status}
                  </span>
                </div>
                <div class="why-detail">
                  Currently <strong>{fmtPct(row.current_bps)}</strong> (safe band {fmtPct(lowBps)}–{fmtPct(highBps)}, target {fmtPct(row.target_bps)}).
                  {#if row.suggested_buy_paise > 0}
                    Suggested buy: <strong class="val-pos">+{fmtCurrency(row.suggested_buy_paise)}</strong> → moves to <strong>{fmtPct(row.after_inflow_bps)}</strong>.
                  {:else if row.suggested_sell_paise > 0}
                    Still above ceiling after inflow — suggested trim: <strong class="val-neg">−{fmtCurrency(row.suggested_sell_paise)}</strong>.
                  {:else}
                    No trade needed right now.
                  {/if}
                </div>
              </li>
            {/each}
          </ul>
        </div>
        {#if plan.trim_routes && plan.trim_routes.length > 0}
          <div class="trim-routes">
            <h4>Where Excess Trim Proceeds Should Go</h4>
            <p class="preview-summary">
              When you sell overweight buckets above their ceiling, move that money here in
              priority order (underweight deficits first, then your liquid/arbitrage sink up to its
              cap):
            </p>
            <ul class="scheme-list">
              {#each plan.trim_routes as route, idx (`${idx}-${route.target_bucket_id}-${route.reason}`)}
                <li>
                  <span class="pill pill-harvest">Move #{idx + 1}</span>
                  <span class="scheme-name">
                    Move into <strong>{route.target_bucket_name}</strong> — {route.reason}
                  </span>
                  <span class="val-pos num"><strong>{fmtCurrency(route.amount_paise)}</strong></span>
                </li>
              {/each}
            </ul>
          </div>
        {/if}
        {#if waterfall && waterfall.steps.length > 0}
          <div class="trim-routes">
            <div class="card-head-row">
              <h4>v3.0 Tax-Aware Trim Waterfall</h4>
              <span class="subtitle">
                Tax drag (incl. 4% cess):
                <strong class={waterfall.total_tax_drag_paise > 0 ? 'val-neg' : 'val-pos'}>
                  {fmtCurrency(waterfall.total_tax_drag_paise)}
                </strong>
                · Sec 112A used: {fmtCurrency(waterfall.ltcg_exemption_consumed_paise)}
              </span>
            </div>
            <div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Tier</th>
                    <th>ISIN</th>
                    <th>Acquired</th>
                    <th class="num">Proceeds</th>
                    <th class="num">Gain</th>
                    <th class="num">Tax Drag</th>
                  </tr>
                </thead>
                <tbody>
                  {#each waterfall.steps as step, idx (`${idx}-${step.folio_no}-${step.isin}-${step.acquired_date}-${step.tier}`)}
                    <tr>
                      <td>
                        <span
                          class="pill"
                          class:pill-stcg={step.tier === 'LEGACY_PHASE_OUT' || step.tier === 'STCG_URGENT'}
                          class:pill-ltcg={step.tier === 'LTCG_WITHIN_EXEMPTION'}
                          class:pill-harvest={step.tier === 'LOSS_HARVEST' || step.tier === 'LTCG_BEYOND_EXEMPTION'}
                        >
                          {step.tier}
                        </span>
                      </td>
                      <td class="mono">{step.isin}</td>
                      <td>{step.acquired_date}</td>
                      <td class="num">{fmtCurrency(step.proceeds_paise)}</td>
                      <td class="num" class:val-pos={step.realized_gain_paise >= 0} class:val-neg={step.realized_gain_paise < 0}>
                        {fmtCurrency(step.realized_gain_paise)}
                      </td>
                      <td class="num" class:val-neg={step.tax_drag_paise > 0} class:val-pos={step.tax_drag_paise === 0}>
                        {fmtCurrency(step.tax_drag_paise)}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
            {#if waterfall.deferral_reason}
              <p class="preview-summary">{waterfall.deferral_reason}</p>
            {/if}
          </div>
        {/if}
      </div>
    {:else}
      <div class="card empty-state">
        <h3>Overview needs a valid bucket policy</h3>
        <p class="subtitle">
          Make sure your active buckets sum to 100.0% and are saved in Buckets &amp; Schemes, then
          come back here.
        </p>
        <div class="chips">
          <button type="button" class="btn-primary" onclick={() => (activeTab = 'buckets')}>
            Open Buckets &amp; Schemes
          </button>
          <button type="button" class="btn-secondary" onclick={refreshPlan}>Retry</button>
        </div>
      </div>
    {/if}
  {:else if activeTab === 'buckets' && policy}
    <div class="card">
      <div class="card-head-row">
        <div>
          <h3>Buckets &amp; Targets</h3>
          <p class="subtitle">Manually add, rename, or remove buckets and assign their target allocations.</p>
        </div>
        <button type="button" class="btn-secondary" onclick={addBucket}>+ Add Bucket</button>
      </div>

      <div class="bucket-editor">
        {#each policy.buckets as bucket (bucket.id)}
          <div class="bucket-block" style="border-left: 3px solid {bucket.color || '#73dac6'};">
            <div class="editor-row">
              <span class="role-dot role-{bucket.role.toLowerCase()}" title={bucket.role}></span>
              <input
                type="text"
                bind:value={bucket.name}
                aria-label="Bucket name"
                class="name-input"
              />
              <select
                aria-label="Bucket role"
                value={bucket.role}
                onchange={(e) => {
                  bucket.role = (e.currentTarget as HTMLSelectElement).value as BucketRole;
                }}
              >
                <option value="ACTIVE">Active</option>
                <option value="LEGACY_PHASE_OUT">Legacy Phase-Out</option>
                <option value="EXCLUDED">Excluded</option>
              </select>
              <label class="inline-field">
                Target %
                <input
                  type="number"
                  min="0"
                  max="100"
                  step="0.5"
                  value={bucket.target_bps / 100}
                  disabled={bucket.role !== 'ACTIVE'}
                  oninput={(e) => {
                    const val = Number((e.currentTarget as HTMLInputElement).value);
                    bucket.target_bps = Math.round(val * 100);
                  }}
                />
              </label>
              <label class="inline-field">
                Band ±%
                <input
                  type="number"
                  min="0"
                  max="25"
                  step="0.5"
                  value={bucket.band_lower_bps / 100}
                  disabled={bucket.role !== 'ACTIVE'}
                  oninput={(e) => {
                    const val = Math.round(Number((e.currentTarget as HTMLInputElement).value) * 100);
                    bucket.band_lower_bps = val;
                    bucket.band_upper_bps = val;
                  }}
                />
              </label>
              <label class="inline-field">
                <input type="checkbox" bind:checked={bucket.is_liquid_sink} />
                Liquid sink
              </label>
              <button type="button" class="btn-danger" onclick={() => removeBucket(bucket.id)}>
                Delete
              </button>
            </div>

            {#if bucket.schemes.length > 0}
              <ul class="scheme-list">
                {#each bucket.schemes as scheme (scheme.isin)}
                  <li>
                    <span class="mono">{scheme.isin}</span>
                    <span class="scheme-name">{scheme.name}</span>
                    <select
                      aria-label="Tax category"
                      bind:value={scheme.tax_category}
                    >
                      {#each TAX_CATEGORIES as cat}
                        <option value={cat.value}>{cat.label}</option>
                      {/each}
                    </select>
                    <label class="inline-field">
                      Exit load (d)
                      <input
                        type="number"
                        min="0"
                        max="1825"
                        bind:value={scheme.exit_load_days}
                        style="width:4.5rem;"
                      />
                    </label>
                    <button
                      type="button"
                      class="btn-link"
                      onclick={() => removeScheme(bucket.id, scheme.isin)}
                    >
                      Remove
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        {/each}
      </div>

      <div class="save-bar">
        <span class:sum-bad={activeTargetSumBps !== 10000}>
          Active target sum: {fmtPct(activeTargetSumBps)} (must be 100.0%)
        </span>
        <button
          type="button"
          class="btn-primary"
          disabled={activeTargetSumBps !== 10000}
          onclick={handleSavePolicy}
        >
          Save Policy
        </button>
      </div>
    </div>

    {#if discoveredUnmappedIsins.length > 0}
      <div class="card">
        <h3>Unmapped ISINs ({discoveredUnmappedIsins.length})</h3>
        <p class="subtitle">Assign each imported fund to a bucket so it appears in your rebalance plan and gets the right tax holding rule.</p>
        <ul class="scheme-list">
          {#each discoveredUnmappedIsins as item (item.isin)}
            <li>
              <span class="mono">{item.isin}</span>
              <span class="scheme-name">{item.name}</span>
              <select
                aria-label="Assign bucket"
                onchange={(e) => {
                  const val = (e.currentTarget as HTMLSelectElement).value;
                  if (val) assignSchemeToBucket(item.isin, item.name, val);
                }}
              >
                <option value="">Assign to bucket…</option>
                {#each policy.buckets as b (b.id)}
                  <option value={b.id}>{b.name}</option>
                {/each}
              </select>
            </li>
          {/each}
        </ul>
      </div>
    {/if}

    <div class="card">
      <h3>Add Scheme ISIN Manually</h3>
      <div class="cas-row">
        <input type="text" placeholder="ISIN (e.g. INF879O01027)" bind:value={newSchemeIsin} />
        <input type="text" placeholder="Scheme name (optional)" bind:value={newSchemeName} />
        <select bind:value={newSchemeBucketId} aria-label="Target bucket">
          {#each policy.buckets as b (b.id)}
            <option value={b.id}>{b.name}</option>
          {/each}
        </select>
        <select bind:value={newSchemeTaxCategory} aria-label="Tax category">
          {#each TAX_CATEGORIES as cat}
            <option value={cat.value}>{cat.label}</option>
          {/each}
        </select>
        <button type="button" class="btn-secondary" onclick={handleAddManualScheme}>Add</button>
      </div>
    </div>
  {:else if activeTab === 'import'}
    <div class="card">
      <h3>Import CAS PDF (CAMS / KFintech)</h3>
      <p class="preview-summary">
        {isDesktopApp()
          ? 'Decrypted in-memory inside the desktop app.'
          : 'Sent only to your local server on 127.0.0.1 with Bearer auth.'}
      </p>
      <div class="cas-row">
        <input
          type="file"
          multiple
          accept="application/pdf,.pdf"
          aria-label="Select one or more CAS PDF files"
          onchange={(e) => {
            const input = e.currentTarget as HTMLInputElement;
            casFiles = input.files ? Array.from(input.files) : [];
          }}
        />
        <input
          type="password"
          bind:value={casPassword}
          placeholder="PDF password (e.g. PAN)"
          aria-label="CAS PDF password"
        />
        <button
          type="button"
          class="btn-primary"
          disabled={casFiles.length === 0 || casParsing}
          onclick={handleParseCasPdf}
        >
          {casParsing
            ? 'Parsing...'
            : casFiles.length > 1
              ? `Parse & Merge ${casFiles.length} PDFs`
              : 'Parse CAS PDF'}
        </button>
      </div>
      {#if casResult}
        <p class="preview-summary">
          Extracted {casResult.schemes.length} schemes · {casResult.transactions.length} transactions
          {#if casResult.warnings.length > 0}
            · {casResult.warnings.length} warnings
          {/if}
        </p>
        {#if casResult.transactions.length > 0}
          <div class="chips">
            <button
              type="button"
              class="btn-primary"
              disabled={casCommitting}
              onclick={handleCommitCasTransactions}
            >
              {casCommitting
                ? 'Committing...'
                : `Commit ${casResult.transactions.length} Transactions to Ledger`}
            </button>
          </div>
        {/if}
        {#if casResult.warnings.length > 0}
          <ul class="preview-summary" style="margin: 0; padding-left: 1.2rem;">
            {#each casResult.warnings.slice(0, 5) as warn}
              <li>{warn}</li>
            {/each}
          </ul>
        {/if}
      {/if}
    </div>

    <div class="card">
      <h3>Import Broker CSV (Dry-Run Preview)</h3>
      <textarea
        rows="5"
        bind:value={csvText}
        placeholder="folio,isin,date,type,units,amount"
        aria-label="Paste broker CSV"
      ></textarea>
      <div class="chips">
        <button type="button" class="btn-secondary" onclick={handlePreviewCsv}>Preview Diff</button>
        {#if csvPreview && csvPreview.new_rows.length > 0}
          <button type="button" class="btn-primary" onclick={handleCommitCsv}>
            Commit {csvPreview.new_rows.length} New Rows
          </button>
        {/if}
        {#if lastBatchId}
          <button type="button" class="btn-secondary" onclick={handleUndoLastImport}>
            Undo Last Import
          </button>
        {/if}
      </div>
      {#if csvPreview}
        <p class="preview-summary">
          Read {csvPreview.total_rows_read} rows · {csvPreview.new_rows.length} new ·
          {csvPreview.duplicate_count} duplicates skipped · {csvPreview.unmapped_isins.length}
          unmapped ISINs
        </p>
      {/if}
    </div>

    <div class="card">
      <h3>Offline AMFI NAV Import</h3>
      <p class="preview-summary">
        If online sync is blocked, paste contents of <code>portal.amfiindia.com/spages/NAVAll.txt</code> here.
      </p>
      <textarea
        rows="3"
        bind:value={manualNavText}
        placeholder="Paste NAVAll.txt contents..."
        aria-label="Paste AMFI NAVAll.txt"
      ></textarea>
      <div class="chips">
        <button
          type="button"
          class="btn-secondary"
          disabled={!manualNavText.trim() || syncingNavs}
          onclick={handleManualNavImport}
        >
          Import NAV Text
        </button>
      </div>
    </div>

    <div class="card">
      <h3>Reset Imported Transactions</h3>
      <p class="preview-summary">
        Clears all imported transactions so you can cleanly re-import your CAS PDF or CSV. Your
        buckets, scheme mappings, and NAV cache are kept intact.
      </p>
      <div class="chips">
        {#if !confirmClearLedger}
          <button
            type="button"
            class="btn-danger"
            onclick={() => (confirmClearLedger = true)}
          >
            Clear Transactions
          </button>
        {:else}
          <button
            type="button"
            class="btn-danger"
            onclick={handleClearAllTransactions}
          >
            Confirm: Delete All Transactions
          </button>
          <button
            type="button"
            class="btn-secondary"
            onclick={() => (confirmClearLedger = false)}
          >
            Cancel
          </button>
        {/if}
      </div>
    </div>
  {:else if activeTab === 'tax' && fifoSummary}
    <div class="kpi-grid">
      <div class="kpi-card kpi-emerald">
        <span class="subtitle">Realized LTCG (FY)</span>
        <strong class:val-pos={fifoSummary.realized_ltcg_paise > 0} class:val-neg={fifoSummary.realized_ltcg_paise < 0}>
          {fmtCurrency(fifoSummary.realized_ltcg_paise)}
        </strong>
      </div>
      <div class="kpi-card kpi-amber">
        <span class="subtitle">Realized STCG (FY)</span>
        <strong class:val-pos={fifoSummary.realized_stcg_paise > 0} class:val-neg={fifoSummary.realized_stcg_paise < 0}>
          {fmtCurrency(fifoSummary.realized_stcg_paise)}
        </strong>
      </div>
      <div class="kpi-card kpi-cyan">
        <span class="subtitle">Sec 112A Remaining</span>
        <strong class="val-cyan">{fmtCurrency(fifoSummary.exemption_remaining_paise)}</strong>
      </div>
      <div class="kpi-card kpi-violet">
        <span class="subtitle">Dividends (FY)</span>
        <strong>{fmtCurrency(fifoSummary.realized_dividend_paise)}</strong>
      </div>
    </div>

    <div class="card">
      <div class="card-head-row">
        <h3>Grouped Tax Lots ({groupedTaxLots.length} schemes · {fifoSummary.open_lots.length} lots)</h3>
        <span class="subtitle">Click any scheme row to expand individual FIFO lots</span>
      </div>
      {#if groupedTaxLots.length === 0}
        <p class="subtitle">No open tax lots yet. Import your CAS PDF or CSV in the Import tab.</p>
      {:else}
        <div class="group-list">
          {#each groupedTaxLots as group (group.key)}
            {@const isOpen = Boolean(expandedGroups[group.key])}
            <div class="lot-group">
              <button type="button" class="lot-group-head" onclick={() => toggleGroup(group.key)}>
                <div class="lg-title">
                  <span class="lg-chev">{isOpen ? '▼' : '▶'}</span>
                  <div>
                    <strong>{group.scheme_name}</strong>
                    <div class="lg-meta">
                      <span class="mono">{group.isin}</span>
                      {#if group.folio_no}<span>· Folio {group.folio_no}</span>{/if}
                      <span>· {group.lots.length} lot{group.lots.length === 1 ? '' : 's'}</span>
                    </div>
                  </div>
                </div>
                <div class="lg-pills">
                  {#if group.ltcg_count > 0}
                    <span class="pill pill-ltcg">{group.ltcg_count} LTCG</span>
                  {/if}
                  {#if group.stcg_count > 0}
                    <span class="pill pill-stcg">{group.stcg_count} STCG</span>
                  {/if}
                  {#if group.harvest_count > 0}
                    <span class="pill pill-harvest">{group.harvest_count} Harvest</span>
                  {/if}
                </div>
                <div class="lg-nums">
                  <span class="lg-val">
                    {group.current_value_paise !== null
                      ? fmtCurrency(group.current_value_paise)
                      : fmtCurrency(group.cost_basis_paise)}
                  </span>
                  {#if group.unrealized_gain_paise !== null}
                    <span
                      class="lg-gain"
                      class:val-pos={group.unrealized_gain_paise >= 0}
                      class:val-neg={group.unrealized_gain_paise < 0}
                    >
                      {group.unrealized_gain_paise >= 0 ? '+' : ''}{fmtCurrency(group.unrealized_gain_paise)}
                    </span>
                  {:else}
                    <span class="subtitle">No NAV</span>
                  {/if}
                </div>
              </button>

              {#if isOpen}
                <div class="table-wrap lot-group-body">
                  <table>
                    <thead>
                      <tr>
                        <th>Acquired</th>
                        <th>Days</th>
                        <th class="num">Units</th>
                        <th class="num">Cost Basis</th>
                        <th class="num">Current Value</th>
                        <th class="num">Gain</th>
                        <th>Class</th>
                      </tr>
                    </thead>
                    <tbody>
                      {#each group.lots as lot, idx (`${idx}-${lot.acquired_date}-${lot.units_micros}-${lot.cost_basis_paise}`)}
                        <tr>
                          <td>{lot.acquired_date}</td>
                          <td class="num">{lot.holding_days}d</td>
                          <td class="num">{fmtUnits(lot.units_micros)}</td>
                          <td class="num">{fmtCurrency(lot.cost_basis_paise)}</td>
                          <td class="num">
                            {lot.current_value_paise !== null ? fmtCurrency(lot.current_value_paise) : 'No NAV'}
                          </td>
                          <td
                            class="num"
                            class:val-pos={lot.unrealized_gain_paise !== null && lot.unrealized_gain_paise >= 0}
                            class:val-neg={lot.unrealized_gain_paise !== null && lot.unrealized_gain_paise < 0}
                          >
                            {lot.unrealized_gain_paise !== null
                              ? `${lot.unrealized_gain_paise >= 0 ? '+' : ''}${fmtCurrency(lot.unrealized_gain_paise)}`
                              : '—'}
                          </td>
                          <td>
                            <span class="pill" class:pill-ltcg={lot.is_ltcg} class:pill-stcg={!lot.is_ltcg}>
                              {lot.is_ltcg ? 'LTCG' : 'STCG'}
                            </span>
                            {#if lot.harvest_eligible}
                              <span class="pill pill-harvest">Harvest</span>
                            {/if}
                          </td>
                        </tr>
                      {/each}
                    </tbody>
                  </table>
                </div>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }
  .panel-header,
  .card-head-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 1rem;
    flex-wrap: wrap;
  }
  .subtitle {
    margin: 0.25rem 0 0;
    opacity: 0.75;
    font-size: 0.85rem;
  }
  .tabs {
    position: sticky;
    top: 0;
    z-index: 10;
    background: #13141c;
    display: flex;
    gap: 0.4rem;
    border-bottom: 1px solid rgba(255, 255, 255, 0.12);
    padding: 0.5rem 0 0.4rem;
    flex-wrap: wrap;
  }
  .tab {
    border: none;
    background: transparent;
    color: inherit;
    opacity: 0.75;
    padding: 0.45rem 0.85rem;
    border-radius: 0.5rem;
    cursor: pointer;
    font-size: 0.9rem;
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
  }
  .tab-active {
    background: rgba(115, 218, 198, 0.16);
    color: #73dac6;
    opacity: 1;
    font-weight: 600;
  }
  .badge-warn {
    background: #e0af68;
    color: #13141c;
    border-radius: 999px;
    font-size: 0.72rem;
    padding: 0.05rem 0.45rem;
    font-weight: 700;
  }
  .card {
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 0.75rem;
    padding: 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .card h3 {
    margin: 0;
  }
  .verdict {
    font-size: 1.05rem;
    font-weight: 600;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .chip,
  .btn-secondary,
  .btn-primary,
  .btn-danger {
    border-radius: 0.5rem;
    padding: 0.4rem 0.75rem;
    cursor: pointer;
    border: 1px solid rgba(255, 255, 255, 0.2);
    background: transparent;
    color: inherit;
    font-size: 0.84rem;
  }
  .btn-danger {
    border-color: rgba(247, 118, 142, 0.45);
    color: #f7768e;
  }
  .btn-link {
    background: none;
    border: none;
    color: #f7768e;
    cursor: pointer;
    font-size: 0.8rem;
  }
  .chip-active,
  .btn-primary {
    background: #73dac6;
    color: #13141c;
    border-color: #73dac6;
    font-weight: 600;
  }
  .btn-primary:disabled,
  .btn-secondary:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .bucket-editor {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .bucket-block {
    border: 1px solid rgba(255, 255, 255, 0.1);
    border-radius: 0.6rem;
    padding: 0.75rem;
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }
  .save-bar,
  .editor-row,
  .cas-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.65rem;
    flex-wrap: wrap;
  }
  .name-input {
    flex: 1;
    min-width: 140px;
  }
  .inline-field {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.82rem;
  }
  input[type='text'],
  input[type='number'],
  input[type='password'],
  select,
  textarea {
    padding: 0.35rem 0.55rem;
    border-radius: 0.45rem;
    border: 1px solid rgba(255, 255, 255, 0.2);
    background: rgba(0, 0, 0, 0.25);
    color: inherit;
    font-size: 0.84rem;
  }
  textarea {
    width: 100%;
    font-family: monospace;
  }
  .scheme-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .scheme-list li {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    flex-wrap: wrap;
    font-size: 0.84rem;
    padding: 0.35rem 0.5rem;
    border-radius: 0.4rem;
    background: rgba(255, 255, 255, 0.04);
  }
  .scheme-name {
    flex: 1;
    min-width: 160px;
  }
  .mono {
    font-family: monospace;
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .kpi-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: 0.75rem;
  }
  .kpi-card {
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 0.65rem;
    padding: 0.8rem 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .kpi-card strong {
    font-size: 1.1rem;
    font-variant-numeric: tabular-nums;
  }
  .table-wrap {
    overflow-x: auto;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.82rem;
  }
  th,
  td {
    padding: 0.45rem 0.6rem;
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
    text-align: left;
  }
  .preview-summary {
    font-size: 0.8rem;
    opacity: 0.8;
    margin: 0;
  }
  .sum-bad {
    color: #f7768e;
    font-weight: 600;
  }
  .alert {
    padding: 0.6rem 0.85rem;
    border-radius: 0.5rem;
    font-size: 0.88rem;
  }
  .alert-error {
    background: rgba(247, 118, 142, 0.15);
    border: 1px solid #f7768e;
  }
  .alert-ok {
    background: rgba(115, 218, 198, 0.15);
    border: 1px solid #73dac6;
  }
  .sample-banner {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem;
    flex-wrap: wrap;
    background: rgba(224, 175, 104, 0.12);
    border: 1px solid #e0af68;
  }
  .empty-state h3 {
    margin: 0;
  }
  .verdict-banner {
    padding: 0.65rem 0.9rem;
    border-radius: 0.55rem;
    font-size: 0.98rem;
    font-weight: 600;
  }
  .verdict-ok {
    background: rgba(115, 218, 198, 0.14);
    border-left: 3px solid #73dac6;
    color: #73dac6;
  }
  .verdict-action {
    background: rgba(125, 207, 255, 0.14);
    border-left: 3px solid #7dcfff;
    color: #7dcfff;
  }
  .role-dot {
    width: 9px;
    height: 9px;
    border-radius: 999px;
    flex-shrink: 0;
  }
  .role-active {
    background: #73dac6;
  }
  .role-legacy_phase_out {
    background: #e0af68;
  }
  .role-excluded {
    background: rgba(255, 255, 255, 0.35);
  }
  .kpi-emerald {
    border-left: 3px solid #73dac6;
  }
  .kpi-amber {
    border-left: 3px solid #e0af68;
  }
  .kpi-cyan {
    border-left: 3px solid #7dcfff;
  }
  .kpi-violet {
    border-left: 3px solid #9d7cd8;
  }
  .val-pos {
    color: #73dac6;
  }
  .val-neg {
    color: #f7768e;
  }
  .val-cyan {
    color: #7dcfff;
  }
  .group-list {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
  }
  .lot-group {
    border: 1px solid rgba(255, 255, 255, 0.1);
    border-radius: 0.6rem;
    overflow: hidden;
  }
  .lot-group-head {
    width: 100%;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem;
    flex-wrap: wrap;
    padding: 0.7rem 0.85rem;
    background: rgba(255, 255, 255, 0.03);
    border: none;
    color: inherit;
    cursor: pointer;
    text-align: left;
  }
  .lot-group-head:hover {
    background: rgba(255, 255, 255, 0.06);
  }
  .lg-title {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    flex: 1;
    min-width: 220px;
  }
  .lg-chev {
    font-size: 0.75rem;
    opacity: 0.7;
  }
  .lg-meta {
    font-size: 0.76rem;
    opacity: 0.72;
    display: flex;
    gap: 0.35rem;
    flex-wrap: wrap;
  }
  .lg-pills {
    display: flex;
    gap: 0.35rem;
    flex-wrap: wrap;
  }
  .lg-nums {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    font-variant-numeric: tabular-nums;
  }
  .lg-val {
    font-weight: 700;
    font-size: 0.95rem;
  }
  .lg-gain {
    font-size: 0.8rem;
    font-weight: 600;
  }
  .lot-group-body {
    padding: 0.25rem 0.6rem 0.6rem;
    background: rgba(0, 0, 0, 0.16);
  }
  .pill {
    display: inline-block;
    padding: 0.12rem 0.45rem;
    border-radius: 999px;
    font-size: 0.7rem;
    font-weight: 600;
    margin-right: 0.2rem;
  }
  .pill-ltcg {
    background: rgba(115, 218, 198, 0.18);
    color: #73dac6;
  }
  .pill-stcg {
    background: rgba(224, 175, 104, 0.18);
    color: #e0af68;
  }
  .pill-harvest {
    background: rgba(125, 207, 255, 0.18);
    color: #7dcfff;
  }
  .trim-routes {
    margin-top: 0.75rem;
    padding-top: 0.75rem;
    border-top: 1px solid rgba(255, 255, 255, 0.1);
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  .trim-routes h4 {
    margin: 0;
    font-size: 0.92rem;
  }
  .sip-strip {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.65rem;
    flex-wrap: wrap;
    padding: 0.55rem 0.8rem;
    border-radius: 0.5rem;
    background: rgba(125, 207, 255, 0.08);
    border: 1px solid rgba(125, 207, 255, 0.25);
    font-size: 0.84rem;
  }
  .explain-box {
    margin-top: 0.75rem;
    padding-top: 0.85rem;
    border-top: 1px solid rgba(255, 255, 255, 0.1);
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .explain-box h4 {
    margin: 0;
    font-size: 0.95rem;
  }
  .flow-steps {
    display: grid;
    grid-template-columns: 1fr auto 1fr auto 1.2fr;
    gap: 0.5rem;
    align-items: center;
  }
  .flow-step {
    padding: 0.65rem 0.75rem;
    border-radius: 0.55rem;
    background: rgba(255, 255, 255, 0.03);
    font-size: 0.78rem;
  }
  .flow-step p {
    margin: 0.25rem 0 0;
    opacity: 0.85;
    line-height: 1.4;
  }
  .flow-num {
    font-weight: 700;
    font-size: 0.8rem;
  }
  .flow-cyan {
    border-left: 3px solid #7dcfff;
  }
  .flow-cyan .flow-num {
    color: #7dcfff;
  }
  .flow-emerald {
    border-left: 3px solid #73dac6;
  }
  .flow-emerald .flow-num {
    color: #73dac6;
  }
  .flow-amber {
    border-left: 3px solid #e0af68;
  }
  .flow-amber .flow-num {
    color: #e0af68;
  }
  .flow-arrow {
    opacity: 0.5;
    font-size: 1rem;
    text-align: center;
  }
  .why-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }
  .why-list li {
    padding: 0.55rem 0.75rem;
    border-radius: 0.5rem;
    background: rgba(255, 255, 255, 0.03);
    font-size: 0.82rem;
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }
  .why-under {
    border-left: 3px solid #7dcfff;
  }
  .why-over {
    border-left: 3px solid #e0af68;
  }
  .why-ok {
    border-left: 3px solid #73dac6;
  }
  .why-head {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .why-detail {
    opacity: 0.88;
  }
  @media (max-width: 780px) {
    .flow-steps {
      grid-template-columns: 1fr;
    }
    .flow-arrow {
      display: none;
    }
  }
</style>
