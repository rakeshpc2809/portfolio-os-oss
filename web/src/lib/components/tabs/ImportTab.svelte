<script lang="ts">
  import { isDesktopApp, type CsvImportPreview, type ParsedCasText } from '../../desktop-api';

  interface Props {
    csvText: string;
    csvPreview: CsvImportPreview | null;
    lastBatchId: string | null;
    casFiles: File[];
    casPassword: string;
    casParsing: boolean;
    casCommitting: boolean;
    casResult: ParsedCasText | null;
    syncingNavs: boolean;
    manualNavText: string;
    confirmClearLedger: boolean;
    onCasFilesChange: (files: File[]) => void;
    onCasPasswordChange: (pw: string) => void;
    onParseCasPdf: () => void;
    onCommitCasTransactions: () => void;
    onCsvTextChange: (text: string) => void;
    onPreviewCsv: () => void;
    onCommitCsv: () => void;
    onUndoLastImport: () => void;
    onManualNavTextChange: (text: string) => void;
    onManualNavImport: () => void;
    onSetConfirmClear: (val: boolean) => void;
    onClearAllTransactions: () => void;
  }

  let {
    csvText,
    csvPreview,
    lastBatchId,
    casFiles,
    casPassword,
    casParsing,
    casCommitting,
    casResult,
    syncingNavs,
    manualNavText,
    confirmClearLedger,
    onCasFilesChange,
    onCasPasswordChange,
    onParseCasPdf,
    onCommitCasTransactions,
    onCsvTextChange,
    onPreviewCsv,
    onCommitCsv,
    onUndoLastImport,
    onManualNavTextChange,
    onManualNavImport,
    onSetConfirmClear,
    onClearAllTransactions
  }: Props = $props();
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
        onCasFilesChange(input.files ? Array.from(input.files) : []);
      }}
    />
    <input
      type="password"
      value={casPassword}
      oninput={(e) => onCasPasswordChange((e.currentTarget as HTMLInputElement).value)}
      placeholder="PDF password (e.g. PAN)"
      aria-label="CAS PDF password"
    />
    <button
      type="button"
      class="btn-primary"
      disabled={casFiles.length === 0 || casParsing}
      onclick={onParseCasPdf}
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
          onclick={onCommitCasTransactions}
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
    value={csvText}
    oninput={(e) => onCsvTextChange((e.currentTarget as HTMLTextAreaElement).value)}
    placeholder="folio,isin,date,type,units,amount"
    aria-label="Paste broker CSV"
  ></textarea>
  <div class="chips">
    <button type="button" class="btn-secondary" onclick={onPreviewCsv}>Preview Diff</button>
    {#if csvPreview && csvPreview.new_rows.length > 0}
      <button type="button" class="btn-primary" onclick={onCommitCsv}>
        Commit {csvPreview.new_rows.length} New Rows
      </button>
    {/if}
    {#if lastBatchId}
      <button type="button" class="btn-secondary" onclick={onUndoLastImport}>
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
    value={manualNavText}
    oninput={(e) => onManualNavTextChange((e.currentTarget as HTMLTextAreaElement).value)}
    placeholder="Paste NAVAll.txt contents..."
    aria-label="Paste AMFI NAVAll.txt"
  ></textarea>
  <div class="chips">
    <button
      type="button"
      class="btn-secondary"
      disabled={!manualNavText.trim() || syncingNavs}
      onclick={onManualNavImport}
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
      <button type="button" class="btn-danger" onclick={() => onSetConfirmClear(true)}>
        Clear Transactions
      </button>
    {:else}
      <button type="button" class="btn-danger" onclick={onClearAllTransactions}>
        Confirm: Delete All Transactions
      </button>
      <button type="button" class="btn-secondary" onclick={() => onSetConfirmClear(false)}>
        Cancel
      </button>
    {/if}
  </div>
</div>
