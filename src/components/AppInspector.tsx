import {
  AlertTriangle,
  FolderOpen,
  SearchCheck,
  ShieldAlert,
  Trash2,
  X,
} from 'lucide-react';
import { interpolate, useI18n } from '../i18n';
import { formatBrokenReason, formatBytes, formatDate } from '../lib/format';
import type { InstalledApp } from '../types';
import { AppIcon } from './AppIcon';

interface AppInspectorProps {
  open: boolean;
  app: InstalledApp | null;
  iconUrl?: string;
  onClose: () => void;
  onUninstall: (app: InstalledApp) => void;
  onScanLeftovers: (app: InstalledApp) => void;
  onForceRemove: (app: InstalledApp) => void;
  onOpenFolder: (path: string) => void;
}

export function AppInspector({
  open,
  app,
  iconUrl,
  onClose,
  onUninstall,
  onScanLeftovers,
  onForceRemove,
  onOpenFolder,
}: AppInspectorProps) {
  const { locale, t } = useI18n();
  const isVisible = open && Boolean(app);

  const folderTarget = app ? (app.installLocation ?? app.desktopFile) : null;
  const localizedReason = app
    ? formatBrokenReason(app.brokenReason, t.brokenReasons, t.inspector.none)
    : '';

  return (
    <>
      <div
        className="inspector-backdrop"
        data-open={isVisible ? 'true' : 'false'}
        aria-hidden="true"
        onClick={onClose}
      />
      <aside
        className="inspector-drawer"
        data-open={isVisible ? 'true' : 'false'}
        aria-label={t.inspector.title}
        aria-hidden={!isVisible}
      >
        {app && (
          <div className="inspector-inner scroller">
            <div className="inspector-header">
              <AppIcon
                name={app.name}
                isBroken={app.isBroken}
                iconUrl={iconUrl}
                size="lg"
              />
              <div className="inspector-title-block">
                <h2 className="inspector-app-name">{app.name}</h2>
                <p className="inspector-publisher">{app.publisher}</p>
              </div>
              <button
                type="button"
                className="btn btn-ghost btn-icon btn-sm"
                aria-label={t.inspector.close}
                onClick={onClose}
              >
                <X size={16} aria-hidden="true" />
              </button>
            </div>

            {app.isBroken && (
              <div className="callout danger">
                <AlertTriangle size={15} aria-hidden="true" />
                <span>
                  {interpolate(t.inspector.brokenWarning, {
                    reason: localizedReason,
                  })}
                </span>
              </div>
            )}

            <div className="inspector-actions">
              <button
                type="button"
                className="btn btn-danger btn-block"
                onClick={() => onUninstall(app)}
              >
                <Trash2 size={14} aria-hidden="true" />
                <span>{t.inspector.primaryUninstall}</span>
              </button>
              <button
                type="button"
                className="btn btn-neutral btn-block"
                onClick={() => onScanLeftovers(app)}
              >
                <SearchCheck size={14} aria-hidden="true" />
                <span>{t.inspector.scanLeftovers}</span>
              </button>
              <button
                type="button"
                className="btn btn-danger-ghost btn-block"
                onClick={() => onForceRemove(app)}
              >
                <ShieldAlert size={14} aria-hidden="true" />
                <span>{t.inspector.forceRemove}</span>
              </button>
            </div>

            <section className="inspector-section">
              <h3 className="inspector-section-title">{t.inspector.title}</h3>
              <dl className="meta-list">
                <dt>{t.inspector.publisher}</dt>
                <dd>{app.publisher}</dd>
                <dt>{t.inspector.source}</dt>
                <dd>
                  <span className="badge badge-accent">{t.sources[app.source]}</span>
                </dd>
                <dt>{t.inspector.version}</dt>
                <dd className="mono tabular">{app.version}</dd>
                <dt>{t.inspector.size}</dt>
                <dd className="tabular">{formatBytes(app.sizeBytes)}</dd>
                <dt>{t.inspector.installDate}</dt>
                <dd className="tabular">
                  {formatDate(app.installDate, locale, t.inspector.none)}
                </dd>
                {app.bundleOrPackageId && (
                  <>
                    <dt className="meta-full-label">{t.inspector.identifier}</dt>
                    <dd className="meta-full mono">{app.bundleOrPackageId}</dd>
                  </>
                )}
              </dl>
            </section>

            {app.installLocation && (
              <section className="inspector-section">
                <h3 className="inspector-section-title">{t.inspector.location}</h3>
                <div className="path-box">{app.installLocation}</div>
                {folderTarget && (
                  <button
                    type="button"
                    className="btn btn-neutral btn-sm"
                    onClick={() => onOpenFolder(folderTarget)}
                  >
                    <FolderOpen size={13} aria-hidden="true" />
                    <span>{t.inspector.openFolder}</span>
                  </button>
                )}
              </section>
            )}

            {app.desktopFile && (
              <section className="inspector-section">
                <h3 className="inspector-section-title">{t.inspector.desktopFile}</h3>
                <div className="path-box">{app.desktopFile}</div>
              </section>
            )}

            {app.registryKey && (
              <section className="inspector-section">
                <h3 className="inspector-section-title">{t.inspector.registryKey}</h3>
                <div className="path-box">{app.registryKey}</div>
              </section>
            )}

            {app.uninstallCommand && (
              <section className="inspector-section">
                <h3 className="inspector-section-title">
                  {t.inspector.uninstallCmd}
                </h3>
                <div className="path-box">{app.uninstallCommand}</div>
              </section>
            )}
          </div>
        )}
      </aside>
    </>
  );
}
