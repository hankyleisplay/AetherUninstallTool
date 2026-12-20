import { useId } from 'react';
import {
  AlertTriangle,
  ArrowUpCircle,
  FlaskConical,
  History,
  LayoutGrid,
  Settings,
} from 'lucide-react';
import { interpolate, useI18n } from '../i18n';
import { formatBytes, formatPlatformLabel } from '../lib/format';
import type { AppSource, NavSection, UpdateInfo } from '../types';
import { AetherMark } from './Icons';

interface SidebarProps {
  activeSection: NavSection;
  onSelectSection: (section: NavSection) => void;
  totalApps: number;
  brokenCount: number;
  demoCount: number;
  totalBytes: number;
  platformOs: string;
  platformArch: string;
  activeSource: AppSource | 'all';
  onSelectSource: (source: AppSource | 'all') => void;
  availableSources: Array<{ source: AppSource; count: number }>;
  showSystemApps: boolean;
  onToggleShowSystemApps: () => void;
  isPreview: boolean;
  updateInfo: UpdateInfo | null;
  onOpenUpdateModal: () => void;
}

export function Sidebar({
  activeSection,
  onSelectSection,
  totalApps,
  brokenCount,
  demoCount,
  totalBytes,
  platformOs,
  platformArch,
  activeSource,
  onSelectSource,
  availableSources,
  showSystemApps,
  onToggleShowSystemApps,
  isPreview,
  updateInfo,
  onOpenUpdateModal,
}: SidebarProps) {
  const { t } = useI18n();
  const sysToggleLabelId = useId();

  return (
    <aside className="sidebar" aria-label={t.appName}>
      <div className="brand">
        <AetherMark size={32} />
        <div className="brand-text">
          <span className="brand-name">{t.appName}</span>
          <span className="brand-sub truncate">{t.appSubtitle}</span>
        </div>
      </div>

      <nav className="nav-group" aria-label={t.nav.workspace}>
        <span className="nav-label">{t.nav.workspace}</span>
        <button
          type="button"
          className={`nav-item${activeSection === 'apps' ? ' active' : ''}`}
          aria-current={activeSection === 'apps' ? 'page' : undefined}
          onClick={() => onSelectSection('apps')}
        >
          <LayoutGrid size={16} aria-hidden="true" />
          <span className="truncate">{t.nav.apps}</span>
          <span className="nav-count">{totalApps}</span>
        </button>

        <button
          type="button"
          className={`nav-item${activeSection === 'broken' ? ' active' : ''}`}
          aria-current={activeSection === 'broken' ? 'page' : undefined}
          onClick={() => onSelectSection('broken')}
        >
          <AlertTriangle size={16} aria-hidden="true" />
          <span className="truncate">{t.nav.broken}</span>
          <span className={`nav-count${brokenCount > 0 ? ' warn' : ''}`}>
            {brokenCount}
          </span>
        </button>

        <button
          type="button"
          className={`nav-item${activeSection === 'demo' ? ' active' : ''}`}
          aria-current={activeSection === 'demo' ? 'page' : undefined}
          onClick={() => onSelectSection('demo')}
        >
          <FlaskConical size={16} aria-hidden="true" />
          <span className="truncate">{t.nav.demo}</span>
          <span className="nav-count">{demoCount}</span>
        </button>

        <button
          type="button"
          className={`nav-item${activeSection === 'logs' ? ' active' : ''}`}
          aria-current={activeSection === 'logs' ? 'page' : undefined}
          onClick={() => onSelectSection('logs')}
        >
          <History size={16} aria-hidden="true" />
          <span className="truncate">{t.nav.logs}</span>
        </button>

        <button
          type="button"
          className={`nav-item${activeSection === 'settings' ? ' active' : ''}`}
          aria-current={activeSection === 'settings' ? 'page' : undefined}
          onClick={() => onSelectSection('settings')}
        >
          <Settings size={16} aria-hidden="true" />
          <span className="truncate">{t.nav.settings}</span>
        </button>
      </nav>

      {availableSources.length > 0 && (
        <nav className="nav-group source-filter-group" aria-label={t.nav.sources}>
          <span className="nav-label">{t.nav.sources}</span>
          <button
            type="button"
            className={`nav-item${activeSource === 'all' && activeSection === 'apps' ? ' active' : ''}`}
            onClick={() => {
              onSelectSource('all');
              onSelectSection('apps');
            }}
          >
            <span className="truncate">{t.nav.allSources}</span>
            <span className="nav-count">{totalApps}</span>
          </button>
          {availableSources.map(({ source, count }) => (
            <button
              key={source}
              type="button"
              className={`nav-item${activeSource === source && activeSection === 'apps' ? ' active' : ''}`}
              onClick={() => {
                onSelectSource(source);
                onSelectSection('apps');
              }}
            >
              <span className="truncate">{t.sources[source]}</span>
              <span className="nav-count">{count}</span>
            </button>
          ))}
        </nav>
      )}

      <div className="sidebar-toggle-row">
        <span id={sysToggleLabelId} className="sidebar-toggle-label">
          {t.nav.showSystemToggle}
        </span>
        <button
          type="button"
          role="switch"
          aria-checked={showSystemApps}
          aria-labelledby={sysToggleLabelId}
          className="switch-btn"
          onClick={onToggleShowSystemApps}
        >
          <span className="switch-thumb" aria-hidden="true" />
        </button>
      </div>

      <div className="sidebar-footer">
        {updateInfo?.hasUpdate && (
          <button
            type="button"
            className="update-pill"
            onClick={onOpenUpdateModal}
          >
            <ArrowUpCircle size={14} aria-hidden="true" />
            <span>
              {interpolate(t.updates.sidebarBadge, {
                version: updateInfo.latestVersion,
              })}
            </span>
          </button>
        )}
        <div className="storage-row">
          <span className="storage-label">{t.stats.totalSize}</span>
          <span className="storage-value">{formatBytes(totalBytes)}</span>
        </div>
        <div className="storage-row">
          <span className="storage-label">{t.stats.brokenCount}</span>
          <span className="storage-value">{brokenCount}</span>
        </div>
        <div className="platform-meta">
          <span>
            {formatPlatformLabel(platformOs)} · {platformArch}
          </span>
          {isPreview && <span className="badge badge-accent">{t.previewBadge}</span>}
        </div>
      </div>
    </aside>
  );
}
