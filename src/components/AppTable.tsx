import type { CSSProperties } from 'react';
import { ArrowDown, ArrowUp, CheckSquare } from 'lucide-react';
import { interpolate, useI18n } from '../i18n';
import {
  calcRelativeSizePercent,
  formatAppSubtitle,
  formatBrokenReason,
  formatBytes,
} from '../lib/format';
import type { InstalledApp, SortDirection, SortField } from '../types';
import { AppIcon } from './AppIcon';
import { CustomCheckbox } from './CustomCheckbox';

interface AppTableProps {
  apps: InstalledApp[];
  icons: Record<string, string>;
  selectedIds: Set<string>;
  activeAppId: string | null;
  removingIds: Set<string>;
  batchMode: boolean;
  sortField: SortField;
  sortDirection: SortDirection;
  onSort: (field: SortField) => void;
  onToggleBatchMode: () => void;
  onToggleSelect: (id: string) => void;
  onToggleSelectAll: () => void;
  onActivateRow: (app: InstalledApp) => void;
  statusMessage: string;
  isBrokenView: boolean;
  isDemoView?: boolean;
}

export function AppTable({
  apps,
  icons,
  selectedIds,
  activeAppId,
  removingIds,
  batchMode,
  sortField,
  sortDirection,
  onSort,
  onToggleBatchMode,
  onToggleSelect,
  onToggleSelectAll,
  onActivateRow,
  statusMessage,
  isBrokenView,
  isDemoView = false,
}: AppTableProps) {
  const { t } = useI18n();

  const allSelected =
    apps.length > 0 && apps.every((app) => selectedIds.has(app.id));
  const someSelected =
    !allSelected && apps.some((app) => selectedIds.has(app.id));
  const showBatchControls = batchMode || selectedIds.size > 0;

  const maxSizeBytes = apps.reduce(
    (max, app) => (app.sizeBytes > max ? app.sizeBytes : max),
    0,
  );

  const renderSortIcon = (field: SortField) => {
    if (sortField !== field) {
      return null;
    }
    return sortDirection === 'ascending' ? (
      <ArrowUp size={12} aria-hidden="true" />
    ) : (
      <ArrowDown size={12} aria-hidden="true" />
    );
  };

  if (apps.length === 0) {
    return (
      <div className="empty-state">
        <h2>
          {isDemoView
            ? t.demo.emptyTitle
            : isBrokenView
              ? t.table.emptyBrokenTitle
              : t.table.emptyTitle}
        </h2>
        <p>
          {isDemoView
            ? t.demo.emptyDesc
            : isBrokenView
              ? t.table.emptyBrokenDesc
              : t.table.emptyDesc}
        </p>
      </div>
    );
  }

  return (
    <section
      className="app-list-wrap"
      aria-label={
        isDemoView
          ? t.header.demoTitle
          : isBrokenView
            ? t.header.brokenTitle
            : t.table.caption
      }
    >
      <p role="status" className="visually-hidden">
        {statusMessage}
      </p>

      <div className="app-list-header">
        <div className="list-header-left">
          {showBatchControls && (
            <CustomCheckbox
              size="sm"
              className="row-check"
              ariaLabel={t.table.selectAll}
              checked={allSelected}
              indeterminate={someSelected}
              onChange={onToggleSelectAll}
            />
          )}
          <span className="list-count">
            {interpolate(t.table.itemCount, { count: apps.length })}
          </span>
        </div>

        <div className="list-header-right">
          <div role="group" aria-label={t.toolbar.sortLabel} style={{ display: 'inline-flex', gap: 2 }}>
            {(
              [
                ['sizeBytes', t.table.colSize],
                ['name', t.table.colName],
                ['installDate', t.table.colDate],
              ] as Array<[SortField, string]>
            ).map(([field, label]) => (
              <button
                key={field}
                type="button"
                className={`sort-pill${sortField === field ? ' active' : ''}`}
                aria-pressed={sortField === field}
                onClick={() => onSort(field)}
              >
                <span>{label}</span>
                {renderSortIcon(field)}
              </button>
            ))}
          </div>

          <button
            type="button"
            className={`btn btn-sm${showBatchControls ? ' btn-neutral' : ' btn-ghost'}`}
            aria-pressed={showBatchControls}
            onClick={onToggleBatchMode}
          >
            <CheckSquare size={13} aria-hidden="true" />
            <span>{t.toolbar.batchMode}</span>
          </button>
        </div>
      </div>

      <div
        className={`app-list${showBatchControls ? ' batch-mode' : ''}`}
        role="list"
      >
        {apps.map((app, index) => {
          const isChecked = selectedIds.has(app.id);
          const isActive = activeAppId === app.id;
          const isRemoving = removingIds.has(app.id);
          const pct = calcRelativeSizePercent(app.sizeBytes, maxSizeBytes);
          const subtitle = formatAppSubtitle(t.sources[app.source], app.version);
          const delayStyle = {
            '--enter-delay': `${Math.min(index, 18) * 20}ms`,
          } as CSSProperties;

          return (
            <div
              key={app.id}
              role="listitem"
              tabIndex={0}
              data-app-id={app.id}
              style={delayStyle}
              className={`app-card${isActive ? ' active' : ''}${isChecked ? ' checked' : ''}${isRemoving ? ' removing' : ''}`}
              onClick={() => onActivateRow(app)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  onActivateRow(app);
                }
              }}
            >
              <div
                className="app-card-check"
                onClick={(e) => e.stopPropagation()}
                onKeyDown={(e) => e.stopPropagation()}
              >
                <CustomCheckbox
                  size="sm"
                  className="row-check"
                  checked={isChecked}
                  ariaLabel={interpolate(t.table.selectRow, {
                    name: app.name,
                  })}
                  onChange={() => onToggleSelect(app.id)}
                />
              </div>

              <div className="app-card-main">
                <AppIcon
                  name={app.name}
                  isBroken={app.isBroken}
                  iconUrl={icons[app.id]}
                />
                <div className="app-cell-meta">
                  <div className="app-cell-title-row">
                    <span className="app-name">{app.name}</span>
                    {app.isBroken && (
                      <span className="badge badge-danger">
                        {t.table.badgeBroken}
                      </span>
                    )}
                    {app.isSystem && (
                      <span className="badge badge-caution">
                        {t.table.badgeSystem}
                      </span>
                    )}
                  </div>
                  <span className="app-sub tabular">{subtitle}</span>
                  {isBrokenView && app.brokenReason && (
                    <span className="app-broken-note">
                      {formatBrokenReason(
                        app.brokenReason,
                        t.brokenReasons,
                        t.inspector.none,
                      )}
                    </span>
                  )}
                </div>
              </div>

              <div className="app-size-col" data-size-bytes={app.sizeBytes}>
                <span className="app-size-value">
                  {formatBytes(app.sizeBytes)}
                </span>
                <div className="size-bar-track" aria-hidden="true">
                  <div
                    className="size-bar-fill"
                    style={{ inlineSize: `${pct}%` }}
                  />
                </div>
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
}
