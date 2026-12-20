import { useId, type RefObject } from 'react';
import {
  Languages,
  Moon,
  RefreshCw,
  Search,
  Sun,
  Trash2,
  X,
} from 'lucide-react';
import { interpolate, useI18n } from '../i18n';
import { formatBytes } from '../lib/format';
import type { NavSection } from '../types';

export type QuickFilter = 'all' | 'large' | 'broken' | 'hasCommand';

interface ToolbarProps {
  section: NavSection;
  query: string;
  onQueryChange: (next: string) => void;
  searchRef: RefObject<HTMLInputElement | null>;
  quickFilter: QuickFilter;
  onQuickFilterChange: (next: QuickFilter) => void;
  onRefresh: () => void;
  loading: boolean;
  effectiveScheme: 'light' | 'dark';
  onToggleTheme: () => void;
  selectedCount: number;
  selectedBytes: number;
  onBatchUninstall: () => void;
  onBatchRemoveBroken: () => void;
  onClearSelection: () => void;
}

export function Toolbar({
  section,
  query,
  onQueryChange,
  searchRef,
  quickFilter,
  onQuickFilterChange,
  onRefresh,
  loading,
  effectiveScheme,
  onToggleTheme,
  selectedCount,
  selectedBytes,
  onBatchUninstall,
  onBatchRemoveBroken,
  onClearSelection,
}: ToolbarProps) {
  const { t, toggleLocale } = useI18n();
  const searchId = useId();

  const heading =
    section === 'broken'
      ? { title: t.header.brokenTitle, subtitle: t.header.brokenSubtitle }
      : section === 'demo'
        ? { title: t.header.demoTitle, subtitle: t.header.demoSubtitle }
        : section === 'logs'
          ? { title: t.header.logsTitle, subtitle: t.header.logsSubtitle }
          : section === 'settings'
            ? { title: t.header.settingsTitle, subtitle: t.header.settingsSubtitle }
            : { title: t.header.appsTitle, subtitle: t.header.appsSubtitle };

  const showFilterRow = section === 'apps' || section === 'broken' || section === 'demo';

  return (
    <>
      <header className="workspace-header">
        <div className="header-top-row">
          <div className="page-heading">
            <h1 className="page-title">{heading.title}</h1>
            <p className="page-subtitle">{heading.subtitle}</p>
          </div>

          <div className="header-controls">
            {showFilterRow && (
              <button
                type="button"
                className="btn"
                onClick={onRefresh}
                disabled={loading}
              >
                <RefreshCw
                  size={14}
                  aria-hidden="true"
                  className={loading ? 'spin' : undefined}
                />
                <span>{loading ? t.toolbar.refreshing : t.toolbar.refresh}</span>
              </button>
            )}

            <button
              type="button"
              className="btn"
              onClick={toggleLocale}
              aria-label={t.toolbar.switchLangAria}
            >
              <Languages size={14} aria-hidden="true" />
              <span>{t.toolbar.switchLang}</span>
            </button>

            <button
              type="button"
              className="btn btn-icon"
              onClick={onToggleTheme}
              aria-label={
                effectiveScheme === 'dark'
                  ? t.toolbar.themeToLight
                  : t.toolbar.themeToDark
              }
            >
              {effectiveScheme === 'dark' ? (
                <Sun size={15} aria-hidden="true" />
              ) : (
                <Moon size={15} aria-hidden="true" />
              )}
            </button>
          </div>
        </div>

        {showFilterRow && (
          <div className="toolbar-row">
            <div className="search-wrap">
              <label htmlFor={searchId} className="visually-hidden">
                {t.toolbar.searchLabel}
              </label>
              <Search size={17} className="search-icon" aria-hidden="true" />
              <input
                ref={searchRef}
                id={searchId}
                type="text"
                role="searchbox"
                autoComplete="off"
                spellCheck={false}
                className="search-input"
                placeholder={t.toolbar.searchPlaceholder}
                value={query}
                onChange={(e) => onQueryChange(e.target.value)}
              />
              {query ? (
                <button
                  type="button"
                  className="search-clear-btn"
                  aria-label={t.toolbar.clearSearch}
                  onClick={() => {
                    onQueryChange('');
                    searchRef.current?.focus();
                  }}
                >
                  <X size={15} aria-hidden="true" />
                </button>
              ) : (
                <kbd className="search-kbd" aria-hidden="true">
                  /
                </kbd>
              )}
            </div>

            {section === 'apps' && (
              <div className="filter-chips" role="group" aria-label={t.nav.sources}>
                {(
                  [
                    ['all', t.toolbar.chipAll],
                    ['large', t.toolbar.chipLarge],
                    ['broken', t.toolbar.chipBroken],
                    ['hasCommand', t.toolbar.chipHasCommand],
                  ] as Array<[QuickFilter, string]>
                ).map(([value, label]) => (
                  <button
                    key={value}
                    type="button"
                    className={`chip${quickFilter === value ? ' active' : ''}`}
                    aria-pressed={quickFilter === value}
                    onClick={() => onQuickFilterChange(value)}
                  >
                    {label}
                  </button>
                ))}
              </div>
            )}
          </div>
        )}
      </header>

      {showFilterRow && selectedCount > 0 && (
        <div className="batch-bar" role="region" aria-label={t.toolbar.batchUninstall}>
          <span className="tabular">
            {interpolate(t.toolbar.batchSelected, {
              count: selectedCount,
              size: formatBytes(selectedBytes),
            })}
          </span>
          <div className="batch-actions">
            {section === 'broken' ? (
              <button
                type="button"
                className="btn btn-danger btn-sm"
                onClick={onBatchRemoveBroken}
              >
                <Trash2 size={13} aria-hidden="true" />
                <span>{t.toolbar.batchRemoveBroken}</span>
              </button>
            ) : (
              <button
                type="button"
                className="btn btn-danger btn-sm"
                onClick={onBatchUninstall}
              >
                <Trash2 size={13} aria-hidden="true" />
                <span>{t.toolbar.batchUninstall}</span>
              </button>
            )}
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={onClearSelection}
            >
              <X size={13} aria-hidden="true" />
              <span>{t.toolbar.batchClear}</span>
            </button>
          </div>
        </div>
      )}
    </>
  );
}
