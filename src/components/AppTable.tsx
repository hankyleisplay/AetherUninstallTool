import { useEffect, useId, useRef } from 'react';
import {
  ArrowDown,
  ArrowUp,
  ArrowUpDown,
  SearchCheck,
  ShieldAlert,
  Trash2,
} from 'lucide-react';
import { interpolate, useI18n } from '../i18n';
import {
  formatBytes,
  formatDate,
  getAppInitials,
  getGlyphClass,
} from '../lib/format';
import type { InstalledApp, SortDirection, SortField } from '../types';

interface AppTableProps {
  apps: InstalledApp[];
  selectedIds: Set<string>;
  activeAppId: string | null;
  sortField: SortField;
  sortDirection: SortDirection;
  onSort: (field: SortField) => void;
  onToggleSelect: (id: string) => void;
  onToggleSelectAll: () => void;
  onActivateRow: (app: InstalledApp) => void;
  onUninstall: (app: InstalledApp) => void;
  onScanLeftovers: (app: InstalledApp) => void;
  onForceRemove: (app: InstalledApp) => void;
  statusMessage: string;
  isBrokenView: boolean;
}

export function AppTable({
  apps,
  selectedIds,
  activeAppId,
  sortField,
  sortDirection,
  onSort,
  onToggleSelect,
  onToggleSelectAll,
  onActivateRow,
  onUninstall,
  onScanLeftovers,
  onForceRemove,
  statusMessage,
  isBrokenView,
}: AppTableProps) {
  const { locale, t } = useI18n();
  const captionId = useId();
  const regionRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (regionRef.current) {
      regionRef.current.scrollLeft = 0;
    }
  }, [isBrokenView]);

  const allSelected =
    apps.length > 0 && apps.every((app) => selectedIds.has(app.id));
  const someSelected =
    !allSelected && apps.some((app) => selectedIds.has(app.id));

  const renderSortIcon = (field: SortField) => {
    if (sortField !== field) {
      return <ArrowUpDown size={13} aria-hidden="true" />;
    }
    return sortDirection === 'ascending' ? (
      <ArrowUp size={13} aria-hidden="true" />
    ) : (
      <ArrowDown size={13} aria-hidden="true" />
    );
  };

  if (apps.length === 0) {
    return (
      <div className="empty-state">
        <h2>{isBrokenView ? t.table.emptyBrokenTitle : t.table.emptyTitle}</h2>
        <p>{isBrokenView ? t.table.emptyBrokenDesc : t.table.emptyDesc}</p>
      </div>
    );
  }

  return (
    <>
      <p role="status" className="visually-hidden">
        {statusMessage}
      </p>
      <div
        ref={regionRef}
        role="region"
        aria-labelledby={captionId}
        tabIndex={0}
        className="table-region scroller"
      >
        <table className="data-table">
          <caption id={captionId} className="visually-hidden">
            {isBrokenView ? t.header.brokenTitle : t.table.caption}
          </caption>
          <thead>
            <tr>
              <th scope="col" className="col-check">
                <input
                  type="checkbox"
                  className="row-check"
                  aria-label={t.table.selectAll}
                  checked={allSelected}
                  ref={(el) => {
                    if (el) {
                      el.indeterminate = someSelected;
                    }
                  }}
                  onChange={onToggleSelectAll}
                />
              </th>
              <th
                scope="col"
                aria-sort={sortField === 'name' ? sortDirection : undefined}
              >
                <button
                  type="button"
                  className="sort-btn"
                  aria-description="Sortable"
                  onClick={() => onSort('name')}
                >
                  <span>{t.table.colName}</span>
                  <span className="sort-indicator">{renderSortIcon('name')}</span>
                </button>
              </th>
              <th
                scope="col"
                className="col-publisher"
                aria-sort={sortField === 'publisher' ? sortDirection : undefined}
              >
                <button
                  type="button"
                  className="sort-btn"
                  aria-description="Sortable"
                  onClick={() => onSort('publisher')}
                >
                  <span>{t.table.colPublisher}</span>
                  <span className="sort-indicator">
                    {renderSortIcon('publisher')}
                  </span>
                </button>
              </th>
              <th
                scope="col"
                className="col-version"
                aria-sort={sortField === 'version' ? sortDirection : undefined}
              >
                <button
                  type="button"
                  className="sort-btn"
                  aria-description="Sortable"
                  onClick={() => onSort('version')}
                >
                  <span>{t.table.colVersion}</span>
                  <span className="sort-indicator">
                    {renderSortIcon('version')}
                  </span>
                </button>
              </th>
              <th
                scope="col"
                className="col-num"
                aria-sort={sortField === 'sizeBytes' ? sortDirection : undefined}
              >
                <button
                  type="button"
                  className="sort-btn align-end"
                  aria-description="Sortable"
                  onClick={() => onSort('sizeBytes')}
                >
                  <span>{t.table.colSize}</span>
                  <span className="sort-indicator">
                    {renderSortIcon('sizeBytes')}
                  </span>
                </button>
              </th>
              <th
                scope="col"
                className="col-num col-date"
                aria-sort={
                  sortField === 'installDate' ? sortDirection : undefined
                }
              >
                <button
                  type="button"
                  className="sort-btn align-end"
                  aria-description="Sortable"
                  onClick={() => onSort('installDate')}
                >
                  <span>{t.table.colDate}</span>
                  <span className="sort-indicator">
                    {renderSortIcon('installDate')}
                  </span>
                </button>
              </th>
              <th scope="col" className="col-actions">
                {t.table.colActions}
              </th>
            </tr>
          </thead>
          <tbody>
            {apps.map((app) => {
              const isChecked = selectedIds.has(app.id);
              const isActive = activeAppId === app.id;
              return (
                <tr
                  key={app.id}
                  className={isActive ? 'selected' : undefined}
                  onClick={() => onActivateRow(app)}
                >
                  <td
                    className="col-check"
                    onClick={(e) => e.stopPropagation()}
                  >
                    <input
                      type="checkbox"
                      className="row-check"
                      checked={isChecked}
                      aria-label={interpolate(t.table.selectRow, {
                        name: app.name,
                      })}
                      onChange={() => onToggleSelect(app.id)}
                    />
                  </td>
                  <td>
                    <div className="app-cell">
                      <span
                        className={`app-glyph ${getGlyphClass(app.name, app.isBroken)}`}
                        aria-hidden="true"
                      >
                        {getAppInitials(app.name)}
                      </span>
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
                        <span className="app-sub">
                          {t.sources[app.source]}
                          {app.bundleOrPackageId
                            ? ` · ${app.bundleOrPackageId}`
                            : ''}
                        </span>
                      </div>
                    </div>
                  </td>
                  <td className="col-publisher" title={app.publisher}>
                    {app.publisher}
                  </td>
                  <td className="col-version mono" title={app.version}>
                    {app.version}
                  </td>
                  <td className="col-num" data-value={app.sizeBytes}>
                    {formatBytes(app.sizeBytes)}
                  </td>
                  <td
                    className="col-num col-date"
                    data-value={app.installDate ?? ''}
                  >
                    {formatDate(app.installDate, locale, t.table.unknownDate)}
                  </td>
                  <td
                    className="col-actions"
                    onClick={(e) => e.stopPropagation()}
                  >
                    <div className="row-actions">
                      <button
                        type="button"
                        className="btn btn-icon btn-sm"
                        aria-label={`${t.table.actionUninstall} ${app.name}`}
                        title={t.table.actionUninstall}
                        onClick={() => onUninstall(app)}
                      >
                        <Trash2 size={14} aria-hidden="true" />
                      </button>
                      <button
                        type="button"
                        className="btn btn-ghost btn-icon btn-sm"
                        aria-label={`${t.table.actionScan} ${app.name}`}
                        title={t.table.actionScan}
                        onClick={() => onScanLeftovers(app)}
                      >
                        <SearchCheck size={14} aria-hidden="true" />
                      </button>
                      <button
                        type="button"
                        className="btn btn-danger-ghost btn-icon btn-sm"
                        aria-label={`${t.table.actionForce} ${app.name}`}
                        title={t.table.actionForce}
                        onClick={() => onForceRemove(app)}
                      >
                        <ShieldAlert size={14} aria-hidden="true" />
                      </button>
                    </div>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </>
  );
}
