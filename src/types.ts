export type AppSource =
  | 'win32'
  | 'msi'
  | 'appx'
  | 'macApp'
  | 'homebrewCask'
  | 'debPackage'
  | 'flatpak'
  | 'snap'
  | 'appImage'
  | 'desktopEntry'
  | 'unknown';

export interface InstalledApp {
  id: string;
  name: string;
  publisher: string;
  version: string;
  installDate: string | null;
  sizeBytes: number;
  source: AppSource;
  installLocation: string | null;
  uninstallCommand: string | null;
  quietUninstallCommand: string | null;
  registryKey: string | null;
  bundleOrPackageId: string | null;
  desktopFile: string | null;
  iconSource?: string | null;
  isSystem: boolean;
  isBroken: boolean;
  brokenReason: string | null;
  platform: string;
}

export interface IconRequest {
  id: string;
  name?: string | null;
  source?: AppSource | null;
  iconSource?: string | null;
  installLocation?: string | null;
  uninstallCommand?: string | null;
}

export type LeftoverKind =
  | 'directory'
  | 'file'
  | 'cache'
  | 'config'
  | 'registryKey'
  | 'shortcut'
  | 'launchAgent';

export type RiskLevel = 'safe' | 'caution' | 'high';

export interface LeftoverItem {
  id: string;
  path: string;
  kind: LeftoverKind;
  risk: RiskLevel;
  sizeBytes: number;
  reason: string;
  selectedByDefault: boolean;
}

export interface UninstallOptions {
  silent: boolean;
  purgeConfig: boolean;
  preferTrash: boolean;
  createBackup: boolean;
  dryRun: boolean;
}

export interface UninstallResult {
  appId: string;
  appName: string;
  success: boolean;
  exitCode: number | null;
  message: string;
  stdout: string;
  stderr: string;
  dryRun: boolean;
  waitStatus?: UninstallWaitStatus;
}

export type UninstallWaitStatus =
  | 'verified'
  | 'timedOut'
  | 'cancelledByUser'
  | 'notApplicable';

export type UninstallStage =
  | 'launching'
  | 'waitingForProcess'
  | 'verifyingRemoval'
  | 'settling';

export interface UninstallProgressEvent {
  appId: string;
  appName: string;
  stage: UninstallStage;
  currentIndex: number;
  totalCount: number;
  activeProcesses: number;
  elapsedSecs: number;
  timeoutSecs: number;
}

export interface BatchUninstallResult {
  results: UninstallResult[];
  succeeded: number;
  failed: number;
  freedBytes: number;
  backupId: string | null;
}

export interface FailedItemError {
  path: string;
  reason: string;
}

export interface CleanLeftoversRequest {
  appName: string;
  items: LeftoverItem[];
  preferTrash: boolean;
  createBackup: boolean;
  dryRun: boolean;
}

export interface CleanLeftoversResult {
  cleanedCount: number;
  failedItems: FailedItemError[];
  freedBytes: number;
  backupId: string | null;
  dryRun: boolean;
}

export interface ForceRemoveRequest {
  app: InstalledApp;
  leftovers: LeftoverItem[];
  preferTrash: boolean;
  createBackup: boolean;
  dryRun: boolean;
}

export interface ForceRemoveResult {
  appId: string;
  appName: string;
  removedPaths: string[];
  failedItems: FailedItemError[];
  freedBytes: number;
  backupId: string | null;
  dryRun: boolean;
}

export type OperationAction =
  | 'uninstall'
  | 'batchUninstall'
  | 'cleanLeftovers'
  | 'forceRemove'
  | 'removeBroken'
  | 'restoreBackup';

export type OperationStatus = 'success' | 'partial' | 'failed' | 'simulated';

export interface BackupItemRecord {
  originalPath: string;
  storedRelPath: string | null;
  kind: LeftoverKind;
  sizeBytes: number;
  metadataOnly: boolean;
}

export interface BackupRecord {
  id: string;
  createdAt: string;
  appName: string;
  action: OperationAction;
  itemCount: number;
  totalSizeBytes: number;
  items: BackupItemRecord[];
}

export interface RestoreBackupResult {
  backupId: string;
  restoredCount: number;
  skippedCount: number;
  failedItems: FailedItemError[];
}

export interface OperationLogEntry {
  id: string;
  timestamp: string;
  action: OperationAction;
  appName: string;
  status: OperationStatus;
  freedBytes: number;
  itemCount: number;
  backupId: string | null;
  message: string;
}

export interface AppSettings {
  preferTrash: boolean;
  autoBackup: boolean;
  autoScanLeftovers: boolean;
  showSystemApps: boolean;
  dryRunMode: boolean;
  autoCheckUpdates: boolean;
}

export interface SystemInfo {
  os: string;
  arch: string;
  appVersion: string;
  backupDir: string;
  logFile: string;
}

export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  releaseNotes: string;
  releaseUrl: string;
  publishedAt: string | null;
  assetName: string | null;
  assetSize: number | null;
  downloadUrl: string | null;
  expectedSha256: string | null;
}

export interface UpdateDownloadProgress {
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number | null;
  stage: 'downloading' | 'verifying' | 'launching' | string;
}

export interface UpdateInstallResult {
  launched: boolean;
  filePath: string;
  message: string;
  willExit: boolean;
}

export interface DemoSandboxResult {
  affectedCount: number;
  message: string;
}

export type NavSection = 'apps' | 'broken' | 'demo' | 'logs' | 'settings';
export type SortField = 'name' | 'publisher' | 'version' | 'sizeBytes' | 'installDate';
export type SortDirection = 'ascending' | 'descending';
export type ThemeMode = 'system' | 'light' | 'dark';
export type Locale = 'zh-TW' | 'en';
