import { useId, useRef, useState } from 'react';
import {
  Download,
  RotateCcw,
  Trash2,
} from 'lucide-react';
import { interpolate, useI18n } from '../i18n';
import { formatBytes, formatTimestamp } from '../lib/format';
import type {
  BackupRecord,
  OperationLogEntry,
  OperationStatus,
} from '../types';

interface BackupsLogsViewProps {
  logs: OperationLogEntry[];
  backups: BackupRecord[];
  onClearLogs: () => Promise<void>;
  onRestoreBackup: (backupId: string) => Promise<void>;
  onDeleteBackup: (backupId: string) => Promise<void>;
  onExportLogs: () => void;
}

type ConfirmAction =
  | { kind: 'clearLogs' }
  | { kind: 'restore'; backup: BackupRecord }
  | { kind: 'deleteBackup'; backup: BackupRecord }
  | null;

export function BackupsLogsView({
  logs,
  backups,
  onClearLogs,
  onRestoreBackup,
  onDeleteBackup,
  onExportLogs,
}: BackupsLogsViewProps) {
  const { locale, t } = useI18n();
  const [tab, setTab] = useState<'logs' | 'backups'>('logs');
  const [statusFilter, setStatusFilter] = useState<OperationStatus | 'all'>('all');
  const [pending, setPending] = useState<ConfirmAction>(null);
  const dialogRef = useRef<HTMLDialogElement | null>(null);
  const titleId = useId();

  const openConfirm = (action: ConfirmAction) => {
    setPending(action);
    const el = dialogRef.current;
    if (el && !el.open && typeof el.showModal === 'function') {
      el.showModal();
    }
  };

  const closeConfirm = () => {
    const el = dialogRef.current;
    if (el && el.open) {
      el.close();
    }
    setPending(null);
  };

  const handleConfirm = async () => {
    if (!pending) {
      return;
    }
    const current = pending;
    closeConfirm();
    if (current.kind === 'clearLogs') {
      await onClearLogs();
    } else if (current.kind === 'restore') {
      await onRestoreBackup(current.backup.id);
    } else if (current.kind === 'deleteBackup') {
      await onDeleteBackup(current.backup.id);
    }
  };

  const filteredLogs =
    statusFilter === 'all'
      ? logs
      : logs.filter((entry) => entry.status === statusFilter);

  const statusBadgeClass = (status: OperationStatus) =>
    status === 'success'
      ? 'badge-safe'
      : status === 'failed'
        ? 'badge-danger'
        : 'badge-caution';

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 12,
          flexWrap: 'wrap',
        }}
      >
        <div className="tab-bar" role="tablist" aria-label={t.nav.logs}>
          <button
            type="button"
            role="tab"
            aria-selected={tab === 'logs'}
            className={`tab-btn${tab === 'logs' ? ' active' : ''}`}
            onClick={() => setTab('logs')}
          >
            {t.logs.tabLogs} ({logs.length})
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === 'backups'}
            className={`tab-btn${tab === 'backups' ? ' active' : ''}`}
            onClick={() => setTab('backups')}
          >
            {t.logs.tabBackups} ({backups.length})
          </button>
        </div>

        {tab === 'logs' && (
          <div className="header-controls">
            <label htmlFor="log-status-filter" className="visually-hidden">
              {t.logs.filterAll}
            </label>
            <select
              id="log-status-filter"
              className="btn"
              value={statusFilter}
              onChange={(e) =>
                setStatusFilter(e.target.value as OperationStatus | 'all')
              }
            >
              <option value="all">{t.logs.filterAll}</option>
              <option value="success">{t.logs.statuses.success}</option>
              <option value="partial">{t.logs.statuses.partial}</option>
              <option value="simulated">{t.logs.statuses.simulated}</option>
              <option value="failed">{t.logs.statuses.failed}</option>
            </select>
            <button
              type="button"
              className="btn"
              disabled={logs.length === 0}
              onClick={onExportLogs}
            >
              <Download size={14} aria-hidden="true" />
              <span>{t.logs.exportJson}</span>
            </button>
            <button
              type="button"
              className="btn btn-danger-ghost"
              disabled={logs.length === 0}
              onClick={() => openConfirm({ kind: 'clearLogs' })}
            >
              <Trash2 size={14} aria-hidden="true" />
              <span>{t.logs.clearLogs}</span>
            </button>
          </div>
        )}
      </div>

      {tab === 'logs' && (
        filteredLogs.length === 0 ? (
          <div className="panel empty-state">
            <h2>{t.logs.emptyLogsTitle}</h2>
            <p>{t.logs.emptyLogsDesc}</p>
          </div>
        ) : (
          <div className="record-list">
            {filteredLogs.map((entry) => (
              <div key={entry.id} className="record-card">
                <div className="record-main">
                  <div className="record-title-row">
                    <span className="record-title">{entry.appName}</span>
                    <span className="badge badge-accent">
                      {t.logs.actions[entry.action]}
                    </span>
                    <span className={`badge ${statusBadgeClass(entry.status)}`}>
                      {t.logs.statuses[entry.status]}
                    </span>
                  </div>
                  <p className="record-detail">{entry.message}</p>
                </div>
                <div style={{ textAlign: 'end', fontSize: 12 }}>
                  <div className="tabular" style={{ fontWeight: 600 }}>
                    {formatBytes(entry.freedBytes)} ·{' '}
                    {interpolate(t.logs.itemCount, { count: entry.itemCount })}
                  </div>
                  <div className="app-sub tabular">
                    {formatTimestamp(entry.timestamp, locale)}
                  </div>
                </div>
              </div>
            ))}
          </div>
        )
      )}

      {tab === 'backups' && (
        backups.length === 0 ? (
          <div className="panel empty-state">
            <h2>{t.logs.emptyBackupsTitle}</h2>
            <p>{t.logs.emptyBackupsDesc}</p>
          </div>
        ) : (
          <div className="record-list">
            {backups.map((bkp) => (
              <div key={bkp.id} className="record-card">
                <div className="record-main">
                  <div className="record-title-row">
                    <span className="record-title">{bkp.appName}</span>
                    <span className="badge badge-accent">
                      {t.logs.actions[bkp.action]}
                    </span>
                    <span className="badge tabular">
                      {interpolate(t.logs.itemCount, { count: bkp.itemCount })}
                    </span>
                  </div>
                  <p className="record-detail mono" style={{ fontSize: 11.5 }}>
                    {bkp.id} · {formatTimestamp(bkp.createdAt, locale)} ·{' '}
                    {formatBytes(bkp.totalSizeBytes)}
                  </p>
                </div>
                <div className="row-actions">
                  <button
                    type="button"
                    className="btn btn-primary btn-sm"
                    onClick={() => openConfirm({ kind: 'restore', backup: bkp })}
                  >
                    <RotateCcw size={13} aria-hidden="true" />
                    <span>{t.logs.restoreBtn}</span>
                  </button>
                  <button
                    type="button"
                    className="btn btn-danger-ghost btn-sm"
                    onClick={() =>
                      openConfirm({ kind: 'deleteBackup', backup: bkp })
                    }
                  >
                    <Trash2 size={13} aria-hidden="true" />
                    <span>{t.logs.deleteBtn}</span>
                  </button>
                </div>
              </div>
            ))}
          </div>
        )
      )}

      <dialog
        ref={dialogRef}
        className="modal"
        aria-labelledby={titleId}
        onClose={() => setPending(null)}
      >
        {pending && (
          <>
            <div className="modal-header">
              <h1 id={titleId} className="modal-title">
                {pending.kind === 'clearLogs'
                  ? t.logs.clearConfirmTitle
                  : pending.kind === 'restore'
                    ? t.logs.restoreTitle
                    : t.logs.deleteBackupTitle}
              </h1>
            </div>
            <div className="modal-body">
              <p className="page-subtitle">
                {pending.kind === 'clearLogs'
                  ? t.logs.clearConfirmDesc
                  : pending.kind === 'restore'
                    ? interpolate(t.logs.restoreDesc, {
                        name: pending.backup.appName,
                        count: pending.backup.itemCount,
                      })
                    : interpolate(t.logs.deleteBackupDesc, {
                        name: pending.backup.appName,
                        size: formatBytes(pending.backup.totalSizeBytes),
                      })}
              </p>
            </div>
            <div className="modal-footer">
              <button
                type="button"
                className="btn"
                autoFocus
                onClick={closeConfirm}
              >
                {t.logs.cancel}
              </button>
              <button
                type="button"
                className={`btn ${pending.kind === 'restore' ? 'btn-primary' : 'btn-danger'}`}
                onClick={handleConfirm}
              >
                {pending.kind === 'clearLogs'
                  ? t.logs.clearLogs
                  : pending.kind === 'restore'
                    ? t.logs.confirmRestore
                    : t.logs.confirmDelete}
              </button>
            </div>
          </>
        )}
      </dialog>
    </div>
  );
}
