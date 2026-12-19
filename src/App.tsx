import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Info } from 'lucide-react';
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
import { sortApps } from './lib/format';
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

export function App() {
  const { locale, t } = useI18n();
  const tRef = useRef(t);
  tRef.current = t;

  const { mode: themeMode, systemScheme, effectiveScheme, setTheme, toggleQuickTheme } =
    useTheme();

  const [section, setSection] = useState<NavSection>('apps');
  const [apps, setApps] = useState<InstalledApp[]>([]);
  const [icons, setIcons] = useState<Record<string, string>>({});
  const requestedIconsRef = useRef<Set<string>>(new Set());

  const [logs, setLogs] = useState<OperationLogEntry[]>([]);
  const [backups, setBackups] = useState<BackupRecord[]>([]);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [systemInfo, setSystemInfo] = useState<SystemInfo | null>(null);
  const [loading, setLoading] = useState(true);

  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [updateModalOpen, setUpdateModalOpen] = useState(false);
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [updateMessage, setUpdateMessage] = useState<string | null>(null);

  const [query, setQuery] = useState('');
  const [quickFilter, setQuickFilter] = useState<QuickFilter>('all');
  const [sourceFilter, setSourceFilter] = useState<AppSource | 'all'>('all');
  const [sortField, setSortField] = useState<SortField>('sizeBytes');
  const [sortDirection, setSortDirection] = useState<SortDirection>('descending');
  const [tableStatus, setTableStatus] = useState('');

  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [activeAppId, setActiveAppId] = useState<string | null>(null);

  const [uninstallTargets, setUninstallTargets] = useState<InstalledApp[] | null>(null);
  const [leftoverApp, setLeftoverApp] = useState<InstalledApp | null>(null);
  const [forceRemoveApp, setForceRemoveApp] = useState<InstalledApp | null>(null);

  const [toasts, setToasts] = useState<ToastMessage[]>([]);
  const [announcement, setAnnouncement] = useState('');
  const searchRef = useRef<HTMLInputElement | null>(null);
  const isPreview = !isTauriRuntime();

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
        const [appList, logList, backupList] = await Promise.all([
          bridge.listInstalledApps(includeSystem),
          bridge.listOperationLogs(),
          bridge.listBackups(),
        ]);
        setApps(appList);
        setLogs(logList);
        setBackups(backupList);
        setActiveAppId((prev) =>
          prev && appList.some((a) => a.id === prev) ? prev : appList[0]?.id ?? null,
        );
        if (notify) {
          pushToast(
            interpolate(tRef.current.toast.refreshed, { count: appList.length }),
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

  // Lazy batched native icon extraction so the app list renders instantaneously.
  useEffect(() => {
    const missing = apps.filter((app) => !requestedIconsRef.current.has(app.id));
    if (missing.length === 0) {
      return;
    }
    for (const app of missing) {
      requestedIconsRef.current.add(app.id);
    }

    let cancelled = false;
    const loadBatches = async () => {
      for (let i = 0; i < missing.length; i += ICON_BATCH_SIZE) {
        if (cancelled) {
          return;
        }
        const slice = missing.slice(i, i + ICON_BATCH_SIZE).map((app) => ({
          id: app.id,
          iconSource: app.iconSource ?? null,
          installLocation: app.installLocation ?? null,
          uninstallCommand: app.uninstallCommand ?? null,
        }));
        try {
          const batchIcons = await bridge.getAppIcons(slice);
          if (!cancelled && Object.keys(batchIcons).length > 0) {
            setIcons((prev) => ({ ...prev, ...batchIcons }));
          }
        } catch {
          // Graceful fallback to monogram glyphs on extraction errors.
        }
      }
    };

    void loadBatches();
    return () => {
      cancelled = true;
    };
  }, [apps]);

  // Keyboard shortcut: `/` focuses the search box when no modal or input is focused
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== '/' || event.metaKey || event.ctrlKey || event.altKey) {
        return;
      }
      const target = event.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable)
      ) {
        return;
      }
      if (document.querySelector('dialog[open]')) {
        return;
      }
      if (section === 'apps' || section === 'broken') {
        event.preventDefault();
        searchRef.current?.focus();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [section]);

  // Keep document title updated with current view and locale
  useEffect(() => {
    const viewLabel =
      section === 'broken'
        ? t.header.brokenTitle
        : section === 'logs'
          ? t.header.logsTitle
          : section === 'settings'
            ? t.header.settingsTitle
            : t.header.appsTitle;
    document.title = `${viewLabel} | ${t.appName}`;
  }, [section, t]);

  const brokenCount = useMemo(
    () => apps.filter((a) => a.isBroken).length,
    [apps],
  );
  const totalBytes = useMemo(
    () => apps.reduce((sum, a) => sum + a.sizeBytes, 0),
    [apps],
  );
  const availableSources = useMemo(() => {
    const counts = new Map<AppSource, number>();
    for (const app of apps) {
      counts.set(app.source, (counts.get(app.source) ?? 0) + 1);
    }
    return Array.from(counts.entries())
      .map(([source, count]) => ({ source, count }))
      .sort((a, b) => b.count - a.count);
  }, [apps]);

  const visibleApps = useMemo(() => {
    const trimmedQuery = query.trim().toLowerCase();
    const filtered = apps.filter((app) => {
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
  }, [apps, section, sourceFilter, quickFilter, query, sortField, sortDirection, locale]);

  const activeApp = useMemo(
    () => visibleApps.find((a) => a.id === activeAppId) ?? visibleApps[0] ?? null,
    [visibleApps, activeAppId],
  );

  const selectedApps = useMemo(
    () => apps.filter((a) => selectedIds.has(a.id)),
    [apps, selectedIds],
  );
  const selectedBytes = useMemo(
    () => selectedApps.reduce((sum, a) => sum + a.sizeBytes, 0),
    [selectedApps],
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
      setSelectedIds(new Set());
      pushToast(
        interpolate(tRef.current.toast.brokenCleaned, { count: res.cleanedCount }),
        res.dryRun ? 'warning' : 'success',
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

  const showInspector = section === 'apps' || section === 'broken';

  return (
    <div className={`app-shell${showInspector ? ' with-inspector' : ''}`}>
      <Sidebar
        activeSection={section}
        onSelectSection={(next) => {
          setSection(next);
          setSelectedIds(new Set());
        }}
        totalApps={apps.length}
        brokenCount={brokenCount}
        totalBytes={totalBytes}
        platformOs={systemInfo?.os ?? 'linux'}
        platformArch={systemInfo?.arch ?? 'x86_64'}
        activeSource={sourceFilter}
        onSelectSource={setSourceFilter}
        availableSources={availableSources}
        isPreview={isPreview}
        updateInfo={updateInfo}
        onOpenUpdateModal={() => setUpdateModalOpen(true)}
      />

      <main className="main-pane">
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
          onClearSelection={() => setSelectedIds(new Set())}
        />

        <div
          className={`workspace-content scroller${showInspector ? ' table-mode' : ''}`}
        >
          {showInspector && (
            <AppTable
              apps={visibleApps}
              icons={icons}
              selectedIds={selectedIds}
              activeAppId={activeApp?.id ?? null}
              sortField={sortField}
              sortDirection={sortDirection}
              onSort={handleSort}
              onToggleSelect={handleToggleSelect}
              onToggleSelectAll={handleToggleSelectAll}
              onActivateRow={(app) => setActiveAppId(app.id)}
              onUninstall={(app) => setUninstallTargets([app])}
              onScanLeftovers={(app) => setLeftoverApp(app)}
              onForceRemove={(app) => setForceRemoveApp(app)}
              statusMessage={tableStatus}
              isBrokenView={section === 'broken'}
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
              onOpenUpdateModal={() => setUpdateModalOpen(true)}
            />
          )}
        </div>
      </main>

      {showInspector && (
        <AppInspector
          app={activeApp}
          iconUrl={activeApp ? icons[activeApp.id] : undefined}
          onUninstall={(app) => setUninstallTargets([app])}
          onScanLeftovers={(app) => setLeftoverApp(app)}
          onForceRemove={(app) => setForceRemoveApp(app)}
          onOpenFolder={(path) => void handleOpenFolder(path)}
        />
      )}

      <UninstallModal
        apps={uninstallTargets}
        settings={settings}
        onClose={() => setUninstallTargets(null)}
        onCompleted={(removedIds, lastApp, openLeftovers) => {
          if (removedIds.length > 0) {
            setSelectedIds((prev) => {
              const next = new Set(prev);
              for (const id of removedIds) {
                next.delete(id);
              }
              return next;
            });
            void loadAll(settings.showSystemApps, false);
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
          setSelectedIds((prev) => {
            const next = new Set(prev);
            next.delete(removedId);
            return next;
          });
          void loadAll(settings.showSystemApps, false);
        }}
      />

      <UpdateModal
        open={updateModalOpen}
        info={updateInfo}
        onClose={() => setUpdateModalOpen(false)}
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
