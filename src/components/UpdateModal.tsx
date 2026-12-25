import { useCallback, useEffect, useId, useRef, useState } from 'react';
import {
  CheckCircle2,
  Download,
  ExternalLink,
  ShieldCheck,
  X,
  XCircle,
} from 'lucide-react';
import { interpolate, useI18n } from '../i18n';
import { bridge } from '../lib/bridge';
import { formatBytes } from '../lib/format';
import type { UpdateDownloadProgress, UpdateInfo } from '../types';
import { CustomProgress } from './CustomProgress';

interface UpdateModalProps {
  open: boolean;
  info: UpdateInfo | null;
  autoStart?: boolean;
  onAutoStartConsumed?: () => void;
  onClose: () => void;
}

export function UpdateModal({
  open,
  info,
  autoStart = false,
  onAutoStartConsumed,
  onClose,
}: UpdateModalProps) {
  const { t } = useI18n();
  const titleId = useId();
  const dialogRef = useRef<HTMLDialogElement | null>(null);
  const autoStartedRef = useRef(false);

  const [phase, setPhase] = useState<'idle' | 'working' | 'done' | 'error'>('idle');
  const [progress, setProgress] = useState<UpdateDownloadProgress | null>(null);
  const [message, setMessage] = useState<string>('');

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) {
      return;
    }
    if (open && info) {
      setPhase('idle');
      setProgress(null);
      setMessage('');
      if (!dialog.open && typeof dialog.showModal === 'function') {
        dialog.showModal();
      }
    } else {
      autoStartedRef.current = false;
      if (dialog.open) {
        dialog.close();
      }
    }
  }, [open, info]);

  useEffect(() => {
    if (!open) {
      return;
    }
    let unlisten: (() => void) | null = null;
    bridge
      .onUpdateProgress((payload) => {
        setProgress(payload);
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    return () => {
      unlisten?.();
    };
  }, [open]);

  const canDirectDownload = Boolean(info?.downloadUrl && info?.assetName);

  const handleInstall = useCallback(async () => {
    if (!info?.downloadUrl || !info?.assetName) {
      return;
    }
    setPhase('working');
    setProgress({
      downloadedBytes: 0,
      totalBytes: info.assetSize,
      percent: 0,
      stage: 'downloading',
    });
    setMessage('');
    try {
      const res = await bridge.downloadAndInstallUpdate(
        info.downloadUrl,
        info.assetName,
        info.expectedSha256,
      );
      setPhase('done');
      setMessage(res.message);
    } catch (err) {
      setPhase('error');
      const errMsg =
        err instanceof Error
          ? err.message
          : typeof err === 'object' && err && 'message' in err
            ? String((err as { message: unknown }).message)
            : String(err);
      setMessage(errMsg);
    }
  }, [info]);

  useEffect(() => {
    if (
      open &&
      info &&
      autoStart &&
      canDirectDownload &&
      phase === 'idle' &&
      !autoStartedRef.current
    ) {
      autoStartedRef.current = true;
      onAutoStartConsumed?.();
      void handleInstall();
    }
  }, [open, info, autoStart, canDirectDownload, phase, onAutoStartConsumed, handleInstall]);

  if (!open || !info) {
    return <dialog ref={dialogRef} className="modal" aria-labelledby={titleId} />;
  }

  const progressLabel =
    progress?.stage === 'verifying'
      ? t.updates.verifying
      : progress?.stage === 'launching'
        ? t.updates.launching
        : progress?.percent != null
          ? interpolate(t.updates.downloading, {
              percent: Math.round(progress.percent),
            })
          : interpolate(t.updates.downloadingIndeterminate, {
              bytes: formatBytes(progress?.downloadedBytes ?? 0),
            });

  return (
    <dialog
      ref={dialogRef}
      className="modal"
      aria-labelledby={titleId}
      onCancel={(e) => {
        if (phase === 'working') {
          e.preventDefault();
        }
      }}
      onClose={() => {
        if (phase !== 'working') {
          onClose();
        }
      }}
    >
      <div className="modal-header">
        <div>
          <h1 id={titleId} className="modal-title">
            {t.updates.title}
          </h1>
          <p className="modal-subtitle">{t.updates.subtitle}</p>
        </div>
        {phase !== 'working' && (
          <button
            type="button"
            className="btn btn-ghost btn-icon btn-sm"
            aria-label={t.updates.doneClose}
            onClick={onClose}
          >
            <X size={16} aria-hidden="true" />
          </button>
        )}
      </div>

      <div className="modal-body scroller">
        <div className="callout safe">
          <ShieldCheck size={16} aria-hidden="true" />
          <div>
            <div style={{ fontWeight: 700 }}>
              {interpolate(t.updates.versionTransition, {
                current: info.currentVersion,
                latest: info.latestVersion,
              })}
            </div>
            <div style={{ fontSize: 12, marginTop: 3 }}>{t.updates.inPlaceNote}</div>
            {info.assetName && (
              <div style={{ fontSize: 12, marginTop: 2 }}>
                {t.updates.assetLabel}: <span className="mono">{info.assetName}</span>
                {info.assetSize ? ` (${formatBytes(info.assetSize)})` : ''}
              </div>
            )}
            {info.expectedSha256 && (
              <div style={{ fontSize: 11.5, marginTop: 2 }}>{t.updates.shaVerified}</div>
            )}
          </div>
        </div>

        <div>
          <h2 className="inspector-section-title" style={{ marginBottom: 6 }}>
            {t.updates.releaseNotesLabel}
          </h2>
          <div className="release-notes">
            {info.releaseNotes.trim() || t.updates.noNotes}
          </div>
        </div>

        {phase === 'working' && (
          <div className="progress-block">
            <p className="option-title">{progressLabel}</p>
            <CustomProgress
              ariaLabel={progressLabel}
              value={progress?.percent != null ? Math.round(progress.percent) : undefined}
              max={100}
            />
          </div>
        )}

        {phase === 'done' && (
          <div className="callout safe">
            <CheckCircle2 size={16} aria-hidden="true" />
            <span>{message || t.updates.installStarted}</span>
          </div>
        )}

        {phase === 'error' && (
          <div className="callout danger" role="alert">
            <XCircle size={16} aria-hidden="true" />
            <span>{message}</span>
          </div>
        )}
      </div>

      <div className="modal-footer">
        <button
          type="button"
          className="btn"
          disabled={phase === 'working'}
          onClick={() => void bridge.openExternalUrl(info.releaseUrl)}
        >
          <ExternalLink size={14} aria-hidden="true" />
          <span>{t.updates.viewOnGithub}</span>
        </button>

        <button
          type="button"
          className="btn"
          autoFocus
          disabled={phase === 'working'}
          onClick={onClose}
        >
          {phase === 'done' ? t.updates.doneClose : t.updates.close}
        </button>

        {phase !== 'done' && canDirectDownload && (
          <button
            type="button"
            className="btn btn-primary"
            disabled={phase === 'working'}
            onClick={() => void handleInstall()}
          >
            <Download size={14} aria-hidden="true" />
            <span>{t.updates.downloadAndInstall}</span>
          </button>
        )}
      </div>
    </dialog>
  );
}
