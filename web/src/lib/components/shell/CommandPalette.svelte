<script lang="ts">
  import { Search, ArrowRight, Eye, RefreshCw, PanelLeft, Sun, Moon } from '@lucide/svelte';
  import type { WorkspaceTab } from './SidebarRail.svelte';

  export interface PaletteScheme {
    isin: string;
    name: string;
  }

  interface Props {
    open: boolean;
    schemes: PaletteScheme[];
    zenMode: boolean;
    theme?: 'dark' | 'light';
    onClose: () => void;
    onNavigate: (tab: WorkspaceTab) => void;
    onSyncNavs: () => void;
    onToggleZen: () => void;
    onToggleTheme?: () => void;
    onToggleSidebar: () => void;
  }

  interface PaletteItem {
    id: string;
    group: string;
    label: string;
    hint?: string;
    shortcut?: string;
    kind: 'nav' | 'action' | 'scheme';
    run: () => void;
  }

  let {
    open,
    schemes,
    zenMode,
    theme = 'dark',
    onClose,
    onNavigate,
    onSyncNavs,
    onToggleZen,
    onToggleTheme,
    onToggleSidebar
  }: Props = $props();

  let dialogEl = $state<HTMLDialogElement | null>(null);
  let inputEl = $state<HTMLInputElement | null>(null);
  let query = $state('');
  let activeIndex = $state(0);

  const allItems = $derived.by<PaletteItem[]>(() => {
    const base: PaletteItem[] = [
      { id: 'nav-overview', group: 'Navigate', label: 'Overview', shortcut: '1', kind: 'nav', run: () => onNavigate('overview') },
      { id: 'nav-tax', group: 'Navigate', label: 'Tax Lots (FIFO)', shortcut: '2', kind: 'nav', run: () => onNavigate('tax') },
      { id: 'nav-projections', group: 'Navigate', label: 'Projections', shortcut: '3', kind: 'nav', run: () => onNavigate('projections') },
      { id: 'nav-buckets', group: 'Navigate', label: 'Buckets & Schemes', shortcut: '4', kind: 'nav', run: () => onNavigate('buckets') },
      { id: 'nav-import', group: 'Navigate', label: 'Import CAS / CSV / NAV', shortcut: '5', kind: 'nav', run: () => onNavigate('import') },
      { id: 'act-sync', group: 'Actions', label: 'Sync AMFI NAVs', hint: 'Refresh latest prices', kind: 'action', run: () => onSyncNavs() },
      { id: 'act-zen', group: 'Actions', label: zenMode ? 'Disable Zen Blur' : 'Enable Zen Blur', shortcut: 'Z', kind: 'action', run: () => onToggleZen() },
      ...(onToggleTheme
        ? [{ id: 'act-theme', group: 'Actions', label: theme === 'dark' ? 'Switch to Light Mode' : 'Switch to Dark Mode', kind: 'action' as const, run: () => onToggleTheme() }]
        : []),
      { id: 'act-rail', group: 'Actions', label: 'Toggle Sidebar Rail', shortcut: '[', kind: 'action', run: () => onToggleSidebar() }
    ];
    for (const s of schemes) {
      base.push({
        id: `scheme-${s.isin}`,
        group: 'Schemes',
        label: s.name,
        hint: s.isin,
        kind: 'scheme',
        run: () => onNavigate('tax')
      });
    }
    return base;
  });

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return allItems;
    return allItems.filter(
      (item) =>
        item.label.toLowerCase().includes(q) ||
        (item.hint?.toLowerCase().includes(q) ?? false) ||
        item.group.toLowerCase().includes(q)
    );
  });

  $effect(() => {
    if (!dialogEl) return;
    if (open && !dialogEl.open) {
      query = '';
      activeIndex = 0;
      dialogEl.showModal();
      queueMicrotask(() => inputEl?.focus());
    } else if (!open && dialogEl.open) {
      dialogEl.close();
    }
  });

  $effect(() => {
    if (activeIndex >= filtered.length) activeIndex = Math.max(0, filtered.length - 1);
  });

  function runItem(item: PaletteItem) {
    onClose();
    item.run();
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (filtered.length > 0) activeIndex = (activeIndex + 1) % filtered.length;
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (filtered.length > 0) activeIndex = (activeIndex - 1 + filtered.length) % filtered.length;
    } else if (e.key === 'Enter' && filtered[activeIndex]) {
      e.preventDefault();
      runItem(filtered[activeIndex]);
    }
  }
</script>

<dialog
  bind:this={dialogEl}
  class="cmd-dialog"
  aria-label="Command palette"
  onclose={() => {
    if (open) onClose();
  }}
  onclick={(e) => {
    if (e.target === dialogEl) onClose();
  }}
>
  <div class="cmd-panel">
    <div class="cmd-search">
      <Search size={17} strokeWidth={1.75} aria-hidden="true" />
      <input
        bind:this={inputEl}
        type="text"
        bind:value={query}
        onkeydown={handleKeydown}
        placeholder="Jump to view, action, scheme, or ISIN…"
        aria-label="Search commands and schemes"
      />
      <kbd class="cmd-esc">Esc</kbd>
    </div>

    <div class="cmd-list" role="listbox" aria-label="Results">
      {#if filtered.length === 0}
        <p class="cmd-empty">No matching views, actions, or schemes.</p>
      {:else}
        {#each filtered as item, i (item.id)}
          <button
            type="button"
            class="cmd-item"
            class:selected={i === activeIndex}
            role="option"
            aria-selected={i === activeIndex}
            onpointerenter={() => (activeIndex = i)}
            onclick={() => runItem(item)}
          >
            <span class="cmd-icon" aria-hidden="true">
              {#if item.id === 'act-sync'}
                <RefreshCw size={15} strokeWidth={1.75} />
              {:else if item.id === 'act-zen'}
                <Eye size={15} strokeWidth={1.75} />
              {:else if item.id === 'act-theme'}
                {#if theme === 'dark'}
                  <Sun size={15} strokeWidth={1.75} />
                {:else}
                  <Moon size={15} strokeWidth={1.75} />
                {/if}
              {:else if item.id === 'act-rail'}
                <PanelLeft size={15} strokeWidth={1.75} />
              {:else}
                <ArrowRight size={15} strokeWidth={1.75} />
              {/if}
            </span>
            <span class="cmd-label">{item.label}</span>
            {#if item.hint}
              <span class="cmd-hint mono">{item.hint}</span>
            {/if}
            <span class="cmd-group">{item.group}</span>
            {#if item.shortcut}
              <kbd class="cmd-kbd">{item.shortcut}</kbd>
            {/if}
          </button>
        {/each}
      {/if}
    </div>
  </div>
</dialog>

<style>
  .cmd-dialog {
    padding: 0;
    border: none;
    background: transparent;
    color: var(--ink-primary);
    width: min(600px, calc(100vw - 2rem));
    max-width: 100%;
    margin: 12vh auto auto;
    overflow: visible;
  }

  .cmd-dialog::backdrop {
    background: oklch(4% 0.01 260 / 0.65);
    backdrop-filter: blur(4px);
  }

  .cmd-panel {
    background: var(--bg-modal);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-overlay);
    overflow: hidden;
    transition: opacity var(--dur-micro) var(--ease-snappy), transform var(--dur-micro) var(--ease-snappy);
  }

  @starting-style {
    .cmd-dialog[open] .cmd-panel {
      opacity: 0;
      transform: translateY(-6px) scale(0.985);
    }
  }

  .cmd-search {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    padding: 0.85rem 1rem;
    border-bottom: 1px solid var(--border-hair);
    color: var(--ink-muted);
  }

  .cmd-search input {
    flex: 1;
    min-width: 0;
    background: transparent;
    border: none;
    color: var(--ink-primary);
    font-size: 0.98rem;
    outline: none;
  }

  .cmd-search input::placeholder {
    color: var(--ink-muted);
  }

  .cmd-esc,
  .cmd-kbd {
    font-family: var(--font-mono);
    font-size: 0.75rem;
    color: var(--ink-muted);
    background: var(--bg-elevated);
    border: 1px solid var(--border-hair);
    border-radius: var(--radius-xs);
    padding: 0.08rem 0.4rem;
    line-height: 1.3;
  }

  .cmd-list {
    max-height: 360px;
    overflow-y: auto;
    padding: 0.4rem;
    display: flex;
    flex-direction: column;
    gap: 0.12rem;
  }

  .cmd-empty {
    padding: 1.5rem 1rem;
    text-align: center;
    color: var(--ink-muted);
    font-size: 0.9rem;
  }

  .cmd-item {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    width: 100%;
    padding: 0.58rem 0.75rem;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--ink-secondary);
    font-size: 0.9rem;
    text-align: left;
  }

  .cmd-item.selected {
    background: var(--state-action-soft);
    border-color: color-mix(in oklch, var(--state-action) 28%, transparent);
    color: var(--ink-primary);
  }

  .cmd-icon {
    display: grid;
    place-items: center;
    color: var(--ink-muted);
    flex-shrink: 0;
  }

  .cmd-item.selected .cmd-icon {
    color: var(--state-action);
  }

  .cmd-label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cmd-hint {
    font-size: 0.78rem;
    color: var(--ink-dim);
    margin-right: 0.35rem;
  }

  .cmd-group {
    font-size: 0.75rem;
    color: var(--ink-dim);
  }
</style>
