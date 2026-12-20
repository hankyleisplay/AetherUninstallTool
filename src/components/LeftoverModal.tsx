import { useEffect, useId, useMemo, useRef, useState } from 'react';
import { CheckCircle2, Info, X, XCircle } from 'lucide-react';
import { interpolate, useI18n } from '../i18n';
import { bridge } from '../lib/bridge';
import { formatBytes } from '../lib/format';
import type {
  AppSettings,
  CleanLeftoversResult,
  InstalledApp,
  LeftoverItem,
  RiskLevel,
} from '../types';
import { CustomCheckbox } from './CustomCheckbox';
import { CustomProgress } from './CustomProgress';

interface LeftoverModalProps {
  app: InstalledApp | null;
  settings: AppSettings;
  onClose: () => void;
  onCleaned: () => void;
}

const RISK_ORDER: RiskLevel[] = ['safe', 'caution', 'high'];

export function LeftoverModal({
  app,
  settings,
  onClose,
  onCleaned,
}: LeftoverModalProps) {
  const { t } = useI18n();
  const titleId = useId();
  const dialogRef = useRef<HTMLDialogElement | null>(null);

  const [scanning, setScanning] = useState(false);
  const [cleaning, setCleaning] = useState(false);
  const [items, setItems] = useState<LeftoverItem[]>([]);
  const [checkedIds, setCheckedIds] = useState<Set<string>>(new Set());
  const [preferTrash, setPreferTrash] = useState(settings.preferTrash);
  const [createBackup, setCreateBackup] = useState(settings.autoBackup);
  const [result, setResult] = useState<CleanLeftoversResult | null>(null);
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
    setCleaning(false);
    setItems([]);
    setCheckedIds(new Set());
    setPreferTrash(settings.preferTrash);
    setCreateBackup(settings.autoBackup);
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
        setItems(found);
        setCheckedIds(
          new Set(found.filter((item) => item.selectedByDefault).map((i) => i.id)),
        );
      })
      .catch((err) => {
        if (!active) {
          return;
        }
        setErrorMsg(err instanceof Error ? err.message : String(err));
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

  const grouped = useMemo(() => {
    const map: Record<RiskLevel, LeftoverItem[]> = {
      safe: [],
      caution: [],
      high: [],
    };
    for (const item of items) {
      map[item.risk].push(item);
    }
    return map;
  }, [items]);

  const selectedItems = useMemo(
    () => items.filter((item) => checkedIds.has(item.id)),
    [items, checkedIds],
  );
  const selectedBytes = selectedItems.reduce((sum, i) => sum + i.sizeBytes, 0);

  if (!app) {
    return <dialog ref={dialogRef} className="modal wide" aria-labelledby={titleId} />;
  }

  const toggleItem = (id: string) => {
    setCheckedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  };

  const handleClean = async () => {
    if (selectedItems.length === 0) {
      return;
    }
    setCleaning(true);
    setErrorMsg(null);
    try {
      const res = await bridge.cleanLeftovers({
        appName: app.name,
        items: selectedItems,
        preferTrash,
        createBackup,
        dryRun: settings.dryRunMode,
      });
      setResult(res);
      onCleaned();
    } catch (err) {
      const msg =
        err instanceof Error
          ? err.message
          : typeof err === 'object' && err && 'message' in err
            ? String((err as { message: unknown }).message)
            : String(err);
      setErrorMsg(msg);
    } finally {
      setCleaning(false);
    }
  };

  return (
    <dialog
      ref={dialogRef}
      className="modal wide"
      aria-labelledby={titleId}
      onCancel={(e) => {
        if (cleaning) {
          e.preventDefault();
        }
      }}
      onClose={() => {
        if (!cleaning) {
          onClose();
        }
      }}
    >
      <div className="modal-header">
        <div>
          <h1 id={titleId} className="modal-title">
            {interpolate(t.leftoverModal.title, { name: app.name })}
          </h1>
          <p className="modal-subtitle">{t.leftoverModal.subtitle}</p>
        </div>
        {!cleaning && (
          <button
            type="button"
            className="btn btn-ghost btn-icon btn-sm"
            aria-label={t.leftoverModal.close}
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

        {scanning && (
          <div className="progress-block">
            <p className="option-title">{t.leftoverModal.scanning}</p>
            <CustomProgress ariaLabel={t.leftoverModal.scanning} />
          </div>
        )}

        {!scanning && result && (
          <>
            <div
              className={`callout ${result.failedItems.length === 0 ? (result.dryRun ? 'caution' : 'safe') : 'danger'}`}
            >
              <CheckCircle2 size={16} aria-hidden="true" />
              <div>
                <div>
                  {result.dryRun
                    ? interpolate(t.leftoverModal.resultDryRun, {
                        count: result.cleanedCount,
                        size: formatBytes(result.freedBytes),
                      })
                    : interpolate(t.leftoverModal.resultTitle, {
                        count: result.cleanedCount,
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
                  <div key={fail.path} className="result-row">
                    <div>
                      <div className="mono" style={{ fontSize: 11.5 }}>
                        {fail.path}
                      </div>
                      <div className="app-sub">{fail.reason}</div>
                    </div>
                    <span className="badge badge-danger">{t.logs.statuses.failed}</span>
                  </div>
                ))}
              </div>
            )}
          </>
        )}

        {!scanning && !result && items.length === 0 && (
          <div className="empty-state">
            <h2>{t.leftoverModal.emptyTitle}</h2>
            <p>{t.leftoverModal.emptyDesc}</p>
          </div>
        )}

        {!scanning && !result && items.length > 0 && (
          <>
            <div className="filter-chips">
              <button
                type="button"
                className="chip"
                onClick={() =>
                  setCheckedIds(
                    new Set(
                      items
                        .filter((i) => i.risk === 'safe' || i.risk === 'caution')
                        .map((i) => i.id),
                    ),
                  )
                }
              >
                {t.leftoverModal.selectSafe}
              </button>
              <button
                type="button"
                className="chip"
                onClick={() => setCheckedIds(new Set(items.map((i) => i.id)))}
              >
                {t.leftoverModal.selectAll}
              </button>
              <button
                type="button"
                className="chip"
                onClick={() => setCheckedIds(new Set())}
              >
                {t.leftoverModal.selectNone}
              </button>
            </div>

            {RISK_ORDER.map((risk) => {
              const group = grouped[risk];
              if (group.length === 0) {
                return null;
              }
              const badgeCls =
                risk === 'safe'
                  ? 'badge-safe'
                  : risk === 'caution'
                    ? 'badge-caution'
                    : 'badge-danger';
              return (
                <div key={risk} className="leftover-group">
                  <div className="leftover-group-header">
                    <span className={`badge ${badgeCls}`}>{t.risk[risk]}</span>
                    <span className="tabular">{group.length}</span>
                  </div>
                  {group.map((item) => (
                    <label key={item.id} className="leftover-row">
                      <CustomCheckbox
                        className="option-checkbox"
                        checked={checkedIds.has(item.id)}
                        onChange={() => toggleItem(item.id)}
                      />
                      <div className="leftover-info">
                        <span className="leftover-path">{item.path}</span>
                        <div className="leftover-meta">
                          <span className="badge">{t.kinds[item.kind]}</span>
                          <span>{item.reason}</span>
                        </div>
                      </div>
                      <span className="leftover-size">
                        {formatBytes(item.sizeBytes)}
                      </span>
                    </label>
                  ))}
                </div>
              );
            })}

            <div className="option-list">
              <label className="option-row">
                <span className="option-title">{t.leftoverModal.trashToggle}</span>
                <CustomCheckbox
                  className="option-checkbox"
                  checked={preferTrash}
                  onChange={(e) => setPreferTrash(e.target.checked)}
                />
              </label>
              <label className="option-row">
                <span className="option-title">{t.leftoverModal.backupToggle}</span>
                <CustomCheckbox
                  className="option-checkbox"
                  checked={createBackup}
                  onChange={(e) => setCreateBackup(e.target.checked)}
                />
              </label>
            </div>
          </>
        )}
      </div>

      <div className="modal-footer">
        <span className="modal-footer-meta">
          {interpolate(t.leftoverModal.selectedSummary, {
            selected: selectedItems.length,
            total: items.length,
            size: formatBytes(selectedBytes),
          })}
        </span>
        {result ? (
          <button
            type="button"
            className="btn btn-primary"
            autoFocus
            onClick={onClose}
          >
            {t.leftoverModal.close}
          </button>
        ) : (
          <>
            <button
              type="button"
              className="btn"
              autoFocus
              disabled={cleaning}
              onClick={onClose}
            >
              {t.leftoverModal.cancel}
            </button>
            <button
              type="button"
              className="btn btn-danger"
              disabled={scanning || cleaning || selectedItems.length === 0}
              onClick={handleClean}
            >
              {cleaning ? t.leftoverModal.cleaning : t.leftoverModal.cleanBtn}
            </button>
          </>
        )}
      </div>
    </dialog>
  );
}
