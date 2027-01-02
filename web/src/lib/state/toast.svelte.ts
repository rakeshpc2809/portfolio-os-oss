export type ToastTone = 'ok' | 'info' | 'warn' | 'error';

export interface ToastItem {
  id: string;
  message: string;
  tone: ToastTone;
  actionLabel?: string;
  onAction?: () => void | Promise<void>;
}

const DEFAULT_DISMISS_MS = 5200;

class ToastStore {
  items = $state<ToastItem[]>([]);
  private timers = new Map<string, ReturnType<typeof setTimeout>>();

  push(
    message: string,
    tone: ToastTone = 'info',
    opts?: { durationMs?: number; actionLabel?: string; onAction?: () => void | Promise<void> }
  ): string {
    const id = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`;
    const item: ToastItem = {
      id,
      message,
      tone,
      actionLabel: opts?.actionLabel,
      onAction: opts?.onAction
    };
    this.items = [...this.items.slice(-3), item];

    const ms = opts?.durationMs ?? (opts?.onAction ? 9000 : DEFAULT_DISMISS_MS);
    if (ms > 0) {
      const timer = setTimeout(() => this.dismiss(id), ms);
      this.timers.set(id, timer);
    }
    return id;
  }

  dismiss(id: string) {
    const timer = this.timers.get(id);
    if (timer) {
      clearTimeout(timer);
      this.timers.delete(id);
    }
    this.items = this.items.filter((t) => t.id !== id);
  }
}

export const toasts = new ToastStore();
