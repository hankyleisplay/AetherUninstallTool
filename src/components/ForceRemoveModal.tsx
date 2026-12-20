import { useEffect, useId, useRef, useState } from 'react';
import { AlertTriangle, CheckCircle2, X, XCircle } from 'lucide-react';
import { interpolate, useI18n } from '../i18n';
import { bridge } from '../lib/bridge';
import { formatBytes } from '../lib/format';
import type {
  AppSettings,
  ForceRemoveResult,
  InstalledApp,
  LeftoverItem,
} from '../types';
import { CustomCheckbox } from './CustomCheckbox';
import { CustomProgress } from './CustomProgress';

interface ForceRemoveModalProps {
  app: InstalledApp | null;
  settings: AppSettings;
  onClose: () => void;
  onRemoved: (appId: string) => void;
}

export function ForceRemoveModal({
  app,
  settings,
  onClose,
  onRemoved,
}: ForceRemoveModalProps) {
  const { t } = useI18n();
  const titleId = useId();
  const dialogRef = useRef<HTMLDialogElement | null>(null);

  const [scanning, setScanning] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [leftovers, setLeftovers] = useState<LeftoverItem[]>([]);
  const [checkedIds, setCheckedIds] = useState<Set<string>>(new Set());
  const [createBackup, setCreateBackup] = useState(true);
  const [preferTrash, setPreferTrash] = useState(settings.preferTrash);
  const [result, setResult] = useState<ForceRemoveResult | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) {
      return;
    }
    if (!app) {
      if (dialog.open) {
        dialog.close();
      }
      return;
    }

    let active = true;
    setScanning(true);
    setRemoving(false);
    setLeftovers([]);
    setCheckedIds(new Set());
    setCreateBackup(true);
    setPreferTrash(settings.preferTrash);
    setResult(null);
    setErrorMsg(null);
    if (!dialog.open && typeof dialog.showModal === 'function') {
      dialog.showModal();
    }

    bridge
      .scanLeftovers(app)
      .then((found) => {
        if (!active) {
          return;
        }
        setLeftovers(found);
        setCheckedIds(
          new Set(found.filter((i) => i.selectedByDefault).map((i) => i.id)),
        );
      })
      .catch(() => {
        // Proceed with entry preview even if leftover scan fails.
      })
      .finally(() => {
        if (active) {
          setScanning(false);
        }
      });

    return () => {
      active = false;
    };
  }, [app, settings]);

  if (!app) {
    return <dialog ref={dialogRef} className="modal" aria-labelledby={titleId} />;
  }

  const chosenLeftovers = leftovers.filter((i) => checkedIds.has(i.id));

  const handleConfirm = async () => {
    setRemoving(true);
    setErrorMsg(null);
    try {
      const res = await bridge.forceRemoveApp({
        app,
        leftovers: chosenLeftovers,
        preferTrash,
        createBackup,
        dryRun: settings.dryRunMode,
      });
      setResult(res);
      if (!res.dryRun && res.removedPaths.length > 0) {
        onRemoved(app.id);
      }
    } catch (err) {
      const msg =
        err instanceof Error
          ? err.message
          : typeof err === 'object' && err && 'message' in err
            ? String((err as { message: unknown }).message)
            : String(err);
      setErrorMsg(msg);
    } finally {
      setRemoving(false);
    }
  };

  return (
    <dialog
      ref={dialogRef}
      className="modal wide"
      aria-labelledby={titleId}
      onCancel={(e) => {
        if (removing) {
          e.preventDefault();
        }
      }}
      onClose={() => {
        if (!removing) {
          onClose();
        }
      }}
    >
      <div className="modal-header">
        <div>
          <h1 id={titleId} className="modal-title">
            {interpolate(t.forceModal.title, { name: app.name })}
          </h1>
          <p className="modal-subtitle">{t.forceModal.subtitle}</p>
        </div>
        {!removing && (
          <button
            type="button"
            className="btn btn-ghost btn-icon btn-sm"
            aria-label={t.forceModal.close}
            onClick={onClose}
          >
            <X size={16} aria-hidden="true" />
          </button>
        )}
      </div>

      <div className="modal-body scroller">
        <div className="callout danger">
          <AlertTriangle size={16} aria-hidden="true" />
          <span>{t.forceModal.dangerNote}</span>
        </div>

        {errorMsg && (
          <div className="callout danger" role="alert">
            <XCircle size={16} aria-hidden="true" />
            <span>{errorMsg}</span>
          </div>
        )}

        {result ? (
          <>
            <div
              className={`callout ${result.failedItems.length === 0 ? (result.dryRun ? 'caution' : 'safe') : 'danger'}`}
            >
              {result.failedItems.length === 0 ? (
                <CheckCircle2 size={16} aria-hidden="true" />
              ) : result.removedPaths.length === 0 ? (
                <XCircle size={16} aria-hidden="true" />
              ) : (
                <AlertTriangle size={16} aria-hidden="true" />
              )}
              <div>
                <div>
                  {result.dryRun
                    ? interpolate(t.forceModal.resultDryRun, {
                        removed: result.removedPaths.length,
                        size: formatBytes(result.freedBytes),
                      })
                    : interpolate(t.forceModal.resultOk, {
                        removed: result.removedPaths.length,
                        fail: result.failedItems.length,
                        size: formatBytes(result.freedBytes),
                      })}
                </div>
                {result.backupId && (
                  <div className="mono" style={{ marginTop: 4, fontSize: 11.5 }}>
                    {interpolate(t.leftoverModal.backupCreated, {
                      id: result.backupId,
                    })}
                  </div>
                )}
              </div>
            </div>

            {result.failedItems.length > 0 && (
              <div className="result-list">
                {result.failedItems.map((fail) => (
                  <div key={`${fail.path}-${fail.reason}`} className="result-row">
                    <div style={{ minWidth: 0 }}>
                      <div className="mono" style={{ fontSize: 11.5, overflowWrap: 'anywhere' }}>
                        {fail.path}
                      </div>
                      <div className="app-sub" style={{ whiteSpace: 'normal', overflowWrap: 'anywhere' }}>
                        {fail.reason}
                      </div>
                    </div>
                    <span className="badge badge-danger">{t.logs.statuses.failed}</span>
                  </div>
                ))}
              </div>
            )}
          </>
        ) : (
          <>
            <section>
              <h2 className="inspector-section-title" style={{ marginBottom: 8 }}>
                {t.forceModal.entrySection}
              </h2>
              <div className="result-list">
                {app.desktopFile && (
                  <div className="result-row">
                    <span className="mono" style={{ fontSize: 11.5 }}>
                      {app.desktopFile}
                    </span>
                    <span className="badge">{t.kinds.shortcut}</span>
                  </div>
                )}
                {app.registryKey && (
                  <div className="result-row">
                    <span className="mono" style={{ fontSize: 11.5 }}>
                      {app.registryKey}
                    </span>
                    <span className="badge">{t.kinds.registryKey}</span>
                  </div>
                )}
                {app.installLocation && (
                  <div className="result-row">
                    <span className="mono" style={{ fontSize: 11.5 }}>
                      {app.installLocation}
                    </span>
                    <span className="badge badge-danger">{t.kinds.directory}</span>
                  </div>
                )}
              </div>
            </section>

            <section>
              <h2 className="inspector-section-title" style={{ marginBottom: 8 }}>
                {scanning
                  ? t.forceModal.scanningLeftovers
                  : interpolate(t.forceModal.leftoverSection, {
                      count: leftovers.length,
                    })}
              </h2>
              {scanning ? (
                <CustomProgress ariaLabel={t.forceModal.scanningLeftovers} />
              ) : (
                leftovers.length > 0 && (
                  <div className="leftover-group">
                    {leftovers.map((item) => (
                      <label key={item.id} className="leftover-row">
                        <CustomCheckbox
                          className="option-checkbox"
                          checked={checkedIds.has(item.id)}
                          onChange={() =>
                            setCheckedIds((prev) => {
                              const next = new Set(prev);
                              if (next.has(item.id)) {
                                next.delete(item.id);
                              } else {
                                next.add(item.id);
                              }
                              return next;
                            })
                          }
                        />
                        <div className="leftover-info">
                          <span className="leftover-path">{item.path}</span>
                          <span className="leftover-meta">
                            <span
                              className={`badge ${item.risk === 'safe' ? 'badge-safe' : item.risk === 'caution' ? 'badge-caution' : 'badge-danger'}`}
                            >
                              {t.risk[item.risk]}
                            </span>
                            <span>{item.reason}</span>
                          </span>
                        </div>
                        <span className="leftover-size">
                          {formatBytes(item.sizeBytes)}
                        </span>
                      </label>
                    ))}
                  </div>
                )
              )}
            </section>

            <div className="option-list">
              <label className="option-row">
                <span className="option-title">{t.forceModal.backupToggle}</span>
                <CustomCheckbox
                  className="option-checkbox"
                  checked={createBackup}
                  onChange={(e) => setCreateBackup(e.target.checked)}
                />
              </label>
              <label className="option-row">
                <span className="option-title">{t.forceModal.trashToggle}</span>
                <CustomCheckbox
                  className="option-checkbox"
                  checked={preferTrash}
                  onChange={(e) => setPreferTrash(e.target.checked)}
                />
              </label>
            </div>
          </>
        )}
      </div>

      <div className="modal-footer">
        {result ? (
          <button
            type="button"
            className="btn btn-primary"
            autoFocus
            onClick={onClose}
          >
            {t.forceModal.close}
          </button>
        ) : (
          <>
            <button
              type="button"
              className="btn"
              autoFocus
              disabled={removing}
              onClick={onClose}
            >
              {t.forceModal.cancel}
            </button>
            <button
              type="button"
              className="btn btn-danger"
              disabled={removing}
              onClick={handleConfirm}
            >
              {removing ? t.forceModal.removing : t.forceModal.confirm}
            </button>
          </>
        )}
      </div>
    </dialog>
  );
}
