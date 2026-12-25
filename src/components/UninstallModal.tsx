import { useEffect, useId, useRef, useState } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  Info,
  RotateCcw,
  ShieldCheck,
  SlidersHorizontal,
  X,
  XCircle,
} from 'lucide-react';
import { interpolate, useI18n } from '../i18n';
import { bridge } from '../lib/bridge';
import { formatBytes } from '../lib/format';
import type {
  AppSettings,
  AppSource,
  InstalledApp,
  UninstallResult,
} from '../types';
import { AppIcon } from './AppIcon';
import { CustomCheckbox } from './CustomCheckbox';
import { CustomProgress } from './CustomProgress';

const ADVANCED_PREFS_STORAGE_KEY = 'aether.uninstallAdvancedPrefs';

const SILENT_CAPABLE_SOURCES = new Set<AppSource>(['win32', 'msi', 'flatpak']);
const PURGE_CAPABLE_SOURCES = new Set<AppSource>([
  'debPackage',
  'snap',
  'flatpak',
  'homebrewCask',
]);

interface UninstallAdvancedPrefs {
  silent: boolean;
  purgeConfig: boolean;
}

function loadUninstallAdvancedPrefs(): UninstallAdvancedPrefs {
  try {
    const raw = localStorage.getItem(ADVANCED_PREFS_STORAGE_KEY);
    if (!raw) {
      return { silent: false, purgeConfig: false };
    }
    const parsed = JSON.parse(raw) as Partial<UninstallAdvancedPrefs>;
    return {
      silent: Boolean(parsed.silent),
      purgeConfig: Boolean(parsed.purgeConfig),
    };
  } catch {
    return { silent: false, purgeConfig: false };
  }
}

function saveUninstallAdvancedPrefs(prefs: UninstallAdvancedPrefs): void {
  try {
    localStorage.setItem(ADVANCED_PREFS_STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // Ignore storage quota or private-mode errors
  }
}

interface UninstallModalProps {
  apps: InstalledApp[] | null;
  icons: Record<string, string>;
  settings: AppSettings;
  onUpdateSettings: (next: AppSettings) => void;
  onClose: () => void;
  onCompleted: (removedIds: string[], lastApp: InstalledApp | null, openLeftovers: boolean) => void;
  onSwitchToForceRemove?: (app: InstalledApp) => void;
}

export function UninstallModal({
  apps,
  icons,
  settings,
  onUpdateSettings,
  onClose,
  onCompleted,
  onSwitchToForceRemove,
}: UninstallModalProps) {
  const { t } = useI18n();
  const titleId = useId();
  const advancedPanelId = useId();
  const dialogRef = useRef<HTMLDialogElement | null>(null);
  const prevTargetKeyRef = useRef<string>('');

  const [silent, setSilent] = useState(false);
  const [purgeConfig, setPurgeConfig] = useState(false);
  const [preferTrash, setPreferTrash] = useState(settings.preferTrash);
  const [createBackup, setCreateBackup] = useState(settings.autoBackup);
  const [autoScan, setAutoScan] = useState(settings.autoScanLeftovers);
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [phase, setPhase] = useState<'confirm' | 'running' | 'done'>('confirm');
  const [results, setResults] = useState<UninstallResult[]>([]);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const targetKey = apps && apps.length > 0 ? apps.map((a) => a.id).join('|') : '';

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) {
      return;
    }
    if (targetKey && targetKey !== prevTargetKeyRef.current) {
      const savedAdvanced = loadUninstallAdvancedPrefs();
      setSilent(savedAdvanced.silent);
      setPurgeConfig(savedAdvanced.purgeConfig);
      setPreferTrash(settings.preferTrash);
      setCreateBackup(settings.autoBackup);
      setAutoScan(settings.autoScanLeftovers);
      setAdvancedOpen(false);
      setPhase('confirm');
      setResults([]);
      setErrorMsg(null);
      if (!dialog.open && typeof dialog.showModal === 'function') {
        dialog.showModal();
      }
    } else if (!targetKey && dialog.open) {
      dialog.close();
    }
    prevTargetKeyRef.current = targetKey;
  }, [targetKey, settings.preferTrash, settings.autoBackup, settings.autoScanLeftovers]);

  if (!apps || apps.length === 0) {
    return <dialog ref={dialogRef} className="modal" aria-labelledby={titleId} />;
  }

  const isSingle = apps.length === 1;
  const singleApp = apps[0];
  const totalBytes = apps.reduce((sum, a) => sum + a.sizeBytes, 0);
  const succeeded = results.filter((r) => r.success).length;
  const failed = results.length - succeeded;

  const showSilent = apps.some((a) => SILENT_CAPABLE_SOURCES.has(a.source));
  const purgeSources = Array.from(
    new Set(
      apps
        .filter((a) => PURGE_CAPABLE_SOURCES.has(a.source))
        .map((a) => t.sources[a.source]),
    ),
  );
  const showPurge = purgeSources.length > 0;
  const isWindowsOnly = apps.every((a) => a.platform === 'windows');

  const effectiveSilent = showSilent && silent;
  const effectivePurge = showPurge && purgeConfig;
  const effectiveAutoScan = isSingle && autoScan;

  const isRecommended =
    createBackup &&
    preferTrash &&
    (!isSingle || autoScan) &&
    !effectiveSilent &&
    !effectivePurge;

  const customTags: string[] = [];
  if (!isRecommended) {
    customTags.push(
      createBackup ? t.uninstallModal.summaryTagBackup : t.uninstallModal.summaryTagNoBackup,
    );
    customTags.push(
      preferTrash ? t.uninstallModal.summaryTagTrash : t.uninstallModal.summaryTagPermanent,
    );
    if (effectiveAutoScan) {
      customTags.push(t.uninstallModal.summaryTagAutoScan);
    }
    if (effectiveSilent) {
      customTags.push(t.uninstallModal.summaryTagSilent);
    }
    if (effectivePurge) {
      customTags.push(t.uninstallModal.summaryTagPurge);
    }
  }

  const safetyWarning =
    !createBackup && !preferTrash
      ? t.uninstallModal.safetyWarnBoth
      : !createBackup
        ? t.uninstallModal.safetyWarnBackup
        : !preferTrash
          ? t.uninstallModal.safetyWarnTrash
          : null;

  const handleToggleBackup = (checked: boolean) => {
    setCreateBackup(checked);
    onUpdateSettings({ ...settings, autoBackup: checked });
  };

  const handleToggleTrash = (checked: boolean) => {
    setPreferTrash(checked);
    onUpdateSettings({ ...settings, preferTrash: checked });
  };

  const handleToggleAutoScan = (checked: boolean) => {
    setAutoScan(checked);
    onUpdateSettings({ ...settings, autoScanLeftovers: checked });
  };

  const handleToggleSilent = (checked: boolean) => {
    setSilent(checked);
    saveUninstallAdvancedPrefs({ silent: checked, purgeConfig });
  };

  const handleTogglePurge = (checked: boolean) => {
    setPurgeConfig(checked);
    saveUninstallAdvancedPrefs({ silent, purgeConfig: checked });
  };

  const handleResetRecommended = () => {
    setCreateBackup(true);
    setPreferTrash(true);
    setAutoScan(true);
    setSilent(false);
    setPurgeConfig(false);
    saveUninstallAdvancedPrefs({ silent: false, purgeConfig: false });
    onUpdateSettings({
      ...settings,
      autoBackup: true,
      preferTrash: true,
      autoScanLeftovers: true,
    });
  };

  const handleRun = async () => {
    setPhase('running');
    setErrorMsg(null);
    const options = {
      silent: effectiveSilent,
      purgeConfig: effectivePurge,
      preferTrash,
      createBackup,
      dryRun: settings.dryRunMode,
    };

    try {
      if (isSingle) {
        const res = await bridge.uninstallApp(singleApp, options);
        setResults([res]);
        setPhase('done');
        if (res.success && !options.dryRun) {
          onCompleted([singleApp.id], singleApp, effectiveAutoScan);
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
            {isSingle ? t.uninstallModal.singleTitle : t.uninstallModal.batchTitle}
          </h1>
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
            {isSingle ? (
              <div className="uninstall-target-card">
                <AppIcon
                  name={singleApp.name}
                  isBroken={singleApp.isBroken}
                  iconUrl={icons[singleApp.id]}
                  size="sm"
                />
                <div className="uninstall-target-info">
                  <span className="uninstall-target-name truncate">
                    {singleApp.name}
                  </span>
                  <span className="uninstall-target-meta truncate">
                    {t.sources[singleApp.source]} · {singleApp.version || '—'}
                  </span>
                </div>
                <span className="uninstall-target-size tabular">
                  {formatBytes(singleApp.sizeBytes)}
                </span>
              </div>
            ) : (
              <div className="uninstall-batch-card">
                <div className="uninstall-batch-header">
                  {interpolate(t.uninstallModal.batchSummary, {
                    count: apps.length,
                    size: formatBytes(totalBytes),
                  })}
                </div>
                <div className="uninstall-batch-list scroller">
                  {apps.map((app) => (
                    <div key={app.id} className="uninstall-batch-item">
                      <AppIcon
                        name={app.name}
                        isBroken={app.isBroken}
                        iconUrl={icons[app.id]}
                        size="sm"
                      />
                      <div className="uninstall-target-info">
                        <span className="uninstall-target-name truncate">
                          {app.name}
                        </span>
                        <span className="uninstall-target-meta truncate">
                          {t.sources[app.source]} · {app.version || '—'}
                        </span>
                      </div>
                      <span className="uninstall-target-size tabular">
                        {formatBytes(app.sizeBytes)}
                      </span>
                    </div>
                  ))}
                </div>
              </div>
            )}

            <div className="uninstall-summary-card">
              <ShieldCheck size={16} aria-hidden="true" />
              <span>
                {isRecommended
                  ? isSingle
                    ? t.uninstallModal.recommendedSingle
                    : t.uninstallModal.recommendedBatch
                  : `${t.uninstallModal.customSummaryPrefix}${customTags.join('、')}`}
              </span>
            </div>

            {safetyWarning && (
              <div className="callout caution" role="alert">
                <AlertTriangle size={16} aria-hidden="true" />
                <span>{safetyWarning}</span>
              </div>
            )}

            <div className="advanced-section">
              <button
                type="button"
                className={`advanced-toggle${advancedOpen ? ' open' : ''}`}
                aria-expanded={advancedOpen}
                aria-controls={advancedPanelId}
                onClick={() => setAdvancedOpen((prev) => !prev)}
              >
                <SlidersHorizontal size={14} aria-hidden="true" />
                <span>{t.uninstallModal.advancedToggle}</span>
                {!isRecommended && (
                  <span className="badge badge-caution">
                    {t.uninstallModal.customizedBadge}
                  </span>
                )}
                <ChevronDown
                  size={15}
                  className={`advanced-chevron${advancedOpen ? ' open' : ''}`}
                  aria-hidden="true"
                />
              </button>

              {advancedOpen && (
                <div id={advancedPanelId} className="advanced-panel">
                  {!isRecommended && (
                    <div className="advanced-panel-actions">
                      <button
                        type="button"
                        className="btn btn-ghost btn-sm"
                        onClick={handleResetRecommended}
                      >
                        <RotateCcw size={13} aria-hidden="true" />
                        <span>{t.uninstallModal.resetRecommended}</span>
                      </button>
                    </div>
                  )}

                  <div className="option-list">
                    <label className="option-row">
                      <div className="option-copy">
                        <span className="option-title">{t.uninstallModal.optBackup}</span>
                        <span className="option-desc">
                          {isWindowsOnly
                            ? t.uninstallModal.optBackupDescWindows
                            : t.uninstallModal.optBackupDesc}
                        </span>
                      </div>
                      <CustomCheckbox
                        className="option-checkbox"
                        checked={createBackup}
                        onChange={(e) => handleToggleBackup(e.target.checked)}
                      />
                    </label>

                    <label className="option-row">
                      <div className="option-copy">
                        <span className="option-title">{t.uninstallModal.optTrash}</span>
                        <span className="option-desc">{t.uninstallModal.optTrashDesc}</span>
                      </div>
                      <CustomCheckbox
                        className="option-checkbox"
                        checked={preferTrash}
                        onChange={(e) => handleToggleTrash(e.target.checked)}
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
                        <CustomCheckbox
                          className="option-checkbox"
                          checked={autoScan}
                          onChange={(e) => handleToggleAutoScan(e.target.checked)}
                        />
                      </label>
                    )}

                    {showSilent && (
                      <label className="option-row">
                        <div className="option-copy">
                          <span className="option-title">{t.uninstallModal.optSilent}</span>
                          <span className="option-desc">
                            {isWindowsOnly
                              ? t.uninstallModal.optSilentDescWindows
                              : t.uninstallModal.optSilentDescUnix}
                          </span>
                          <span className="option-warning">
                            {t.uninstallModal.optSilentWarning}
                          </span>
                        </div>
                        <CustomCheckbox
                          className="option-checkbox"
                          checked={silent}
                          onChange={(e) => handleToggleSilent(e.target.checked)}
                        />
                      </label>
                    )}

                    {showPurge && (
                      <label className="option-row">
                        <div className="option-copy">
                          <span className="option-title">{t.uninstallModal.optPurge}</span>
                          <span className="option-desc">
                            {interpolate(t.uninstallModal.optPurgeDesc, {
                              sources: purgeSources.join(' / '),
                            })}
                          </span>
                        </div>
                        <CustomCheckbox
                          className="option-checkbox"
                          checked={purgeConfig}
                          onChange={(e) => handleTogglePurge(e.target.checked)}
                        />
                      </label>
                    )}
                  </div>
                </div>
              )}
            </div>
          </>
        )}

        {phase === 'running' && (
          <div className="progress-block">
            <p className="option-title">{t.uninstallModal.progressLabel}</p>
            <CustomProgress ariaLabel={t.uninstallModal.progressLabel} />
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
        {phase === 'done' && !isSingle && (
          <span className="modal-footer-meta">
            {interpolate(t.uninstallModal.batchSummary, {
              count: apps.length,
              size: formatBytes(totalBytes),
            })}
          </span>
        )}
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
                onClick={() => onSwitchToForceRemove(singleApp)}
              >
                {t.uninstallModal.switchToForce}
              </button>
            )}
            {isSingle && succeeded > 0 && (
              <button
                type="button"
                className="btn"
                onClick={() => onCompleted([], singleApp, true)}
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
