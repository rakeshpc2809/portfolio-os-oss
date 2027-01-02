<script lang="ts">
  import { X } from '@lucide/svelte';
  import { toasts } from '../../state/toast.svelte';
</script>

{#if toasts.items.length > 0}
  <div class="toast-viewport" aria-live="polite" aria-relevant="additions">
    {#each toasts.items as t (t.id)}
      <div
        class="toast toast-{t.tone}"
        role={t.tone === 'error' ? 'alert' : 'status'}
      >
        <span class="toast-msg">{t.message}</span>
        {#if t.actionLabel && t.onAction}
          <button
            type="button"
            class="toast-action"
            onclick={() => {
              const fn = t.onAction;
              toasts.dismiss(t.id);
              void fn?.();
            }}
          >
            {t.actionLabel}
          </button>
        {/if}
        <button
          type="button"
          class="toast-close"
          aria-label="Dismiss notification"
          onclick={() => toasts.dismiss(t.id)}
        >
          <X size={14} strokeWidth={2} aria-hidden="true" />
        </button>
      </div>
    {/each}
  </div>
{/if}

<style>
  .toast-viewport {
    position: fixed;
    right: 1.25rem;
    bottom: 1.25rem;
    z-index: var(--z-toast);
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    width: min(420px, calc(100vw - 2.5rem));
    pointer-events: none;
  }

  .toast {
    pointer-events: auto;
    display: flex;
    align-items: center;
    gap: 0.65rem;
    padding: 0.72rem 0.9rem;
    border-radius: var(--radius-md);
    background: var(--bg-modal);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-overlay);
    font-size: 0.88rem;
    color: var(--ink-primary);
    transition: opacity var(--dur-short) var(--ease-snappy), transform var(--dur-short) var(--ease-snappy);
  }

  @starting-style {
    .toast {
      opacity: 0;
      transform: translateY(8px);
    }
  }

  .toast-ok {
    border-left: 3px solid var(--state-ok);
  }
  .toast-info {
    border-left: 3px solid var(--state-action);
  }
  .toast-warn {
    border-left: 3px solid var(--state-warn);
  }
  .toast-error {
    border-left: 3px solid var(--state-danger);
  }

  .toast-msg {
    flex: 1;
    min-width: 0;
    line-height: 1.4;
  }

  .toast-action {
    border: 1px solid color-mix(in oklch, var(--state-action) 42%, transparent);
    background: var(--state-action-soft);
    color: var(--state-action);
    border-radius: var(--radius-xs);
    padding: 0.25rem 0.55rem;
    font-size: 0.8rem;
    font-weight: 600;
    flex-shrink: 0;
  }

  .toast-close {
    border: none;
    background: transparent;
    color: var(--ink-muted);
    padding: 0.2rem;
    border-radius: var(--radius-xs);
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }

  @media (hover: hover) {
    .toast-close:hover {
      color: var(--ink-primary);
      background: var(--bg-elevated);
    }
  }
</style>
