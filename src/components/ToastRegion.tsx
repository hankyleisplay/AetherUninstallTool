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

  useEffect(() => {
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
    <div id={`toast-${toast.id}`} className={`toast-card tone-${toast.tone}`}>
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
  const regionRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const el = regionRef.current;
    if (!el) {
      return;
    }
    if (toasts.length > 0) {
      if (typeof el.showPopover === 'function') {
        try {
          if (!el.matches(':popover-open')) {
            el.showPopover();
          }
        } catch {
          // Ignore when unsupported (e.g. jsdom).
        }
      }
    } else if (typeof el.hidePopover === 'function') {
      try {
        if (el.matches(':popover-open')) {
          el.hidePopover();
        }
      } catch {
        // Ignore when unsupported.
      }
    }
  }, [toasts.length]);

  return (
    <>
      <div className="visually-hidden" aria-live="polite" aria-atomic="true">
        {announcement}
      </div>
      <div
        ref={regionRef}
        role="region"
        aria-label={t.toast.regionLabel}
        className={`toast-region${toasts.length > 0 ? ' has-toasts' : ''}`}
        {...({ popover: 'manual' } as Record<string, string>)}
      >
        {toasts.map((toast) => (
          <ToastCard key={toast.id} toast={toast} onDismiss={onDismiss} />
        ))}
      </div>
    </>
  );
}
