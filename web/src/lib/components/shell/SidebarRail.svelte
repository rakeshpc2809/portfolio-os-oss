<script lang="ts">
  import {
    LayoutDashboard,
    ReceiptText,
    TrendingUp,
    Layers,
    Download,
    PanelLeftClose,
    PanelLeftOpen
  } from '@lucide/svelte';
  import type { NavCacheStatus } from '../../desktop-api';

  export type WorkspaceTab = 'overview' | 'tax' | 'projections' | 'buckets' | 'import';

  interface Props {
    activeTab: WorkspaceTab;
    collapsed: boolean;
    unmappedCount: number;
    navStatus: NavCacheStatus | null;
    isDesktop: boolean;
    onNavigate: (tab: WorkspaceTab) => void;
    onToggleCollapse: () => void;
  }

  let {
    activeTab,
    collapsed,
    unmappedCount,
    navStatus,
    isDesktop,
    onNavigate,
    onToggleCollapse
  }: Props = $props();

  const NAV_ITEMS: Array<{
    id: WorkspaceTab;
    label: string;
    shortcut: string;
    icon: typeof LayoutDashboard;
  }> = [
    { id: 'overview', label: 'Overview', shortcut: '1', icon: LayoutDashboard },
    { id: 'tax', label: 'Tax Lots', shortcut: '2', icon: ReceiptText },
    { id: 'projections', label: 'Projections', shortcut: '3', icon: TrendingUp },
    { id: 'buckets', label: 'Buckets', shortcut: '4', icon: Layers },
    { id: 'import', label: 'Import', shortcut: '5', icon: Download }
  ];
</script>

<aside class="rail" class:rail-collapsed={collapsed} aria-label="Workspace Navigation">
  <div class="rail-brand">
    <div class="brand-mark" aria-hidden="true">PO</div>
    {#if !collapsed}
      <div class="brand-copy">
        <span class="brand-title">Portfolio OS</span>
        <span class="brand-sub">{isDesktop ? 'Local Desktop' : 'Local Browser'}</span>
      </div>
    {/if}
    <button
      type="button"
      class="collapse-btn"
      title={collapsed ? 'Expand sidebar ([)' : 'Collapse sidebar ([)'}
      aria-label={collapsed ? 'Expand sidebar' : 'Collapse sidebar'}
      onclick={onToggleCollapse}
    >
      {#if collapsed}
        <PanelLeftOpen size={16} strokeWidth={1.75} aria-hidden="true" />
      {:else}
        <PanelLeftClose size={16} strokeWidth={1.75} aria-hidden="true" />
      {/if}
    </button>
  </div>

  <nav class="rail-nav" aria-label="Views">
    {#each NAV_ITEMS as item (item.id)}
      {@const Icon = item.icon}
      {@const isActive = activeTab === item.id}
      <button
        type="button"
        id={`tab-${item.id}`}
        class="rail-item"
        class:active={isActive}
        aria-current={isActive ? 'page' : undefined}
        title={collapsed ? `${item.label} (${item.shortcut})` : undefined}
        onclick={() => onNavigate(item.id)}
      >
        <span class="rail-icon" aria-hidden="true">
          <Icon size={18} strokeWidth={isActive ? 2.1 : 1.75} />
        </span>
        {#if !collapsed}
          <span class="rail-label">{item.label}</span>
          {#if item.id === 'buckets' && unmappedCount > 0}
            <span class="rail-badge tnum" title={`${unmappedCount} unmapped ISIN(s)`}>
              {unmappedCount}
            </span>
          {:else}
            <kbd class="rail-kbd">{item.shortcut}</kbd>
          {/if}
        {:else if item.id === 'buckets' && unmappedCount > 0}
          <span class="rail-dot-warn" aria-label={`${unmappedCount} unmapped`}></span>
        {/if}
      </button>
    {/each}
  </nav>

  <div class="rail-footer">
    {#if !collapsed}
      <div class="foot-row">
        <span class="foot-label">NAV</span>
        <span class="foot-val mono" class:stale={navStatus?.stale}>
          {navStatus?.latest_nav_date ?? 'Empty'}
        </span>
      </div>
      {#if navStatus && navStatus.cached_count > 0}
        <div class="foot-row">
          <span class="foot-label">Schemes</span>
          <span class="foot-val tnum">{navStatus.cached_count.toLocaleString('en-IN')}</span>
        </div>
      {/if}
      <div class="foot-status">
        <span class="status-dot" aria-hidden="true"></span>
        <span>Local SQLite · Offline</span>
      </div>
    {:else}
      <div
        class="foot-status-mini"
        title={navStatus?.latest_nav_date
          ? `NAV: ${navStatus.latest_nav_date} (${navStatus.cached_count} schemes)`
          : 'Local SQLite · Offline'}
      >
        <span class="status-dot" aria-hidden="true"></span>
      </div>
    {/if}
  </div>
</aside>

<style>
  .rail {
    background: var(--bg-void);
    border-right: 1px solid var(--border-hair);
    display: flex;
    flex-direction: column;
    padding: 0.75rem 0.65rem;
    gap: 1rem;
    min-height: 0;
    overflow: hidden;
    user-select: none;
  }

  .rail-brand {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0.2rem 0.25rem 0.65rem;
    border-bottom: 1px solid var(--border-hair);
    min-height: 44px;
  }

  .rail-collapsed .rail-brand {
    flex-direction: column;
    gap: 0.45rem;
    padding-bottom: 0.55rem;
  }

  .brand-mark {
    width: 30px;
    height: 30px;
    border-radius: var(--radius-sm);
    background: linear-gradient(145deg, var(--state-action-soft), var(--bg-elevated));
    border: 1px solid color-mix(in oklch, var(--state-action) 38%, transparent);
    color: var(--state-action);
    font-family: var(--font-mono);
    font-size: 0.78rem;
    font-weight: 700;
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }

  .brand-copy {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }

  .brand-title {
    font-size: 0.94rem;
    font-weight: 650;
    color: var(--ink-primary);
    letter-spacing: -0.02em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .brand-sub {
    font-size: 0.75rem;
    color: var(--ink-muted);
    white-space: nowrap;
  }

  .collapse-btn {
    border: 1px solid transparent;
    background: transparent;
    color: var(--ink-muted);
    width: 28px;
    height: 28px;
    border-radius: var(--radius-xs);
    display: grid;
    place-items: center;
    flex-shrink: 0;
    padding: 0;
  }

  @media (hover: hover) {
    .collapse-btn:hover {
      background: var(--bg-elevated);
      color: var(--ink-primary);
    }
  }

  .rail-nav {
    display: flex;
    flex-direction: column;
    gap: 0.22rem;
    flex: 1;
  }

  .rail-item {
    position: relative;
    display: flex;
    align-items: center;
    gap: 0.65rem;
    width: 100%;
    padding: 0.56rem 0.65rem;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--ink-secondary);
    font-size: 0.9rem;
    font-weight: 500;
    text-align: left;
  }

  .rail-collapsed .rail-item {
    justify-content: center;
    padding: 0.58rem 0;
  }

  @media (hover: hover) {
    .rail-item:hover:not(.active) {
      background: var(--bg-surface);
      color: var(--ink-primary);
    }
  }

  .rail-item.active {
    background: var(--state-action-soft);
    border-color: color-mix(in oklch, var(--state-action) 30%, transparent);
    color: var(--ink-primary);
    font-weight: 600;
  }

  .rail-item.active .rail-icon {
    color: var(--state-action);
  }

  .rail-icon {
    display: grid;
    place-items: center;
    flex-shrink: 0;
    color: var(--ink-muted);
  }

  .rail-label {
    flex: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .rail-kbd {
    font-family: var(--font-mono);
    font-size: 0.75rem;
    color: var(--ink-dim);
    background: var(--bg-surface);
    border: 1px solid var(--border-hair);
    border-radius: var(--radius-xs);
    padding: 0.04rem 0.34rem;
    line-height: 1.3;
  }

  .rail-item.active .rail-kbd {
    color: var(--state-action);
    border-color: color-mix(in oklch, var(--state-action) 25%, transparent);
    background: transparent;
  }

  .rail-badge {
    font-size: 0.75rem;
    font-weight: 700;
    color: var(--bg-canvas);
    background: var(--state-warn);
    border-radius: var(--radius-xs);
    padding: 0.04rem 0.38rem;
  }

  .rail-dot-warn {
    position: absolute;
    top: 7px;
    right: 9px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--state-warn);
  }

  .rail-footer {
    border-top: 1px solid var(--border-hair);
    padding: 0.75rem 0.4rem 0.15rem;
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    font-size: 0.78rem;
  }

  .foot-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.4rem;
  }

  .foot-label {
    color: var(--ink-muted);
  }

  .foot-val {
    color: var(--ink-secondary);
    font-size: 0.78rem;
  }

  .foot-val.stale {
    color: var(--state-warn);
  }

  .foot-status {
    margin-top: 0.2rem;
    display: flex;
    align-items: center;
    gap: 0.42rem;
    color: var(--ink-muted);
    font-size: 0.76rem;
  }

  .foot-status-mini {
    display: grid;
    place-items: center;
    padding: 0.25rem 0;
  }

  .status-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--state-ok);
    flex-shrink: 0;
  }

  @media (max-width: 759px) {
    .rail {
      flex-direction: row;
      align-items: center;
      border-right: none;
      border-bottom: 1px solid var(--border-hair);
      padding: 0.45rem 0.65rem;
      gap: 0.5rem;
    }

    .rail-brand,
    .rail-footer {
      display: none;
    }

    .rail-nav {
      flex-direction: row;
      justify-content: space-between;
      gap: 0.2rem;
    }

    .rail-item {
      justify-content: center;
      padding: 0.48rem 0.4rem;
      font-size: 0.78rem;
    }

    .rail-label,
    .rail-kbd {
      display: none;
    }
  }
</style>
