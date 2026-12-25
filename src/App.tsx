import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { ArrowUpCircle, Download, FlaskConical, Info, Trash2, X } from 'lucide-react';
import { AppInspector } from './components/AppInspector';
import { AppTable } from './components/AppTable';
import { BackupsLogsView } from './components/BackupsLogsView';
import { ForceRemoveModal } from './components/ForceRemoveModal';
import { LeftoverModal } from './components/LeftoverModal';
import { SettingsView } from './components/SettingsView';
import { Sidebar } from './components/Sidebar';
import { ToastRegion, type ToastMessage, type ToastTone } from './components/ToastRegion';
import { Toolbar, type QuickFilter } from './components/Toolbar';
import { UninstallModal } from './components/UninstallModal';
import { UpdateModal } from './components/UpdateModal';
import { interpolate, useI18n } from './i18n';
import { bridge, isTauriRuntime } from './lib/bridge';
import { isDemoApp, isSelfApp, sortApps } from './lib/format';
import { initJellyEffects } from './lib/jelly';
import { useTheme } from './theme/useTheme';
import type {
  AppSettings,
  AppSource,
  BackupRecord,
  InstalledApp,
  NavSection,
  OperationLogEntry,
  SortDirection,
  SortField,
  SystemInfo,
  UpdateInfo,
} from './types';

const LARGE_APP_BYTES = 200 * 1024 * 1024;
const ICON_BATCH_SIZE = 20;

const DEFAULT_SETTINGS: AppSettings = {
  preferTrash: true,
  autoBackup: true,
  autoScanLeftovers: true,
  showSystemApps: false,
  dryRunMode: false,
  autoCheckUpdates: true,
};

function prefersReducedMotion(): boolean {
  return (
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches
  );
}

export function App() {
  const { locale, t } = useI18n();
  const tRef = useRef(t);
  tRef.current = t;

  const { mode: themeMode, systemScheme, effectiveScheme, setTheme, toggleQuickTheme } =
    useTheme();

  const [section, setSection] = useState<NavSection>('apps');
  const [apps, setApps] = useState<InstalledApp[]>([]);
  const [icons, setIcons] = useState<Record<string, string>>({});
  const fetchedIconsRef = useRef<Set<string>>(new Set());
  const inFlightIconsRef = useRef<Set<string>>(new Set());

  const [logs, setLogs] = useState<OperationLogEntry[]>([]);
  const [backups, setBackups] = useState<BackupRecord[]>([]);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [systemInfo, setSystemInfo] = useState<SystemInfo | null>(null);
  const [loading, setLoading] = useState(true);

  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [updateModalOpen, setUpdateModalOpen] = useState(false);
  const [updateAutoStart, setUpdateAutoStart] = useState(false);
  const [updateBannerDismissed, setUpdateBannerDismissed] = useState(false);
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [updateMessage, setUpdateMessage] = useState<string | null>(null);

  const [query, setQuery] = useState('');
  const [quickFilter, setQuickFilter] = useState<QuickFilter>('all');
  const [sourceFilter, setSourceFilter] = useState<AppSource | 'all'>('all');
  const [sortField, setSortField] = useState<SortField>('sizeBytes');
  const [sortDirection, setSortDirection] = useState<SortDirection>('descending');
  const [tableStatus, setTableStatus] = useState('');

  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [batchMode, setBatchMode] = useState(false);
  const [activeAppId, setActiveAppId] = useState<string | null>(null);
  const [inspectorOpen, setInspectorOpen] = useState(false);
  const [removingIds, setRemovingIds] = useState<Set<string>>(new Set());

  const [uninstallTargets, setUninstallTargets] = useState<InstalledApp[] | null>(null);
  const [leftoverApp, setLeftoverApp] = useState<InstalledApp | null>(null);
  const [forceRemoveApp, setForceRemoveApp] = useState<InstalledApp | null>(null);
  const [demoBusy, setDemoBusy] = useState(false);

  const [toasts, setToasts] = useState<ToastMessage[]>([]);
  const [announcement, setAnnouncement] = useState('');
  const searchRef = useRef<HTMLInputElement | null>(null);
  const isPreview = !isTauriRuntime();

  useEffect(() => initJellyEffects(), []);

  const pushToast = useCallback((text: string, tone: ToastTone = 'info') => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
    setToasts((prev) => [...prev.slice(-3), { id, text, tone }]);
    setAnnouncement(text);
    setTimeout(() => {
      setToasts((prev) => prev.filter((item) => item.id !== id));
    }, 5000);
  }, []);

  const dismissToast = useCallback((id: string) => {
    setToasts((prev) => prev.filter((item) => item.id !== id));
  }, []);

  // Stable across locale changes so toggling zh-TW <-> EN never triggers a rescan.
  const loadAll = useCallback(
    async (includeSystem: boolean, notify = false) => {
      setLoading(true);
      try {
        const [rawAppList, logList, backupList] = await Promise.all([
          bridge.listInstalledApps(includeSystem),
          bridge.listOperationLogs(),
          bridge.listBackups(),
        ]);
        const appList = rawAppList.filter((a) => !isSelfApp(a));
        setApps(appList);
        setLogs(logList);
        setBackups(backupList);
        // Never blindly select unsorted appList[0] (which may be a GUID system package).
        setActiveAppId((prev) =>
          prev && appList.some((a) => a.id === prev) ? prev : null,
        );
        if (notify) {
          pushToast(
            interpolate(tRef.current.toast.refreshed, {
              count: appList.filter((a) => !isDemoApp(a)).length,
            }),
            'success',
          );
        }
      } catch (err) {
        pushToast(
          interpolate(tRef.current.toast.actionError, {
            error: err instanceof Error ? err.message : String(err),
          }),
          'error',
        );
      } finally {
        setLoading(false);
      }
    },
    [pushToast],
  );

  const handleCheckUpdates = useCallback(
    async (silentIfCurrent = false) => {
      setCheckingUpdates(true);
      try {
        const info = await bridge.checkForUpdates();
        setUpdateInfo(info);
        if (info.hasUpdate) {
          setUpdateBannerDismissed(false);
          setUpdateMessage(
            interpolate(tRef.current.updates.versionTransition, {
              current: info.currentVersion,
              latest: info.latestVersion,
            }),
          );
          if (!silentIfCurrent) {
            setUpdateModalOpen(true);
          }
        } else {
          setUpdateMessage(
            interpolate(tRef.current.updates.upToDate, {
              version: info.currentVersion,
            }),
          );
          if (!silentIfCurrent) {
            pushToast(
              interpolate(tRef.current.updates.upToDate, {
                version: info.currentVersion,
              }),
              'success',
            );
          }
        }
      } catch (err) {
        const msg = interpolate(tRef.current.updates.checkFailed, {
          error: err instanceof Error ? err.message : String(err),
        });
        setUpdateMessage(msg);
        if (!silentIfCurrent) {
          pushToast(msg, 'error');
        }
      } finally {
        setCheckingUpdates(false);
      }
    },
    [pushToast],
  );

  useEffect(() => {
    let mounted = true;
    Promise.all([bridge.getSettings(), bridge.getSystemInfo()])
      .then(([loadedSettings, info]) => {
        if (!mounted) {
          return;
        }
        const merged: AppSettings = {
          ...DEFAULT_SETTINGS,
          ...loadedSettings,
        };
        setSettings(merged);
        setSystemInfo(info);
        void loadAll(merged.showSystemApps, false);
        if (merged.autoCheckUpdates) {
          void handleCheckUpdates(true);
        }
      })
      .catch(() => {
        if (mounted) {
          void loadAll(false, false);
        }
      });
    return () => {
      mounted = false;
    };
  }, [loadAll, handleCheckUpdates]);

  const realApps = useMemo(
    () => apps.filter((a) => !isSelfApp(a) && !isDemoApp(a)),
    [apps],
  );
  const demoApps = useMemo(
    () => apps.filter((a) => !isSelfApp(a) && isDemoApp(a)),
    [apps],
  );

  const brokenCount = useMemo(
    () => realApps.filter((a) => a.isBroken).length,
    [realApps],
  );
  const totalBytes = useMemo(
    () => realApps.reduce((sum, a) => sum + a.sizeBytes, 0),
    [realApps],
  );
  const availableSources = useMemo(() => {
    const counts = new Map<AppSource, number>();
    for (const app of realApps) {
      counts.set(app.source, (counts.get(app.source) ?? 0) + 1);
    }
    return Array.from(counts.entries())
      .map(([source, count]) => ({ source, count }))
      .sort((a, b) => b.count - a.count);
  }, [realApps]);

  const visibleApps = useMemo(() => {
    const trimmedQuery = query.trim().toLowerCase();
    const basePool = section === 'demo' ? demoApps : realApps;
    const filtered = basePool.filter((app) => {
      if (section === 'broken' && !app.isBroken) {
        return false;
      }
      if (section === 'apps') {
        if (sourceFilter !== 'all' && app.source !== sourceFilter) {
          return false;
        }
        if (quickFilter === 'large' && app.sizeBytes < LARGE_APP_BYTES) {
          return false;
        }
        if (quickFilter === 'broken' && !app.isBroken) {
          return false;
        }
        if (quickFilter === 'hasCommand' && !app.uninstallCommand) {
          return false;
        }
      }
      if (trimmedQuery) {
        const hay = [
          app.name,
          app.publisher,
          app.bundleOrPackageId ?? '',
          app.version,
          app.source,
        ]
          .join(' ')
          .toLowerCase();
        if (!hay.includes(trimmedQuery)) {
          return false;
        }
      }
      return true;
    });
    return sortApps(filtered, sortField, sortDirection, locale);
  }, [realApps, demoApps, section, sourceFilter, quickFilter, query, sortField, sortDirection, locale]);

  // Prioritize visibleApps (largest/top items first) and track in-flight separately from completed
  // so StrictMode remounts or mid-flight filter changes never strand apps without icons.
  useEffect(() => {
    const seenOrder = new Set<string>();
    const ordered: InstalledApp[] = [];
    for (const app of visibleApps) {
      if (seenOrder.add(app.id)) {
        ordered.push(app);
      }
    }
    for (const app of apps) {
      if (seenOrder.add(app.id)) {
        ordered.push(app);
      }
    }

    const missing = ordered.filter(
      (app) => !fetchedIconsRef.current.has(app.id) && !inFlightIconsRef.current.has(app.id),
    );
    if (missing.length === 0) {
      return;
    }

    let cancelled = false;
    const currentRunIds: string[] = [];

    const loadBatches = async () => {
      for (let i = 0; i < missing.length; i += ICON_BATCH_SIZE) {
        if (cancelled) {
          return;
        }
        const batchApps = missing.slice(i, i + ICON_BATCH_SIZE);
        const batchIds = batchApps.map((a) => a.id);
        for (const id of batchIds) {
          inFlightIconsRef.current.add(id);
          currentRunIds.push(id);
        }

        const slice = batchApps.map((app) => ({
          id: app.id,
          name: app.name,
          source: app.source,
          iconSource: app.iconSource ?? null,
          installLocation: app.installLocation ?? null,
          uninstallCommand: app.uninstallCommand ?? null,
        }));

        try {
          const batchIcons = await bridge.getAppIcons(slice);
          if (!cancelled) {
            for (const id of batchIds) {
              fetchedIconsRef.current.add(id);
            }
            if (Object.keys(batchIcons).length > 0) {
              setIcons((prev) => ({ ...prev, ...batchIcons }));
            }
          }
        } catch {
          // Allow retry on transient failures by not adding to fetchedIconsRef.
        } finally {
          for (const id of batchIds) {
            inFlightIconsRef.current.delete(id);
          }
        }
      }
    };

    void loadBatches();
    return () => {
      cancelled = true;
      for (const id of currentRunIds) {
        inFlightIconsRef.current.delete(id);
      }
    };
  }, [apps, visibleApps]);

  const effectiveActiveApp = useMemo(
    () => visibleApps.find((a) => a.id === activeAppId) ?? visibleApps[0] ?? null,
    [visibleApps, activeAppId],
  );

  // Keyboard shortcuts: `/` focuses search, `Escape` closes inspector, arrows navigate rows
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      const inEditable =
        target &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable);
      const modalOpen = Boolean(document.querySelector('dialog[open]'));
      const onListSection = section === 'apps' || section === 'broken' || section === 'demo';

      if (event.key === '/' && !event.metaKey && !event.ctrlKey && !event.altKey) {
        if (!inEditable && !modalOpen && onListSection) {
          event.preventDefault();
          searchRef.current?.focus();
        }
        return;
      }

      if (event.key === 'Escape' && !modalOpen && inspectorOpen) {
        setInspectorOpen(false);
        setActiveAppId(null);
        return;
      }

      if (
        (event.key === 'ArrowDown' || event.key === 'ArrowUp') &&
        !inEditable &&
        !modalOpen &&
        onListSection &&
        visibleApps.length > 0
      ) {
        event.preventDefault();
        const currIdx = visibleApps.findIndex((a) => a.id === activeAppId);
        const nextIdx =
          event.key === 'ArrowDown'
            ? currIdx < 0
              ? 0
              : Math.min(currIdx + 1, visibleApps.length - 1)
            : currIdx <= 0
              ? 0
              : currIdx - 1;
        setActiveAppId(visibleApps[nextIdx].id);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [section, inspectorOpen, visibleApps, activeAppId]);

  // Keep document title updated with current view and locale
  useEffect(() => {
    const viewLabel =
      section === 'broken'
        ? t.header.brokenTitle
        : section === 'demo'
          ? t.header.demoTitle
          : section === 'logs'
            ? t.header.logsTitle
            : section === 'settings'
              ? t.header.settingsTitle
              : t.header.appsTitle;
    document.title = `${viewLabel} | ${t.appName}`;
  }, [section, t]);

  const selectedApps = useMemo(
    () => apps.filter((a) => selectedIds.has(a.id)),
    [apps, selectedIds],
  );
  const selectedBytes = useMemo(
    () => selectedApps.reduce((sum, a) => sum + a.sizeBytes, 0),
    [selectedApps],
  );

  const animateRemoveAndReload = useCallback(
    (ids: string[]) => {
      if (ids.length === 0) {
        return;
      }
      const idSet = new Set(ids);
      setRemovingIds((prev) => {
        const next = new Set(prev);
        for (const id of ids) {
          next.add(id);
        }
        return next;
      });
      setSelectedIds((prev) => {
        const next = new Set(prev);
        for (const id of ids) {
          next.delete(id);
        }
        return next;
      });

      const delayMs = prefersReducedMotion() ? 0 : 250;
      window.setTimeout(() => {
        setApps((prev) => prev.filter((a) => !idSet.has(a.id)));
        setRemovingIds((prev) => {
          const next = new Set(prev);
          for (const id of ids) {
            next.delete(id);
          }
          return next;
        });
        setActiveAppId((prev) => {
          if (prev && idSet.has(prev)) {
            setInspectorOpen(false);
            return null;
          }
          return prev;
        });
        void loadAll(settings.showSystemApps, false);
      }, delayMs);
    },
    [loadAll, settings.showSystemApps],
  );

  const handleSort = (field: SortField) => {
    const nextDir: SortDirection =
      sortField === field && sortDirection === 'ascending'
        ? 'descending'
        : field === 'sizeBytes' && sortField !== field
          ? 'descending'
          : 'ascending';
    setSortField(field);
    setSortDirection(nextDir);

    const colName =
      field === 'name'
        ? t.table.colName
        : field === 'publisher'
          ? t.table.colPublisher
          : field === 'version'
            ? t.table.colVersion
            : field === 'sizeBytes'
              ? t.table.colSize
              : t.table.colDate;
    setTableStatus(
      interpolate(t.table.sortedStatus, {
        column: colName,
        direction: nextDir === 'ascending' ? t.table.asc : t.table.desc,
        count: visibleApps.length,
      }),
    );
  };

  const handleToggleSelect = (id: string) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  };

  const handleToggleSelectAll = () => {
    const allVisibleSelected =
      visibleApps.length > 0 && visibleApps.every((a) => selectedIds.has(a.id));
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (allVisibleSelected) {
        for (const app of visibleApps) {
          next.delete(app.id);
        }
      } else {
        for (const app of visibleApps) {
          next.add(app.id);
        }
      }
      return next;
    });
  };

  const handleUpdateSettings = async (next: AppSettings) => {
    const prevShowSys = settings.showSystemApps;
    setSettings(next);
    try {
      await bridge.updateSettings(next);
      pushToast(tRef.current.settings.savedToast, 'success');
      if (prevShowSys !== next.showSystemApps) {
        await loadAll(next.showSystemApps, false);
      }
    } catch (err) {
      pushToast(
        interpolate(tRef.current.toast.actionError, {
          error: err instanceof Error ? err.message : String(err),
        }),
        'error',
      );
    }
  };

  const handleOpenFolder = async (path: string) => {
    try {
      await bridge.openPathInFileManager(path);
    } catch (err) {
      pushToast(
        interpolate(tRef.current.toast.openFolderError, {
          error: err instanceof Error ? err.message : String(err),
        }),
        'error',
      );
    }
  };

  const handleBatchRemoveBroken = async () => {
    const targets = selectedApps.filter((a) => a.isBroken);
    if (targets.length === 0) {
      return;
    }
    try {
      const res = await bridge.removeBrokenEntries(
        targets,
        settings.preferTrash,
        settings.autoBackup,
        settings.dryRunMode,
      );
      setBatchMode(false);
      pushToast(
        interpolate(tRef.current.toast.brokenCleaned, { count: res.cleanedCount }),
        res.dryRun ? 'warning' : 'success',
      );
      if (res.dryRun) {
        setSelectedIds(new Set());
        await loadAll(settings.showSystemApps, false);
      } else {
        animateRemoveAndReload(targets.map((a) => a.id));
      }
    } catch (err) {
      pushToast(
        interpolate(tRef.current.toast.actionError, {
          error: err instanceof Error ? err.message : String(err),
        }),
        'error',
      );
    }
  };

  const handleExportLogs = () => {
    const blob = new Blob([JSON.stringify(logs, null, 2)], {
      type: 'application/json',
    });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `aether-uninstall-logs-${new Date().toISOString().slice(0, 10)}.json`;
    link.click();
    URL.revokeObjectURL(url);
    pushToast(tRef.current.toast.exported, 'success');
  };

  const handleClearLogs = async () => {
    await bridge.clearOperationLogs();
    setLogs([]);
    pushToast(tRef.current.toast.logsCleared, 'info');
  };

  const handleRestoreBackup = async (backupId: string) => {
    try {
      const res = await bridge.restoreBackup(backupId);
      pushToast(
        interpolate(tRef.current.logs.restoreOk, {
          ok: res.restoredCount,
          skip: res.skippedCount,
          fail: res.failedItems.length,
        }),
        res.failedItems.length === 0 ? 'success' : 'warning',
      );
      await loadAll(settings.showSystemApps, false);
    } catch (err) {
      pushToast(
        interpolate(tRef.current.toast.actionError, {
          error: err instanceof Error ? err.message : String(err),
        }),
        'error',
      );
    }
  };

  const handleDeleteBackup = async (backupId: string) => {
    await bridge.deleteBackup(backupId);
    setBackups((prev) => prev.filter((b) => b.id !== backupId));
    pushToast(tRef.current.toast.backupDeleted, 'info');
  };

  const handleCreateDemo = async () => {
    setDemoBusy(true);
    try {
      const res = await bridge.createDemoTestApps();
      pushToast(
        interpolate(tRef.current.demo.createdToast, { count: res.affectedCount }),
        'success',
      );
      await loadAll(settings.showSystemApps, false);
    } catch (err) {
      pushToast(
        interpolate(tRef.current.toast.actionError, {
          error: err instanceof Error ? err.message : String(err),
        }),
        'error',
      );
    } finally {
      setDemoBusy(false);
    }
  };

  const handleCleanupDemo = async () => {
    setDemoBusy(true);
    try {
      await bridge.cleanupDemoTestApps();
      setSelectedIds(new Set());
      setInspectorOpen(false);
      setActiveAppId(null);
      pushToast(tRef.current.demo.clearedToast, 'info');
      await loadAll(settings.showSystemApps, false);
    } catch (err) {
      pushToast(
        interpolate(tRef.current.toast.actionError, {
          error: err instanceof Error ? err.message : String(err),
        }),
        'error',
      );
    } finally {
      setDemoBusy(false);
    }
  };

  const showListStage = section === 'apps' || section === 'broken' || section === 'demo';

  return (
    <div className="app-shell">
      <Sidebar
        activeSection={section}
        onSelectSection={(next) => {
          setSection(next);
          setSelectedIds(new Set());
          setBatchMode(false);
          if (next === 'logs' || next === 'settings') {
            setInspectorOpen(false);
          }
        }}
        totalApps={realApps.length}
        brokenCount={brokenCount}
        demoCount={demoApps.length}
        totalBytes={totalBytes}
        platformOs={systemInfo?.os ?? 'linux'}
        platformArch={systemInfo?.arch ?? 'x86_64'}
        activeSource={sourceFilter}
        onSelectSource={setSourceFilter}
        availableSources={availableSources}
        showSystemApps={settings.showSystemApps}
        onToggleShowSystemApps={() =>
          void handleUpdateSettings({
            ...settings,
            showSystemApps: !settings.showSystemApps,
          })
        }
        isPreview={isPreview}
        updateInfo={updateInfo}
        onOpenUpdateModal={() => setUpdateModalOpen(true)}
      />

      <main className="main-pane">
        {updateInfo?.hasUpdate && !updateBannerDismissed && (
          <div className="update-banner" role="status">
            <div className="update-banner-copy">
              <ArrowUpCircle size={16} aria-hidden="true" />
              <span>
                {interpolate(t.updates.bannerMessage, {
                  current: updateInfo.currentVersion,
                  latest: updateInfo.latestVersion,
                })}
              </span>
            </div>
            <div className="update-banner-actions">
              <button
                type="button"
                className="btn btn-sm"
                onClick={() => {
                  setUpdateAutoStart(false);
                  setUpdateModalOpen(true);
                }}
              >
                {t.updates.viewNotes}
              </button>
              <button
                type="button"
                className="btn btn-primary btn-sm"
                onClick={() => {
                  setUpdateAutoStart(true);
                  setUpdateModalOpen(true);
                }}
              >
                <Download size={13} aria-hidden="true" />
                <span>{t.updates.updateNow}</span>
              </button>
              <button
                type="button"
                className="btn btn-ghost btn-icon btn-sm"
                aria-label={t.updates.dismissBanner}
                onClick={() => setUpdateBannerDismissed(true)}
              >
                <X size={14} aria-hidden="true" />
              </button>
            </div>
          </div>
        )}

        {settings.dryRunMode && (
          <div className="mode-banner" role="status">
            <Info size={15} aria-hidden="true" />
            <span>{t.dryRunBanner}</span>
          </div>
        )}

        <Toolbar
          section={section}
          query={query}
          onQueryChange={setQuery}
          searchRef={searchRef}
          quickFilter={quickFilter}
          onQuickFilterChange={setQuickFilter}
          onRefresh={() => void loadAll(settings.showSystemApps, true)}
          loading={loading}
          effectiveScheme={effectiveScheme}
          onToggleTheme={toggleQuickTheme}
          selectedCount={selectedIds.size}
          selectedBytes={selectedBytes}
          onBatchUninstall={() => setUninstallTargets(selectedApps)}
          onBatchRemoveBroken={() => void handleBatchRemoveBroken()}
          onClearSelection={() => {
            setSelectedIds(new Set());
            setBatchMode(false);
          }}
        />

        <div className="workspace-stage">
          <div
            className={`workspace-content scroller${showListStage ? ' list-mode' : ''}`}
          >
            {section === 'demo' && (
              <div className="demo-banner">
                <div className="demo-banner-copy">
                  <div className="demo-banner-title">
                    <FlaskConical size={16} aria-hidden="true" />
                    <span>{t.demo.bannerTitle}</span>
                  </div>
                  <p className="demo-banner-desc">{t.demo.bannerDesc}</p>
                </div>
                <div className="demo-banner-actions">
                  <button
                    type="button"
                    className="btn btn-primary"
                    disabled={demoBusy}
                    onClick={() => void handleCreateDemo()}
                  >
                    <FlaskConical size={14} aria-hidden="true" />
                    <span>{demoBusy ? t.demo.creating : t.demo.createBtn}</span>
                  </button>
                  <button
                    type="button"
                    className="btn btn-danger-ghost"
                    disabled={demoBusy || demoApps.length === 0}
                    onClick={() => void handleCleanupDemo()}
                  >
                    <Trash2 size={14} aria-hidden="true" />
                    <span>{demoBusy ? t.demo.clearing : t.demo.clearBtn}</span>
                  </button>
                </div>
              </div>
            )}

            {showListStage && (
              <AppTable
                apps={visibleApps}
                icons={icons}
                selectedIds={selectedIds}
                activeAppId={inspectorOpen ? (effectiveActiveApp?.id ?? null) : activeAppId}
                removingIds={removingIds}
                batchMode={batchMode}
                sortField={sortField}
                sortDirection={sortDirection}
                onSort={handleSort}
                onToggleBatchMode={() => {
                  setBatchMode((prev) => {
                    if (prev) {
                      setSelectedIds(new Set());
                    }
                    return !prev;
                  });
                }}
                onToggleSelect={handleToggleSelect}
                onToggleSelectAll={handleToggleSelectAll}
                onActivateRow={(app) => {
                  setActiveAppId(app.id);
                  setInspectorOpen(true);
                }}
                statusMessage={tableStatus}
                isBrokenView={section === 'broken'}
                isDemoView={section === 'demo'}
              />
            )}

            {section === 'logs' && (
              <BackupsLogsView
                logs={logs}
                backups={backups}
                onClearLogs={handleClearLogs}
                onRestoreBackup={handleRestoreBackup}
                onDeleteBackup={handleDeleteBackup}
                onExportLogs={handleExportLogs}
              />
            )}

            {section === 'settings' && (
              <SettingsView
                settings={settings}
                onUpdateSettings={(next) => void handleUpdateSettings(next)}
                themeMode={themeMode}
                systemScheme={systemScheme}
                onThemeChange={setTheme}
                systemInfo={systemInfo}
                updateInfo={updateInfo}
                checkingUpdates={checkingUpdates}
                updateMessage={updateMessage}
                onCheckUpdates={() => void handleCheckUpdates(false)}
                onOpenUpdateModal={() => {
                  setUpdateAutoStart(false);
                  setUpdateModalOpen(true);
                }}
                onStartUpdateNow={() => {
                  setUpdateAutoStart(true);
                  setUpdateModalOpen(true);
                }}
              />
            )}
          </div>

          {showListStage && (
            <AppInspector
              open={inspectorOpen}
              app={effectiveActiveApp}
              iconUrl={effectiveActiveApp ? icons[effectiveActiveApp.id] : undefined}
              onClose={() => {
                setInspectorOpen(false);
                setActiveAppId(null);
              }}
              onUninstall={(app) => setUninstallTargets([app])}
              onScanLeftovers={(app) => setLeftoverApp(app)}
              onForceRemove={(app) => setForceRemoveApp(app)}
              onOpenFolder={(path) => void handleOpenFolder(path)}
            />
          )}
        </div>
      </main>

      <UninstallModal
        apps={uninstallTargets}
        icons={icons}
        settings={settings}
        onUpdateSettings={(next) => void handleUpdateSettings(next)}
        onClose={() => setUninstallTargets(null)}
        onSwitchToForceRemove={(app) => {
          setUninstallTargets(null);
          setForceRemoveApp(app);
        }}
        onCompleted={(removedIds, lastApp, openLeftovers) => {
          if (removedIds.length > 0) {
            animateRemoveAndReload(removedIds);
          } else {
            void Promise.all([
              bridge.listOperationLogs(),
              bridge.listBackups(),
            ]).then(([logList, backupList]) => {
              setLogs(logList);
              setBackups(backupList);
            });
          }
          if (openLeftovers && lastApp) {
            setUninstallTargets(null);
            setLeftoverApp(lastApp);
          }
        }}
      />

      <LeftoverModal
        app={leftoverApp}
        settings={settings}
        onClose={() => setLeftoverApp(null)}
        onCleaned={() => {
          void Promise.all([
            bridge.listOperationLogs(),
            bridge.listBackups(),
          ]).then(([logList, backupList]) => {
            setLogs(logList);
            setBackups(backupList);
          });
        }}
      />

      <ForceRemoveModal
        app={forceRemoveApp}
        settings={settings}
        onClose={() => setForceRemoveApp(null)}
        onRemoved={(removedId) => {
          animateRemoveAndReload([removedId]);
        }}
      />

      <UpdateModal
        open={updateModalOpen}
        info={updateInfo}
        autoStart={updateAutoStart}
        onAutoStartConsumed={() => setUpdateAutoStart(false)}
        onClose={() => {
          setUpdateAutoStart(false);
          setUpdateModalOpen(false);
        }}
      />

      <ToastRegion
        toasts={toasts}
        onDismiss={dismissToast}
        announcement={announcement}
      />
    </div>
  );
}
export default App;
