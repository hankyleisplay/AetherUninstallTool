import { useEffect, useId, useRef, useState } from 'react';
import { CheckCircle2, Info, X, XCircle } from 'lucide-react';
import { interpolate, useI18n } from '../i18n';
import { bridge } from '../lib/bridge';
import { formatBytes } from '../lib/format';
import type {
  AppSettings,
  InstalledApp,
  UninstallResult,
} from '../types';

interface UninstallModalProps {
  apps: InstalledApp[] | null;
  settings: AppSettings;
  onClose: () => void;
  onCompleted: (removedIds: string[], lastApp: InstalledApp | null, openLeftovers: boolean) => void;
  onSwitchToForceRemove?: (app: InstalledApp) => void;
}

export function UninstallModal({
  apps,
  settings,
  onClose,
  onCompleted,
  onSwitchToForceRemove,
}: UninstallModalProps) {
  const { t } = useI18n();
  const titleId = useId();
  const dialogRef = useRef<HTMLDialogElement | null>(null);

  const [silent, setSilent] = useState(false);
  const [purgeConfig, setPurgeConfig] = useState(false);
  const [preferTrash, setPreferTrash] = useState(settings.preferTrash);
  const [createBackup, setCreateBackup] = useState(settings.autoBackup);
  const [autoScan, setAutoScan] = useState(settings.autoScanLeftovers);
  const [phase, setPhase] = useState<'confirm' | 'running' | 'done'>('confirm');
  const [results, setResults] = useState<UninstallResult[]>([]);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) {
      return;
    }
    if (apps && apps.length > 0) {
      setSilent(false);
      setPurgeConfig(false);
      setPreferTrash(settings.preferTrash);
      setCreateBackup(settings.autoBackup);
      setAutoScan(settings.autoScanLeftovers);
      setPhase('confirm');
      setResults([]);
      setErrorMsg(null);
      if (!dialog.open && typeof dialog.showModal === 'function') {
        dialog.showModal();
      }
    } else if (dialog.open) {
      dialog.close();
    }
  }, [apps, settings]);

  if (!apps || apps.length === 0) {
    return <dialog ref={dialogRef} className="modal" aria-labelledby={titleId} />;
  }

  const isSingle = apps.length === 1;
  const totalBytes = apps.reduce((sum, a) => sum + a.sizeBytes, 0);
  const succeeded = results.filter((r) => r.success).length;
  const failed = results.length - succeeded;

  const handleRun = async () => {
    setPhase('running');
    setErrorMsg(null);
    const options = {
      silent,
      purgeConfig,
      preferTrash,
      createBackup,
      dryRun: settings.dryRunMode,
    };

    try {
      if (isSingle) {
        const res = await bridge.uninstallApp(apps[0], options);
        setResults([res]);
        setPhase('done');
        if (res.success && !options.dryRun) {
          onCompleted([apps[0].id], apps[0], autoScan);
        } else {
          onCompleted([], null, false);
        }
      } else {
        const batch = await bridge.batchUninstall(apps, options);
        setResults(batch.results);
        setPhase('done');
        const removed = options.dryRun
          ? []
          : batch.results.filter((r) => r.success).map((r) => r.appId);
        onCompleted(removed, null, false);
      }
    } catch (err) {
      const msg =
        err instanceof Error
          ? err.message
          : typeof err === 'object' && err && 'message' in err
            ? String((err as { message: unknown }).message)
            : String(err);
      setErrorMsg(msg);
      setPhase('confirm');
    }
  };

  return (
    <dialog
      ref={dialogRef}
      className="modal"
      aria-labelledby={titleId}
      onCancel={(e) => {
        if (phase === 'running') {
          e.preventDefault();
        }
      }}
      onClose={() => {
        if (phase !== 'running') {
          onClose();
        }
      }}
    >
      <div className="modal-header">
        <div>
          <h1 id={titleId} className="modal-title">
            {isSingle
              ? interpolate(t.uninstallModal.singleTitle, { name: apps[0].name })
              : interpolate(t.uninstallModal.batchTitle, { count: apps.length })}
          </h1>
          <p className="modal-subtitle">{t.uninstallModal.subtitle}</p>
        </div>
        {phase !== 'running' && (
          <button
            type="button"
            className="btn btn-ghost btn-icon btn-sm"
            aria-label={t.uninstallModal.close}
            onClick={onClose}
          >
            <X size={16} aria-hidden="true" />
          </button>
        )}
      </div>

      <div className="modal-body scroller">
        {settings.dryRunMode && (
          <div className="callout caution">
            <Info size={16} aria-hidden="true" />
            <span>{t.dryRunBanner}</span>
          </div>
        )}

        {errorMsg && (
          <div className="callout danger" role="alert">
            <XCircle size={16} aria-hidden="true" />
            <span>{errorMsg}</span>
          </div>
        )}

        {phase === 'confirm' && (
          <>
            <div className="result-list">
              {apps.map((app) => (
                <div key={app.id} className="result-row">
                  <span className="truncate" style={{ fontWeight: 600 }}>
                    {app.name}
                  </span>
                  <span className="app-sub tabular">
                    {t.sources[app.source]} · {formatBytes(app.sizeBytes)}
                  </span>
                </div>
              ))}
            </div>

            <div className="option-list">
              <label className="option-row">
                <div className="option-copy">
                  <span className="option-title">{t.uninstallModal.optSilent}</span>
                  <span className="option-desc">{t.uninstallModal.optSilentDesc}</span>
                </div>
                <input
                  type="checkbox"
                  className="option-checkbox"
                  checked={silent}
                  onChange={(e) => setSilent(e.target.checked)}
                />
              </label>

              <label className="option-row">
                <div className="option-copy">
                  <span className="option-title">{t.uninstallModal.optPurge}</span>
                  <span className="option-desc">{t.uninstallModal.optPurgeDesc}</span>
                </div>
                <input
                  type="checkbox"
                  className="option-checkbox"
                  checked={purgeConfig}
                  onChange={(e) => setPurgeConfig(e.target.checked)}
                />
              </label>

              <label className="option-row">
                <div className="option-copy">
                  <span className="option-title">{t.uninstallModal.optTrash}</span>
                  <span className="option-desc">{t.uninstallModal.optTrashDesc}</span>
                </div>
                <input
                  type="checkbox"
                  className="option-checkbox"
                  checked={preferTrash}
                  onChange={(e) => setPreferTrash(e.target.checked)}
                />
              </label>

              <label className="option-row">
                <div className="option-copy">
                  <span className="option-title">{t.uninstallModal.optBackup}</span>
                  <span className="option-desc">{t.uninstallModal.optBackupDesc}</span>
                </div>
                <input
                  type="checkbox"
                  className="option-checkbox"
                  checked={createBackup}
                  onChange={(e) => setCreateBackup(e.target.checked)}
                />
              </label>

              {isSingle && (
                <label className="option-row">
                  <div className="option-copy">
                    <span className="option-title">
                      {t.uninstallModal.optAutoScan}
                    </span>
                    <span className="option-desc">
                      {t.uninstallModal.optAutoScanDesc}
                    </span>
                  </div>
                  <input
                    type="checkbox"
                    className="option-checkbox"
                    checked={autoScan}
                    onChange={(e) => setAutoScan(e.target.checked)}
                  />
                </label>
              )}
            </div>
          </>
        )}

        {phase === 'running' && (
          <div className="progress-block">
            <p className="option-title">{t.uninstallModal.progressLabel}</p>
            <progress aria-label={t.uninstallModal.progressLabel} />
          </div>
        )}

        {phase === 'done' && (
          <>
            <div
              className={`callout ${failed === 0 ? (settings.dryRunMode ? 'caution' : 'safe') : 'danger'}`}
            >
              <CheckCircle2 size={16} aria-hidden="true" />
              <span>
                {settings.dryRunMode
                  ? interpolate(t.uninstallModal.summaryDryRun, { ok: succeeded })
                  : interpolate(t.uninstallModal.summarySuccess, {
                      ok: succeeded,
                      fail: failed,
                    })}
              </span>
            </div>

            <div className="result-list">
              {results.map((r) => (
                <div key={r.appId} className="result-row">
                  <div style={{ minWidth: 0 }}>
                    <div style={{ fontWeight: 600 }}>{r.appName}</div>
                    <div className="app-sub">{r.message}</div>
                  </div>
                  <span
                    className={`badge ${r.dryRun ? 'badge-caution' : r.success ? 'badge-safe' : 'badge-danger'}`}
                  >
                    {r.dryRun
                      ? t.uninstallModal.statusSim
                      : r.success
                        ? t.uninstallModal.statusOk
                        : t.uninstallModal.statusFail}
                  </span>
                </div>
              ))}
            </div>
          </>
        )}
      </div>

      <div className="modal-footer">
        <span className="modal-footer-meta">
          {apps.length} · {formatBytes(totalBytes)}
        </span>
        {phase === 'confirm' && (
          <>
            <button
              type="button"
              className="btn"
              autoFocus
              onClick={onClose}
            >
              {t.uninstallModal.cancel}
            </button>
            <button
              type="button"
              className="btn btn-danger"
              onClick={handleRun}
            >
              {t.uninstallModal.confirm}
            </button>
          </>
        )}
        {phase === 'done' && (
          <>
            {isSingle && failed > 0 && onSwitchToForceRemove && (
              <button
                type="button"
                className="btn btn-danger"
                onClick={() => onSwitchToForceRemove(apps[0])}
              >
                {t.uninstallModal.switchToForce}
              </button>
            )}
            {isSingle && succeeded > 0 && (
              <button
                type="button"
                className="btn"
                onClick={() => onCompleted([], apps[0], true)}
              >
                {t.uninstallModal.scanLeftoversNow}
              </button>
            )}
            <button
              type="button"
              className="btn btn-neutral"
              autoFocus
              onClick={onClose}
            >
              {t.uninstallModal.close}
            </button>
          </>
        )}
      </div>
    </dialog>
  );
}
