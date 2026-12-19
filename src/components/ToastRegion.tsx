import { useEffect, useRef } from 'react';
import { AlertCircle, CheckCircle2, Info, X } from 'lucide-react';
import { useI18n } from '../i18n';

export type ToastTone = 'info' | 'success' | 'warning' | 'error';

export interface ToastMessage {
  id: string;
  text: string;
  tone: ToastTone;
}

function ToastCard({
  toast,
  onDismiss,
}: {
  toast: ToastMessage;
  onDismiss: (id: string) => void;
}) {
  const { t } = useI18n();
  const ref = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const el = ref.current;
    if (!el) {
      return;
    }
    el.setAttribute('popover', 'manual');
    if (typeof el.showPopover === 'function') {
      try {
        el.showPopover();
      } catch {
        // Fallback when already open or unsupported in jsdom.
      }
    }
    const doc = document as Document & {
      ariaNotify?: (message: string, options?: { priority?: string }) => void;
    };
    if (typeof doc.ariaNotify === 'function') {
      doc.ariaNotify(toast.text, {
        priority: toast.tone === 'error' ? 'high' : 'normal',
      });
    }
  }, [toast.text, toast.tone]);

  const icon =
    toast.tone === 'success' ? (
      <CheckCircle2 size={16} aria-hidden="true" style={{ color: 'var(--safe)' }} />
    ) : toast.tone === 'error' ? (
      <AlertCircle size={16} aria-hidden="true" style={{ color: 'var(--danger)' }} />
    ) : toast.tone === 'warning' ? (
      <AlertCircle size={16} aria-hidden="true" style={{ color: 'var(--caution)' }} />
    ) : (
      <Info size={16} aria-hidden="true" style={{ color: 'var(--accent)' }} />
    );

  return (
    <div
      ref={ref}
      id={`toast-${toast.id}`}
      className={`toast-card tone-${toast.tone}`}
    >
      {icon}
      <span className="toast-text">{toast.text}</span>
      <button
        type="button"
        className="toast-close"
        aria-label={t.toast.close}
        onClick={() => onDismiss(toast.id)}
      >
        <X size={14} aria-hidden="true" />
      </button>
    </div>
  );
}

export function ToastRegion({
  toasts,
  onDismiss,
  announcement,
}: {
  toasts: ToastMessage[];
  onDismiss: (id: string) => void;
  announcement: string;
}) {
  const { t } = useI18n();

  return (
    <>
      <div className="visually-hidden" aria-live="polite" aria-atomic="true">
        {announcement}
      </div>
      <div
        role="region"
        aria-label={t.toast.regionLabel}
        className="toast-region"
      >
        {toasts.map((toast) => (
          <ToastCard key={toast.id} toast={toast} onDismiss={onDismiss} />
        ))}
      </div>
    </>
  );
}
