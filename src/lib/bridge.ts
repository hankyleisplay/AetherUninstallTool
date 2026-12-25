import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AppSettings,
  BackupRecord,
  BatchUninstallResult,
  CleanLeftoversRequest,
  CleanLeftoversResult,
  DemoSandboxResult,
  ForceRemoveRequest,
  ForceRemoveResult,
  IconRequest,
  InstalledApp,
  LeftoverItem,
  OperationLogEntry,
  RestoreBackupResult,
  SystemInfo,
  UninstallOptions,
  UninstallProgressEvent,
  UninstallResult,
  UpdateDownloadProgress,
  UpdateInfo,
  UpdateInstallResult,
} from '../types';

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

function svgIconDataUrl(bg1: string, bg2: string, glyph: string): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="${bg1}"/><stop offset="100%" stop-color="${bg2}"/></linearGradient></defs><rect width="64" height="64" rx="14" fill="url(#g)"/>${glyph}</svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

const MOCK_ICONS: Record<string, string> = {
  'flatpak:org.blender.Blender': svgIconDataUrl(
    '#f59e0b',
    '#ea580c',
    '<circle cx="34" cy="34" r="14" fill="#fff"/><circle cx="34" cy="34" r="7" fill="#0284c7"/><path d="M16 26l14 4M20 18l16 6" stroke="#fff" stroke-width="5" stroke-linecap="round"/>',
  ),
  'deb:code': svgIconDataUrl(
    '#0284c7',
    '#0369a1',
    '<path d="M42 14l8 4v28l-8 4L16 24l6-4 20 18V14zm-26 26l8-8-8-8v16z" fill="#fff"/>',
  ),
  'macapp:/Applications/Figma.app': svgIconDataUrl(
    '#1e293b',
    '#0f172a',
    '<circle cx="24" cy="20" r="7" fill="#f97316"/><circle cx="38" cy="20" r="7" fill="#fb7185"/><circle cx="24" cy="33" r="7" fill="#38bdf8"/><circle cx="38" cy="33" r="7" fill="#22c55e"/><path d="M24 39a7 7 0 107 7v-7h-7z" fill="#14b8a6"/>',
  ),
  'win32:obsidian': svgIconDataUrl(
    '#334155',
    '#0f172a',
    '<polygon points="34,10 48,26 42,50 26,54 16,38 22,18" fill="#38bdf8"/><polygon points="34,10 48,26 32,34 22,18" fill="#7dd3fc"/><polygon points="32,34 42,50 26,54" fill="#0284c7"/>',
  ),
  'appimage:/home/demo/Applications/Krita.AppImage': svgIconDataUrl(
    '#0ea5e9',
    '#0284c7',
    '<circle cx="32" cy="32" r="18" fill="#f8fafc"/><path d="M18 44c6-14 14-20 28-24-4 14-10 22-28 24z" fill="#0f172a"/><circle cx="24" cy="24" r="6" fill="#f59e0b"/>',
  ),
  'snap:spotify': svgIconDataUrl(
    '#16a34a',
    '#15803d',
    '<circle cx="32" cy="32" r="20" fill="#052e16"/><path d="M20 26c9-3 18-2 25 2M22 33c7-2 15-1 21 2M24 40c5-1 11-1 16 1" stroke="#4ade80" stroke-width="3.6" stroke-linecap="round" fill="none"/>',
  ),
  'win32:chrome': svgIconDataUrl(
    '#1e293b',
    '#0f172a',
    '<circle cx="32" cy="32" r="22" fill="#22c55e"/><path d="M32 10a22 22 0 0119.05 11H32l-9.5 16.5L13 21A22 22 0 0132 10z" fill="#ef4444"/><path d="M51.05 21A22 22 0 0132 54l10-17.3L32 21z" fill="#facc15"/><circle cx="32" cy="32" r="10.5" fill="#ffffff"/><circle cx="32" cy="32" r="7.5" fill="#3b82f6"/>',
  ),
  'msi:temurin': svgIconDataUrl(
    '#3b0764',
    '#1e1b4b',
    '<circle cx="32" cy="32" r="20" fill="#4c1d95"/><path d="M22 38c0 6 20 6 20 0H22zm4-16c2 4-2 6 0 10m6-12c2 4-2 7 0 11m6-9c2 4-2 6 0 9" stroke="#f8fafc" stroke-width="3" stroke-linecap="round" fill="none"/>',
  ),
  'desktop:/home/demo/.local/share/applications/legacy-player.desktop': svgIconDataUrl(
    '#b91c1c',
    '#7f1d1d',
    '<polygon points="24,18 46,32 24,46" fill="#fecaca"/>',
  ),
  'deb:gnome-system-monitor': svgIconDataUrl(
    '#0f766e',
    '#115e59',
    '<rect x="12" y="16" width="40" height="32" rx="5" fill="#042f2e"/><path d="M16 34h7l4-10 6 18 4-8h11" stroke="#34d399" stroke-width="3.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>',
  ),
  'demo:AetherTestDemo': svgIconDataUrl(
    '#5e5ce6',
    '#0a84ff',
    '<path d="M24 14h16v6l9 18a6 6 0 01-5.4 8.7H20.4A6 6 0 0115 38l9-18v-6z" fill="none" stroke="#fff" stroke-width="3.5" stroke-linejoin="round"/><path d="M21 36h22" stroke="#93c5fd" stroke-width="3" stroke-linecap="round"/>',
  ),
  'demo:AetherBrokenDemo': svgIconDataUrl(
    '#e5484d',
    '#9f1239',
    '<path d="M32 14L50 46H14L32 14z" fill="none" stroke="#fff" stroke-width="3.5" stroke-linejoin="round"/><path d="M32 26v9" stroke="#fff" stroke-width="3.5" stroke-linecap="round"/><circle cx="32" cy="40.5" r="2.2" fill="#fff"/>',
  ),
};

function createMockDemoApps(): InstalledApp[] {
  return [
    {
      id: 'demo:AetherTestDemo',
      name: 'Aether Test Demo',
      publisher: 'Aether Test Lab',
      version: '1.0.0',
      installDate: '2026-12-20',
      sizeBytes: 20_971_520,
      source: 'win32',
      installLocation: 'C:\\Users\\Demo\\AppData\\Local\\AetherTestDemo',
      uninstallCommand: '"C:\\Users\\Demo\\AppData\\Local\\AetherTestDemo\\uninstall.cmd"',
      quietUninstallCommand: '"C:\\Users\\Demo\\AppData\\Local\\AetherTestDemo\\uninstall.cmd"',
      registryKey: 'HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\AetherTestDemo',
      bundleOrPackageId: 'AetherTestDemo',
      desktopFile: null,
      iconSource: null,
      isSystem: false,
      isBroken: false,
      brokenReason: null,
      platform: 'windows',
    },
    {
      id: 'demo:AetherBrokenDemo',
      name: 'Aether Broken Path Demo',
      publisher: 'Aether Test Lab',
      version: '0.9.0',
      installDate: '2026-12-20',
      sizeBytes: 2_097_152,
      source: 'win32',
      installLocation: 'C:\\Users\\Demo\\AppData\\Local\\AetherBrokenDemo',
      uninstallCommand: '"C:\\Users\\Demo\\AppData\\Local\\AetherBrokenDemo\\missing-uninstaller.exe"',
      quietUninstallCommand: null,
      registryKey: 'HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\AetherBrokenDemo',
      bundleOrPackageId: 'AetherBrokenDemo',
      desktopFile: null,
      iconSource: null,
      isSystem: false,
      isBroken: true,
      brokenReason: 'Uninstaller executable missing: C:\\Users\\Demo\\AppData\\Local\\AetherBrokenDemo\\missing-uninstaller.exe',
      platform: 'windows',
    },
  ];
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
    iconSource: 'org.blender.Blender',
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
    iconSource: 'code',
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
    iconSource: '/Applications/Figma.app/Contents/Resources/electron.icns',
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
    uninstallCommand:
      '"C:\\Users\\Demo\\AppData\\Local\\Programs\\Obsidian\\Uninstall Obsidian.exe" /currentuser',
    quietUninstallCommand:
      '"C:\\Users\\Demo\\AppData\\Local\\Programs\\Obsidian\\Uninstall Obsidian.exe" /S',
    registryKey: 'HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Obsidian',
    bundleOrPackageId: 'Obsidian',
    desktopFile: null,
    iconSource: 'C:\\Users\\Demo\\AppData\\Local\\Programs\\Obsidian\\Obsidian.exe',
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
    iconSource: 'krita',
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
    iconSource: 'spotify',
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
    iconSource: 'C:\\Program Files\\7-Zip\\7zFM.exe',
    isSystem: false,
    isBroken: false,
    brokenReason: null,
    platform: 'windows',
  },
  {
    id: 'win32:chrome',
    name: 'Google Chrome',
    publisher: 'Google LLC',
    version: '131.0.6778.204',
    installDate: '2026-12-10',
    sizeBytes: 485_000_000,
    source: 'win32',
    installLocation: 'C:\\Program Files\\Google\\Chrome\\Application',
    uninstallCommand:
      '"C:\\Program Files\\Google\\Chrome\\Application\\131.0.6778.204\\Installer\\setup.exe" --uninstall --system-level',
    quietUninstallCommand: null,
    registryKey: 'HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Google Chrome',
    bundleOrPackageId: '{44E83376-CE68-45EB-9B3C-1234567890AB}',
    desktopFile: null,
    iconSource: 'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
    isSystem: false,
    isBroken: false,
    brokenReason: null,
    platform: 'windows',
  },
  {
    id: 'msi:temurin',
    name: 'Eclipse Temurin JDK 21',
    publisher: 'Eclipse Adoptium',
    version: '21.0.5',
    installDate: '2026-10-02',
    sizeBytes: 312_000_000,
    source: 'msi',
    installLocation: 'C:\\Program Files\\Eclipse Adoptium\\jdk-21.0.5.11-hotspot',
    uninstallCommand: 'MsiExec.exe /I{88A1B2C3-D4E5-4F67-8901-ABCDEF012345}',
    quietUninstallCommand: 'MsiExec.exe /X{88A1B2C3-D4E5-4F67-8901-ABCDEF012345} /qn',
    registryKey: 'HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{88A1B2C3-D4E5-4F67-8901-ABCDEF012345}',
    bundleOrPackageId: '{88A1B2C3-D4E5-4F67-8901-ABCDEF012345}',
    desktopFile: null,
    iconSource: 'C:\\Program Files\\Eclipse Adoptium\\jdk-21.0.5.11-hotspot\\bin\\javaw.exe',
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
    installLocation: 'C:\\Users\\HANSON\\AppData\\Local\\Programs\\LegacyAudioPlayerWithVeryLongDirectoryName',
    uninstallCommand: null,
    quietUninstallCommand: null,
    registryKey: null,
    bundleOrPackageId: 'legacy-player',
    desktopFile: '/home/demo/.local/share/applications/legacy-player.desktop',
    iconSource: 'legacy-player',
    isSystem: false,
    isBroken: true,
    brokenReason:
      'Install directory missing: C:\\Users\\HANSON\\AppData\\Local\\Programs\\LegacyAudioPlayerWithVeryLongDirectoryName',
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
    iconSource: 'gnome-system-monitor',
    isSystem: true,
    isBroken: false,
    brokenReason: null,
    platform: 'linux',
  },
  {
    id: 'appx:1527c705-839a-4832-9118-54d4bd6a0c89',
    name: '1527c705-839a-4832-9118-54d4bd6a0c89',
    publisher: 'Microsoft Windows',
    version: '10.0.22621.1',
    installDate: null,
    sizeBytes: 0,
    source: 'appx',
    installLocation: 'C:\\Windows\\SystemApps\\Microsoft.Windows.FilePicker_cw5n1h2txyewy',
    uninstallCommand: 'Remove-AppxPackage -Package 1527c705-839a-4832-9118-54d4bd6a0c89_10.0.22621.1_neutral__cw5n1h2txyewy',
    quietUninstallCommand: null,
    registryKey: null,
    bundleOrPackageId: '1527c705-839a-4832-9118-54d4bd6a0c89_10.0.22621.1_neutral__cw5n1h2txyewy',
    desktopFile: null,
    iconSource: null,
    isSystem: true,
    isBroken: false,
    brokenReason: null,
    platform: 'windows',
  },
  ...createMockDemoApps(),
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
      autoCheckUpdates: true,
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
      appVersion: '0.4.5',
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

  async getAppIcons(requests: IconRequest[]): Promise<Record<string, string>> {
    if (requests.length === 0) {
      return {};
    }
    if (isTauriRuntime()) {
      return invoke<Record<string, string>>('get_app_icons', { requests });
    }
    const out: Record<string, string> = {};
    for (const req of requests) {
      const icon = MOCK_ICONS[req.id];
      if (icon) {
        out[req.id] = icon;
      }
    }
    return out;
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
      waitStatus: options.dryRun ? 'notApplicable' : 'verified',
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

  async cancelUninstallWait(): Promise<void> {
    if (isTauriRuntime()) {
      await invoke('cancel_uninstall_wait');
    }
  },

  async waitForUninstallCompletion(app: InstalledApp): Promise<UninstallResult> {
    if (isTauriRuntime()) {
      return invoke<UninstallResult>('wait_for_uninstall_completion', { app });
    }
    await delay(180);
    return {
      appId: app.id,
      appName: app.name,
      success: true,
      exitCode: 0,
      message: `Successfully uninstalled ${app.name}`,
      stdout: '',
      stderr: '',
      dryRun: false,
      waitStatus: 'verified',
    };
  },

  async onUninstallProgress(
    handler: (progress: UninstallProgressEvent) => void,
  ): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen<UninstallProgressEvent>('uninstall-progress', (event) => {
        handler(event.payload);
      });
    }
    return () => {};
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
      waitStatus: options.dryRun ? 'notApplicable' : 'verified',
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

  async openExternalUrl(url: string): Promise<void> {
    if (isTauriRuntime()) {
      return invoke<void>('open_external_url', { url });
    }
    window.open(url, '_blank', 'noopener,noreferrer');
  },

  async checkForUpdates(): Promise<UpdateInfo> {
    if (isTauriRuntime()) {
      return invoke<UpdateInfo>('check_for_updates');
    }
    await delay(100);
    return {
      currentVersion: '0.4.5',
      latestVersion: '0.4.5',
      hasUpdate: false,
      releaseNotes: '',
      releaseUrl: 'https://github.com/hankyleisplay/AetherUninstallTool/releases/latest',
      publishedAt: null,
      assetName: null,
      assetSize: null,
      downloadUrl: null,
      expectedSha256: null,
    };
  },

  async downloadAndInstallUpdate(
    downloadUrl: string,
    assetName: string,
    expectedSha256: string | null,
  ): Promise<UpdateInstallResult> {
    if (isTauriRuntime()) {
      return invoke<UpdateInstallResult>('download_and_install_update', {
        downloadUrl,
        assetName,
        expectedSha256,
      });
    }
    await delay(300);
    return {
      launched: false,
      filePath: assetName,
      message: 'Preview mode simulation: installer download skipped.',
      willExit: false,
    };
  },

  async onUpdateProgress(
    handler: (progress: UpdateDownloadProgress) => void,
  ): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen<UpdateDownloadProgress>('update-progress', (event) => {
        handler(event.payload);
      });
    }
    return () => {};
  },

  async createDemoTestApps(): Promise<DemoSandboxResult> {
    if (isTauriRuntime()) {
      return invoke<DemoSandboxResult>('create_demo_test_apps');
    }
    await delay(120);
    const demos = createMockDemoApps();
    const demoIds = new Set(demos.map((d) => d.id));
    mockState.apps = [...mockState.apps.filter((a) => !demoIds.has(a.id)), ...demos];
    return {
      affectedCount: demos.length,
      message: 'Created 2 preview sandbox demo apps.',
    };
  },

  async cleanupDemoTestApps(): Promise<DemoSandboxResult> {
    if (isTauriRuntime()) {
      return invoke<DemoSandboxResult>('cleanup_demo_test_apps');
    }
    await delay(100);
    const before = mockState.apps.length;
    mockState.apps = mockState.apps.filter(
      (a) => a.publisher.trim().toLowerCase() !== 'aether test lab',
    );
    const removed = before - mockState.apps.length;
    return {
      affectedCount: removed,
      message: `Removed ${removed} preview sandbox demo app(s).`,
    };
  },
};
