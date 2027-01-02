<script lang="ts">
  import {
    clearAllTransactions,
    commitCsvImport,
    commitParsedTransactions,
    exportLedgerBackup,
    ingestAmfiNavTxt,
    isDesktopApp,
    parseCasPdf,
    previewCsvImport,
    restoreLedgerBackup,
    undoImportBatch,
    type CsvImportPreview,
    type NavCacheStatus,
    type ParsedCasText
  } from '../../desktop-api';
  import { mergeParsedCasResults } from '../../state/portfolio-helpers';
  import { toasts } from '../../state/toast.svelte';

  interface Props {
    syncingNavs: boolean;
    onLedgerChanged: (statusMsg: string, navStatus?: NavCacheStatus) => Promise<void>;
    onDiscoveredSchemes: (schemes: Array<{ isin: string; name: string }>) => void;
    onError: (err: unknown) => void;
  }

  let { syncingNavs, onLedgerChanged, onDiscoveredSchemes, onError }: Props = $props();

  let csvText = $state('');
  let csvPreview = $state<CsvImportPreview | null>(null);
  let lastBatchId = $state<string | null>(null);
  let casFiles = $state<File[]>([]);
  let casPassword = $state('');
  let casParsing = $state(false);
  let casCommitting = $state(false);
  let casResult = $state<ParsedCasText | null>(null);
  let manualNavText = $state('');
  let importingNav = $state(false);
  let exportingBackup = $state(false);
  let restoringBackup = $state(false);
  let clearDialogEl = $state<HTMLDialogElement | null>(null);

  async function handleExportBackup() {
    exportingBackup = true;
    try {
      const bytes = await exportLedgerBackup();
      const copy = new Uint8Array(bytes.byteLength);
      copy.set(bytes);
      const blob = new Blob([copy], { type: 'application/vnd.sqlite3' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      const stamp = new Date().toISOString().slice(0, 10).replace(/-/g, '');
      a.href = url;
      a.download = `tax_ledger_backup_${stamp}.db`;
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
      toasts.push('SQLite ledger backup downloaded.', 'ok');
    } catch (err) {
      onError(err);
    } finally {
      exportingBackup = false;
    }
  }

  async function handleRestoreBackup(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    restoringBackup = true;
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      const count = await restoreLedgerBackup(bytes);
      toasts.push(`Restored backup (${count} transactions).`, 'ok');
      await onLedgerChanged(`Restored SQLite backup (${count} transactions loaded).`);
    } catch (err) {
      onError(err);
    } finally {
      restoringBackup = false;
      input.value = '';
    }
  }

  async function handleParseCasPdf() {
    if (casFiles.length === 0) {
      onError(new Error('Please select one or more CAS PDF files first.'));
      return;
    }
    casParsing = true;
    casResult = null;
    try {
      const parsedList: ParsedCasText[] = [];
      for (const file of casFiles) {
        const bytes = new Uint8Array(await file.arrayBuffer());
        parsedList.push(await parseCasPdf(bytes, casPassword));
      }
      casResult = mergeParsedCasResults(parsedList);
      onDiscoveredSchemes(
        casResult.schemes.map((s) => ({ isin: s.isin, name: s.scheme_name || s.isin }))
      );
      toasts.push(
        `Parsed ${casFiles.length} PDF${casFiles.length === 1 ? '' : 's'}: ${casResult.transactions.length} transactions ready.`,
        'info'
      );
    } catch (err) {
      onError(err);
    } finally {
      casPassword = '';
      casParsing = false;
    }
  }

  async function handleCommitCasTransactions() {
    if (!casResult || casResult.transactions.length === 0) return;
    casCommitting = true;
    try {
      const res = await commitParsedTransactions(casResult.transactions, 'cas_pdf');
      const baseMsg =
        res.inserted_count > 0
          ? `Merged ${res.inserted_count} new CAS transactions (${res.skipped_duplicates} overlapping duplicates skipped).`
          : `All ${res.skipped_duplicates} CAS transactions were already in your ledger (0 new rows added).`;
      if (res.inserted_count > 0) {
        lastBatchId = res.batch_id;
        casResult = null;
        toasts.push(`Merged ${res.inserted_count} CAS transactions.`, 'ok', {
          actionLabel: 'Undo',
          onAction: () => handleUndoLastImport()
        });
      }
      try {
        await onLedgerChanged(baseMsg);
      } catch (fifoErr) {
        const msg = fifoErr instanceof Error ? fifoErr.message : String(fifoErr);
        if (msg.toLowerCase().includes('sell exceeds holdings')) {
          toasts.push('Some sells are waiting on older purchases — upload your earlier CAS PDF.', 'warn');
        } else {
          throw fifoErr;
        }
      }
    } catch (err) {
      onError(err);
    } finally {
      casCommitting = false;
    }
  }

  async function handlePreviewCsv() {
    try {
      csvPreview = await previewCsvImport(csvText);
    } catch (err) {
      onError(err);
    }
  }

  async function handleCommitCsv() {
    try {
      const res = await commitCsvImport(csvText, 'generic_csv');
      if (res.inserted_count > 0) {
        lastBatchId = res.batch_id;
        csvPreview = null;
        toasts.push(`Imported ${res.inserted_count} transactions.`, 'ok', {
          actionLabel: 'Undo',
          onAction: () => handleUndoLastImport()
        });
        await onLedgerChanged(
          `Imported ${res.inserted_count} new transactions (${res.skipped_duplicates} duplicates skipped).`
        );
      } else {
        toasts.push(`No new rows (${res.skipped_duplicates} duplicates skipped).`, 'info');
      }
    } catch (err) {
      onError(err);
    }
  }

  async function handleUndoLastImport() {
    if (!lastBatchId) return;
    try {
      const res = await undoImportBatch(lastBatchId);
      lastBatchId = null;
      toasts.push(`Undid import (${res.deleted_transactions} transactions removed).`, 'info');
      await onLedgerChanged(`Undid import batch (${res.deleted_transactions} transactions removed).`);
    } catch (err) {
      onError(err);
    }
  }

  async function handleManualNavImport() {
    if (!manualNavText.trim()) return;
    importingNav = true;
    try {
      const status = await ingestAmfiNavTxt(manualNavText);
      manualNavText = '';
      toasts.push(`Imported ${status.cached_count} AMFI NAV entries.`, 'ok');
      await onLedgerChanged(
        `Imported ${status.cached_count} AMFI NAV entries (latest: ${status.latest_nav_date ?? 'unknown'}).`,
        status
      );
    } catch (err) {
      onError(err);
    } finally {
      importingNav = false;
    }
  }

  async function handleConfirmClearAll() {
    try {
      const deleted = await clearAllTransactions();
      clearDialogEl?.close();
      lastBatchId = null;
      casResult = null;
      csvPreview = null;
      onDiscoveredSchemes([]);
      toasts.push(`Cleared ${deleted} transactions.`, 'warn');
      await onLedgerChanged(
        `Cleared ${deleted} transactions. Your buckets, scheme mappings, and NAV cache were kept intact.`
      );
    } catch (err) {
      clearDialogEl?.close();
      onError(err);
    }
  }
</script>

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
      onclick={() => void handleParseCasPdf()}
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
          onclick={() => void handleCommitCasTransactions()}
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
    <button type="button" class="btn-secondary" onclick={() => void handlePreviewCsv()}>
      Preview Diff
    </button>
    {#if csvPreview && csvPreview.new_rows.length > 0}
      <button type="button" class="btn-primary" onclick={() => void handleCommitCsv()}>
        Commit {csvPreview.new_rows.length} New Rows
      </button>
    {/if}
    {#if lastBatchId}
      <button type="button" class="btn-secondary" onclick={() => void handleUndoLastImport()}>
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
      disabled={!manualNavText.trim() || syncingNavs || importingNav}
      onclick={() => void handleManualNavImport()}
    >
      {importingNav ? 'Importing...' : 'Import NAV Text'}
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
    <button type="button" class="btn-danger" onclick={() => clearDialogEl?.showModal()}>
      Clear Transactions
    </button>
  </div>
</div>

<div class="card">
  <div class="card-head-row">
    <div>
      <h3>Backup &amp; Restore Ledger</h3>
      <p class="subtitle">
        Export an atomic SQLite snapshot of your policy, transactions, and NAV cache, or restore from a previous <code>.db</code> backup.
      </p>
    </div>
    <div style="display:flex; gap:0.5rem; flex-wrap:wrap;">
      <button
        type="button"
        class="btn-secondary"
        disabled={exportingBackup}
        onclick={() => void handleExportBackup()}
      >
        {exportingBackup ? 'Backing up…' : 'Export Backup (.db)'}
      </button>
      <label class="btn-secondary" style="cursor:pointer; display:inline-flex; align-items:center;">
        {restoringBackup ? 'Restoring…' : 'Restore Backup (.db)'}
        <input
          type="file"
          accept=".db,.sqlite,.sqlite3"
          hidden
          disabled={restoringBackup}
          onchange={(e) => void handleRestoreBackup(e)}
        />
      </label>
    </div>
  </div>
</div>

<dialog
  bind:this={clearDialogEl}
  class="confirm-dialog"
  aria-label="Confirm clear all transactions"
  onclick={(e) => {
    if (e.target === clearDialogEl) clearDialogEl?.close();
  }}
>
  <div class="confirm-panel">
    <h3>Delete all imported transactions?</h3>
    <p>
      This removes every transaction from your local SQLite ledger. Your buckets, scheme mappings,
      and AMFI NAV cache will remain intact.
    </p>
    <div class="confirm-actions">
      <button type="button" class="btn-secondary" onclick={() => clearDialogEl?.close()}>
        Cancel
      </button>
      <button type="button" class="btn-danger" onclick={() => void handleConfirmClearAll()}>
        Delete All Transactions
      </button>
    </div>
  </div>
</dialog>

<style>
  .confirm-dialog {
    padding: 0;
    border: none;
    background: transparent;
    color: var(--ink-primary);
    width: min(440px, calc(100vw - 2rem));
  }

  .confirm-dialog::backdrop {
    background: oklch(4% 0.01 260 / 0.65);
    backdrop-filter: blur(4px);
  }

  .confirm-panel {
    background: var(--bg-modal);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-overlay);
    padding: 1.25rem;
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
    transition: opacity var(--dur-micro) var(--ease-snappy), transform var(--dur-micro) var(--ease-snappy);
  }

  @starting-style {
    .confirm-dialog[open] .confirm-panel {
      opacity: 0;
      transform: scale(0.97);
    }
  }

  .confirm-panel h3 {
    margin: 0;
    font-size: 1.05rem;
  }

  .confirm-panel p {
    margin: 0;
    font-size: 0.88rem;
    color: var(--ink-secondary);
    line-height: 1.45;
  }

  .confirm-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 0.25rem;
  }
</style>
