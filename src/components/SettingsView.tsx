import { Download, Monitor, Moon, RefreshCw, Sun } from 'lucide-react';
import { interpolate, useI18n } from '../i18n';
import type { AppSettings, Locale, SystemInfo, ThemeMode, UpdateInfo } from '../types';

interface SettingsViewProps {
  settings: AppSettings;
  onUpdateSettings: (next: AppSettings) => void;
  themeMode: ThemeMode;
  systemScheme: 'light' | 'dark';
  onThemeChange: (next: ThemeMode) => void;
  systemInfo: SystemInfo | null;
  updateInfo: UpdateInfo | null;
  checkingUpdates: boolean;
  updateMessage: string | null;
  onCheckUpdates: () => void;
  onOpenUpdateModal: () => void;
}

export function SettingsView({
  settings,
  onUpdateSettings,
  themeMode,
  systemScheme,
  onThemeChange,
  systemInfo,
  updateInfo,
  checkingUpdates,
  updateMessage,
  onCheckUpdates,
  onOpenUpdateModal,
}: SettingsViewProps) {
  const { locale, setLocale, t } = useI18n();

  const toggle = (key: keyof AppSettings) => {
    onUpdateSettings({ ...settings, [key]: !settings[key] });
  };

  const currentOsThemeLabel =
    systemScheme === 'dark' ? t.settings.themeDark : t.settings.themeLight;

  return (
    <div className="settings-grid">
      <section className="panel">
        <div className="panel-header">
          <div>
            <h2 className="panel-title">{t.settings.appearanceTitle}</h2>
            <p className="panel-desc">{t.settings.appearanceDesc}</p>
          </div>
        </div>
        <div className="panel-body">
          <div className="option-row">
            <span className="option-title">{t.settings.themeLabel}</span>
            <div
              className="segmented-group"
              role="group"
              aria-label={t.settings.themeLabel}
            >
              {(
                [
                  [
                    'system',
                    interpolate(t.settings.themeSystem, {
                      current: currentOsThemeLabel,
                    }),
                    Monitor,
                  ],
                  ['light', t.settings.themeLight, Sun],
                  ['dark', t.settings.themeDark, Moon],
                ] as const
              ).map(([value, label, Icon]) => (
                <button
                  key={value}
                  type="button"
                  className={`seg-btn${themeMode === value ? ' active' : ''}`}
                  aria-pressed={themeMode === value}
                  onClick={() => onThemeChange(value)}
                >
                  <Icon size={14} aria-hidden="true" />
                  <span>{label}</span>
                </button>
              ))}
            </div>
          </div>

          <div className="option-row">
            <span className="option-title">{t.settings.langLabel}</span>
            <div
              className="segmented-group"
              role="group"
              aria-label={t.settings.langLabel}
            >
              {(
                [
                  ['zh-TW', '繁體中文'],
                  ['en', 'English'],
                ] as Array<[Locale, string]>
              ).map(([value, label]) => (
                <button
                  key={value}
                  type="button"
                  className={`seg-btn${locale === value ? ' active' : ''}`}
                  aria-pressed={locale === value}
                  onClick={() => setLocale(value)}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>
        </div>
      </section>

      <section className="panel">
        <div className="panel-header">
          <div>
            <h2 className="panel-title">{t.settings.updatesTitle}</h2>
            <p className="panel-desc">{t.settings.updatesDesc}</p>
          </div>
          <div className="header-controls">
            {updateInfo?.hasUpdate && (
              <button
                type="button"
                className="btn btn-primary"
                onClick={onOpenUpdateModal}
              >
                <Download size={14} aria-hidden="true" />
                <span>
                  {interpolate(t.updates.sidebarBadge, {
                    version: updateInfo.latestVersion,
                  })}
                </span>
              </button>
            )}
            <button
              type="button"
              className="btn"
              disabled={checkingUpdates}
              onClick={onCheckUpdates}
            >
              <RefreshCw
                size={14}
                aria-hidden="true"
                className={checkingUpdates ? 'spin' : undefined}
              />
              <span>
                {checkingUpdates ? t.updates.checking : t.updates.checkNow}
              </span>
            </button>
          </div>
        </div>
        <div className="panel-body">
          <label className="option-row">
            <div className="option-copy">
              <span className="option-title">{t.settings.autoCheckUpdates}</span>
              <span className="option-desc">
                {t.settings.autoCheckUpdatesDesc}
              </span>
            </div>
            <input
              type="checkbox"
              className="option-checkbox"
              checked={settings.autoCheckUpdates}
              onChange={() => toggle('autoCheckUpdates')}
            />
          </label>
          {updateMessage && (
            <div
              className={`callout ${updateInfo?.hasUpdate ? 'safe' : ''}`}
              role="status"
            >
              <span>{updateMessage}</span>
            </div>
          )}
        </div>
      </section>

      <section className="panel">
        <div className="panel-header">
          <div>
            <h2 className="panel-title">{t.settings.safetyTitle}</h2>
            <p className="panel-desc">{t.settings.safetyDesc}</p>
          </div>
        </div>
        <div className="panel-body">
          <div className="option-list">
            {(
              [
                ['preferTrash', t.settings.preferTrash, t.settings.preferTrashDesc],
                ['autoBackup', t.settings.autoBackup, t.settings.autoBackupDesc],
                [
                  'autoScanLeftovers',
                  t.settings.autoScan,
                  t.settings.autoScanDesc,
                ],
                [
                  'showSystemApps',
                  t.settings.showSystem,
                  t.settings.showSystemDesc,
                ],
                ['dryRunMode', t.settings.dryRun, t.settings.dryRunDesc],
              ] as Array<[keyof AppSettings, string, string]>
            ).map(([key, label, desc]) => (
              <label key={key} className="option-row">
                <div className="option-copy">
                  <span className="option-title">{label}</span>
                  <span className="option-desc">{desc}</span>
                </div>
                <input
                  type="checkbox"
                  className="option-checkbox"
                  checked={settings[key]}
                  onChange={() => toggle(key)}
                />
              </label>
            ))}
          </div>
        </div>
      </section>

      {systemInfo && (
        <section className="panel">
          <div className="panel-header">
            <div>
              <h2 className="panel-title">{t.settings.storageTitle}</h2>
              <p className="panel-desc">{t.settings.storageDesc}</p>
            </div>
          </div>
          <div className="panel-body">
            <div>
              <p className="inspector-section-title" style={{ marginBottom: 4 }}>
                {t.settings.backupPath}
              </p>
              <div className="path-box">{systemInfo.backupDir}</div>
            </div>
            <div>
              <p className="inspector-section-title" style={{ marginBottom: 4 }}>
                {t.settings.logPath}
              </p>
              <div className="path-box">{systemInfo.logFile}</div>
            </div>
            <div className="storage-row">
              <span className="storage-label">{t.settings.versionLabel}</span>
              <span className="mono">{systemInfo.appVersion}</span>
            </div>
          </div>
        </section>
      )}
    </div>
  );
}
