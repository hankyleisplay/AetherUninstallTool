import { invoke } from '@tauri-apps/api/core';
import type {
  AppSettings,
  BackupRecord,
  BatchUninstallResult,
  CleanLeftoversRequest,
  CleanLeftoversResult,
  ForceRemoveRequest,
  ForceRemoveResult,
  InstalledApp,
  LeftoverItem,
  OperationLogEntry,
  RestoreBackupResult,
  SystemInfo,
  UninstallOptions,
  UninstallResult,
} from '../types';

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

const INITIAL_MOCK_APPS: InstalledApp[] = [
  {
    id: 'flatpak:org.blender.Blender',
    name: 'Blender',
    publisher: 'Blender Foundation',
    version: '4.3.0',
    installDate: '2026-10-12',
    sizeBytes: 1_480_000_000,
    source: 'flatpak',
    installLocation: '/var/lib/flatpak/app/org.blender.Blender',
    uninstallCommand: 'flatpak uninstall -y org.blender.Blender',
    quietUninstallCommand: 'flatpak uninstall -y --noninteractive org.blender.Blender',
    registryKey: null,
    bundleOrPackageId: 'org.blender.Blender',
    desktopFile: null,
    isSystem: false,
    isBroken: false,
    brokenReason: null,
    platform: 'linux',
  },
  {
    id: 'deb:code',
    name: 'Visual Studio Code',
    publisher: 'Microsoft Corporation',
    version: '1.96.2',
    installDate: '2026-11-04',
    sizeBytes: 412_500_000,
    source: 'debPackage',
    installLocation: '/usr/share/code',
    uninstallCommand: 'pkexec apt-get remove -y code',
    quietUninstallCommand: 'pkexec apt-get purge -y code',
    registryKey: null,
    bundleOrPackageId: 'code',
    desktopFile: '/usr/share/applications/code.desktop',
    isSystem: false,
    isBroken: false,
    brokenReason: null,
    platform: 'linux',
  },
  {
    id: 'macapp:/Applications/Figma.app',
    name: 'Figma Desktop',
    publisher: 'Figma, Inc.',
    version: '124.8.1',
    installDate: '2026-09-21',
    sizeBytes: 318_000_000,
    source: 'homebrewCask',
    installLocation: '/Applications/Figma.app',
    uninstallCommand: 'brew uninstall --cask figma',
    quietUninstallCommand: 'brew uninstall --cask --zap figma',
    registryKey: null,
    bundleOrPackageId: 'com.figma.Desktop',
    desktopFile: null,
    isSystem: false,
    isBroken: false,
    brokenReason: null,
    platform: 'macos',
  },
  {
    id: 'win32:obsidian',
    name: 'Obsidian',
    publisher: 'Dynalist Inc.',
    version: '1.7.7',
    installDate: '2026-11-18',
    sizeBytes: 248_900_000,
    source: 'win32',
    installLocation: 'C:\\Users\\Demo\\AppData\\Local\\Programs\\Obsidian',
    uninstallCommand: '"C:\\Users\\Demo\\AppData\\Local\\Programs\\Obsidian\\Uninstall Obsidian.exe" /currentuser',
    quietUninstallCommand: '"C:\\Users\\Demo\\AppData\\Local\\Programs\\Obsidian\\Uninstall Obsidian.exe" /S',
    registryKey: 'HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Obsidian',
    bundleOrPackageId: 'Obsidian',
    desktopFile: null,
    isSystem: false,
    isBroken: false,
    brokenReason: null,
    platform: 'windows',
  },
  {
    id: 'appimage:/home/demo/Applications/Krita.AppImage',
    name: 'Krita',
    publisher: 'KDE Community',
    version: '5.2.6',
    installDate: '2026-08-14',
    sizeBytes: 184_200_000,
    source: 'appImage',
    installLocation: '/home/demo/Applications/Krita.AppImage',
    uninstallCommand: null,
    quietUninstallCommand: null,
    registryKey: null,
    bundleOrPackageId: 'org.kde.krita',
    desktopFile: '/home/demo/.local/share/applications/krita.desktop',
    isSystem: false,
    isBroken: false,
    brokenReason: null,
    platform: 'linux',
  },
  {
    id: 'snap:spotify',
    name: 'Spotify',
    publisher: 'Spotify AB',
    version: '1.2.50',
    installDate: '2026-07-02',
    sizeBytes: 365_000_000,
    source: 'snap',
    installLocation: '/snap/spotify',
    uninstallCommand: 'pkexec snap remove spotify',
    quietUninstallCommand: 'pkexec snap remove --purge spotify',
    registryKey: null,
    bundleOrPackageId: 'spotify',
    desktopFile: null,
    isSystem: false,
    isBroken: false,
    brokenReason: null,
    platform: 'linux',
  },
  {
    id: 'msi:7zip',
    name: '7-Zip',
    publisher: 'Igor Pavlov',
    version: '24.09',
    installDate: '2026-03-10',
    sizeBytes: 5_840_000,
    source: 'msi',
    installLocation: 'C:\\Program Files\\7-Zip',
    uninstallCommand: 'MsiExec.exe /I{23170F69-40C1-2702-2409-000001000000}',
    quietUninstallCommand: 'MsiExec.exe /X{23170F69-40C1-2702-2409-000001000000} /qn',
    registryKey: 'HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\7-Zip',
    bundleOrPackageId: '{23170F69-40C1-2702-2409-000001000000}',
    desktopFile: null,
    isSystem: false,
    isBroken: false,
    brokenReason: null,
    platform: 'windows',
  },
  {
    id: 'desktop:/home/demo/.local/share/applications/legacy-player.desktop',
    name: 'Legacy Audio Player',
    publisher: 'Local',
    version: '0.9.4',
    installDate: '2025-12-01',
    sizeBytes: 42_000_000,
    source: 'desktopEntry',
    installLocation: '/opt/legacy-player',
    uninstallCommand: null,
    quietUninstallCommand: null,
    registryKey: null,
    bundleOrPackageId: 'legacy-player',
    desktopFile: '/home/demo/.local/share/applications/legacy-player.desktop',
    isSystem: false,
    isBroken: true,
    brokenReason: 'Target executable missing: /opt/legacy-player/bin/player',
    platform: 'linux',
  },
  {
    id: 'deb:gnome-system-monitor',
    name: 'System Monitor',
    publisher: 'Ubuntu Developers',
    version: '46.0',
    installDate: '2026-01-15',
    sizeBytes: 12_400_000,
    source: 'debPackage',
    installLocation: '/usr/bin',
    uninstallCommand: 'pkexec apt-get remove -y gnome-system-monitor',
    quietUninstallCommand: 'pkexec apt-get purge -y gnome-system-monitor',
    registryKey: null,
    bundleOrPackageId: 'gnome-system-monitor',
    desktopFile: '/usr/share/applications/gnome-system-monitor.desktop',
    isSystem: true,
    isBroken: false,
    brokenReason: null,
    platform: 'linux',
  },
];

function buildMockLeftovers(app: InstalledApp): LeftoverItem[] {
  const slug = app.name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
  const pkg = app.bundleOrPackageId ?? slug;
  return [
    {
      id: `${app.id}-cache`,
      path: `~/.cache/${slug}`,
      kind: 'cache',
      risk: 'safe',
      sizeBytes: Math.round(Math.max(app.sizeBytes * 0.14, 18_000_000)),
      reason: 'User cache (~/.cache) (Exact application name match)',
      selectedByDefault: true,
    },
    {
      id: `${app.id}-config`,
      path: `~/.config/${pkg}`,
      kind: 'config',
      risk: 'caution',
      sizeBytes: 4_250_000,
      reason: 'User config (~/.config) (Exact package/bundle identifier match)',
      selectedByDefault: true,
    },
    {
      id: `${app.id}-shared`,
      path: `~/.local/share/${slug}-workspace`,
      kind: 'directory',
      risk: 'high',
      sizeBytes: 12_800_000,
      reason: 'User data (~/.local/share) (Application name match)',
      selectedByDefault: false,
    },
  ];
}

interface MockState {
  apps: InstalledApp[];
  logs: OperationLogEntry[];
  backups: BackupRecord[];
  settings: AppSettings;
}

function createInitialMockState(): MockState {
  return {
    apps: INITIAL_MOCK_APPS.map((a) => ({ ...a })),
    logs: [
      {
        id: 'log-seed-1',
        timestamp: '2026-12-18T14:22:00Z',
        action: 'cleanLeftovers',
        appName: 'Discord',
        status: 'success',
        freedBytes: 142_600_000,
        itemCount: 3,
        backupId: 'bkp-seed-discord',
        message: 'Cleaned: 3, Failed: 0',
      },
    ],
    backups: [
      {
        id: 'bkp-seed-discord',
        createdAt: '2026-12-18T14:21:54Z',
        appName: 'Discord',
        action: 'cleanLeftovers',
        itemCount: 2,
        totalSizeBytes: 6_420_000,
        items: [
          {
            originalPath: '~/.config/discord',
            storedRelPath: 'payload/0_discord',
            kind: 'config',
            sizeBytes: 6_400_000,
            metadataOnly: false,
          },
          {
            originalPath: '~/.local/share/applications/discord.desktop',
            storedRelPath: 'payload/1_discord.desktop',
            kind: 'shortcut',
            sizeBytes: 20_000,
            metadataOnly: false,
          },
        ],
      },
    ],
    settings: {
      preferTrash: true,
      autoBackup: true,
      autoScanLeftovers: true,
      showSystemApps: false,
      dryRunMode: false,
    },
  };
}

let mockState: MockState = createInitialMockState();

export function resetMockBridgeState(): void {
  mockState = createInitialMockState();
}

function pushMockLog(entry: Omit<OperationLogEntry, 'id' | 'timestamp'>): void {
  mockState.logs.unshift({
    id: `log-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
    timestamp: new Date().toISOString(),
    ...entry,
  });
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

export const bridge = {
  async getSystemInfo(): Promise<SystemInfo> {
    if (isTauriRuntime()) {
      return invoke<SystemInfo>('get_system_info');
    }
    return {
      os: 'linux',
      arch: 'x86_64',
      appVersion: '0.1.0',
      backupDir: '~/.local/share/aetheruninstalltool/backups',
      logFile: '~/.local/share/aetheruninstalltool/logs.jsonl',
    };
  },

  async listInstalledApps(includeSystem: boolean): Promise<InstalledApp[]> {
    if (isTauriRuntime()) {
      return invoke<InstalledApp[]>('list_installed_apps', { includeSystem });
    }
    return mockState.apps.filter((app) => includeSystem || !app.isSystem);
  },

  async scanLeftovers(app: InstalledApp): Promise<LeftoverItem[]> {
    if (isTauriRuntime()) {
      return invoke<LeftoverItem[]>('scan_leftovers', { app });
    }
    await delay(120);
    return buildMockLeftovers(app);
  },

  async uninstallApp(app: InstalledApp, options: UninstallOptions): Promise<UninstallResult> {
    if (isTauriRuntime()) {
      return invoke<UninstallResult>('uninstall_app', { app, options });
    }
    await delay(180);
    if (!options.dryRun) {
      mockState.apps = mockState.apps.filter((item) => item.id !== app.id);
    }
    const res: UninstallResult = {
      appId: app.id,
      appName: app.name,
      success: true,
      exitCode: 0,
      message: options.dryRun
        ? `Simulated uninstall of ${app.name}`
        : `Successfully uninstalled ${app.name}`,
      stdout: '',
      stderr: '',
      dryRun: options.dryRun,
    };
    pushMockLog({
      action: 'uninstall',
      appName: app.name,
      status: options.dryRun ? 'simulated' : 'success',
      freedBytes: app.sizeBytes,
      itemCount: 1,
      backupId: null,
      message: res.message,
    });
    return res;
  },

  async batchUninstall(
    apps: InstalledApp[],
    options: UninstallOptions,
  ): Promise<BatchUninstallResult> {
    if (isTauriRuntime()) {
      return invoke<BatchUninstallResult>('batch_uninstall', { apps, options });
    }
    await delay(240);
    const ids = new Set(apps.map((a) => a.id));
    if (!options.dryRun) {
      mockState.apps = mockState.apps.filter((item) => !ids.has(item.id));
    }
    const freedBytes = apps.reduce((sum, a) => sum + a.sizeBytes, 0);
    const results: UninstallResult[] = apps.map((app) => ({
      appId: app.id,
      appName: app.name,
      success: true,
      exitCode: 0,
      message: options.dryRun
        ? `Simulated uninstall of ${app.name}`
        : `Successfully uninstalled ${app.name}`,
      stdout: '',
      stderr: '',
      dryRun: options.dryRun,
    }));
    pushMockLog({
      action: 'batchUninstall',
      appName: `${apps.length} apps`,
      status: options.dryRun ? 'simulated' : 'success',
      freedBytes,
      itemCount: apps.length,
      backupId: null,
      message: `Succeeded: ${apps.length}, Failed: 0`,
    });
    return {
      results,
      succeeded: apps.length,
      failed: 0,
      freedBytes,
      backupId: null,
    };
  },

  async cleanLeftovers(request: CleanLeftoversRequest): Promise<CleanLeftoversResult> {
    if (isTauriRuntime()) {
      return invoke<CleanLeftoversResult>('clean_leftovers', { request });
    }
    await delay(160);
    const freedBytes = request.items.reduce((sum, item) => sum + item.sizeBytes, 0);
    let backupId: string | null = null;
    if (request.createBackup && !request.dryRun && request.items.length > 0) {
      backupId = `bkp-${Date.now()}`;
      mockState.backups.unshift({
        id: backupId,
        createdAt: new Date().toISOString(),
        appName: request.appName,
        action: 'cleanLeftovers',
        itemCount: request.items.length,
        totalSizeBytes: freedBytes,
        items: request.items.map((item) => ({
          originalPath: item.path,
          storedRelPath: `payload/${item.id}`,
          kind: item.kind,
          sizeBytes: item.sizeBytes,
          metadataOnly: false,
        })),
      });
    }
    pushMockLog({
      action: 'cleanLeftovers',
      appName: request.appName,
      status: request.dryRun ? 'simulated' : 'success',
      freedBytes,
      itemCount: request.items.length,
      backupId,
      message: `Cleaned: ${request.items.length}, Failed: 0`,
    });
    return {
      cleanedCount: request.items.length,
      failedItems: [],
      freedBytes,
      backupId,
      dryRun: request.dryRun,
    };
  },

  async forceRemoveApp(request: ForceRemoveRequest): Promise<ForceRemoveResult> {
    if (isTauriRuntime()) {
      return invoke<ForceRemoveResult>('force_remove_app', { request });
    }
    await delay(200);
    const removedPaths = [
      ...(request.app.desktopFile ? [request.app.desktopFile] : []),
      ...(request.app.installLocation ? [request.app.installLocation] : []),
      ...request.leftovers.map((item) => item.path),
    ];
    const freedBytes =
      request.app.sizeBytes + request.leftovers.reduce((sum, item) => sum + item.sizeBytes, 0);
    let backupId: string | null = null;
    if (!request.dryRun) {
      mockState.apps = mockState.apps.filter((a) => a.id !== request.app.id);
      if (request.createBackup) {
        backupId = `bkp-${Date.now()}`;
        mockState.backups.unshift({
          id: backupId,
          createdAt: new Date().toISOString(),
          appName: request.app.name,
          action: request.app.isBroken ? 'removeBroken' : 'forceRemove',
          itemCount: removedPaths.length,
          totalSizeBytes: freedBytes,
          items: removedPaths.map((p, idx) => ({
            originalPath: p,
            storedRelPath: `payload/${idx}`,
            kind: 'directory',
            sizeBytes: 0,
            metadataOnly: false,
          })),
        });
      }
    }
    pushMockLog({
      action: request.app.isBroken ? 'removeBroken' : 'forceRemove',
      appName: request.app.name,
      status: request.dryRun ? 'simulated' : 'success',
      freedBytes,
      itemCount: removedPaths.length,
      backupId,
      message: `Removed: ${removedPaths.length}, Failed: 0`,
    });
    return {
      appId: request.app.id,
      appName: request.app.name,
      removedPaths,
      failedItems: [],
      freedBytes,
      backupId,
      dryRun: request.dryRun,
    };
  },

  async removeBrokenEntries(
    apps: InstalledApp[],
    preferTrash: boolean,
    createBackup: boolean,
    dryRun: boolean,
  ): Promise<CleanLeftoversResult> {
    if (isTauriRuntime()) {
      return invoke<CleanLeftoversResult>('remove_broken_entries', {
        apps,
        preferTrash,
        createBackup,
        dryRun,
      });
    }
    await delay(140);
    const ids = new Set(apps.map((a) => a.id));
    if (!dryRun) {
      mockState.apps = mockState.apps.filter((a) => !ids.has(a.id));
    }
    const freedBytes = apps.reduce((sum, a) => sum + a.sizeBytes, 0);
    pushMockLog({
      action: 'removeBroken',
      appName: `${apps.length} broken entries`,
      status: dryRun ? 'simulated' : 'success',
      freedBytes,
      itemCount: apps.length,
      backupId: null,
      message: `Removed: ${apps.length}, Failed: 0`,
    });
    return {
      cleanedCount: apps.length,
      failedItems: [],
      freedBytes,
      backupId: null,
      dryRun,
    };
  },

  async listBackups(): Promise<BackupRecord[]> {
    if (isTauriRuntime()) {
      return invoke<BackupRecord[]>('list_backups');
    }
    return [...mockState.backups];
  },

  async restoreBackup(backupId: string): Promise<RestoreBackupResult> {
    if (isTauriRuntime()) {
      return invoke<RestoreBackupResult>('restore_backup', { backupId });
    }
    const record = mockState.backups.find((b) => b.id === backupId);
    const restoredCount = record ? record.items.length : 0;
    pushMockLog({
      action: 'restoreBackup',
      appName: record?.appName ?? backupId,
      status: 'success',
      freedBytes: 0,
      itemCount: restoredCount,
      backupId,
      message: `Restored: ${restoredCount}, Skipped: 0, Failed: 0`,
    });
    return {
      backupId,
      restoredCount,
      skippedCount: 0,
      failedItems: [],
    };
  },

  async deleteBackup(backupId: string): Promise<void> {
    if (isTauriRuntime()) {
      return invoke<void>('delete_backup', { backupId });
    }
    mockState.backups = mockState.backups.filter((b) => b.id !== backupId);
  },

  async listOperationLogs(): Promise<OperationLogEntry[]> {
    if (isTauriRuntime()) {
      return invoke<OperationLogEntry[]>('list_operation_logs');
    }
    return [...mockState.logs];
  },

  async clearOperationLogs(): Promise<void> {
    if (isTauriRuntime()) {
      return invoke<void>('clear_operation_logs');
    }
    mockState.logs = [];
  },

  async getSettings(): Promise<AppSettings> {
    if (isTauriRuntime()) {
      return invoke<AppSettings>('get_settings');
    }
    return { ...mockState.settings };
  },

  async updateSettings(settings: AppSettings): Promise<AppSettings> {
    if (isTauriRuntime()) {
      return invoke<AppSettings>('update_settings', { settings });
    }
    mockState.settings = { ...settings };
    return { ...mockState.settings };
  },

  async openPathInFileManager(path: string): Promise<void> {
    if (isTauriRuntime()) {
      return invoke<void>('open_path_in_file_manager', { path });
    }
    await delay(50);
  },
};
