import {
  AlertCircle,
  ArrowDown,
  ArrowUp,
  CheckCircle2,
  Clock,
  FileVideo,
  Folder,
  FolderOpen,
  Loader2,
  Pause,
  Play,
  RotateCcw,
  Trash2,
  X,
} from "lucide-react";
import type { DownloadJob } from "../types";
import { computePercent, formatBytes, formatEta, formatSpeed } from "../utils/format";

interface JobCardProps {
  job: DownloadJob;
  authExpired: boolean;
  disableActions?: boolean;
  highlighted?: boolean;
  queuePosition?: number;
  queueTotal?: number;
  hasActiveDownload?: boolean;
  onPause: (jobId: string) => void;
  onResume: (jobId: string) => void;
  onCancel: (jobId: string) => void;
  onRemove: (jobId: string) => void;
  onOpenFolder: (path: string) => void;
  onReconnect: () => void;
  onMoveUp?: (jobId: string) => void;
  onMoveDown?: (jobId: string) => void;
  onStartNow?: (jobId: string) => void;
}

export function JobCard({
  job,
  authExpired,
  disableActions = false,
  highlighted = false,
  queuePosition,
  queueTotal,
  hasActiveDownload = false,
  onPause,
  onResume,
  onCancel,
  onRemove,
  onOpenFolder,
  onReconnect,
  onMoveUp,
  onMoveDown,
  onStartNow,
}: JobCardProps) {
  const percent =
    job.status === "completed"
      ? 100
      : computePercent(job.bytesTransferred, job.totalBytes);

  const isActive = job.status === "downloading" || job.status === "preparing";
  const isQueued = job.status === "queued";
  const showProgressBar = !isQueued || job.bytesTransferred > 0;
  const statusMeta = getStatusMeta(job, queuePosition);

  const canMoveUp = isQueued && queuePosition !== undefined && queuePosition > 1;
  const canMoveDown =
    isQueued &&
    queuePosition !== undefined &&
    queueTotal !== undefined &&
    queuePosition < queueTotal;

  // Compact single-row layout for completed ("Verified") downloads so large histories stay tidy.
  if (job.status === "completed") {
    return (
      <div
        id={`job-card-${job.id}`}
        className={`flex items-center justify-between gap-3 rounded-2xl border bg-surface-card px-4 py-3 shadow-md-1 transition-all duration-300 ${
          highlighted
            ? "border-primary ring-2 ring-primary/35 ring-offset-2 ring-offset-surface"
            : "border-outline-variant/80"
        }`}
      >
        <div className="flex min-w-0 items-center gap-3">
          <div
            className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-xl ${statusMeta.iconClass}`}
          >
            {job.isFolder ? (
              <Folder className="h-4.5 w-4.5" />
            ) : (
              <FileVideo className="h-4.5 w-4.5" />
            )}
          </div>

          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <h3
                className="truncate text-sm font-medium tracking-[-0.01em] text-on-surface"
                title={job.itemName}
              >
                {job.itemName}
              </h3>
              <span
                className={`inline-flex shrink-0 items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-medium ${statusMeta.badgeClass}`}
              >
                <CheckCircle2 className="h-3 w-3" />
                {statusMeta.label}
              </span>
            </div>
            <p
              className="mt-0.5 truncate text-xs tabular-nums text-on-surface-muted"
              title={job.finalPath}
            >
              {job.totalBytes > 0 && `${formatBytes(job.totalBytes)} • `}
              {job.totalFiles > 0 &&
                `${job.totalFiles} ${job.totalFiles === 1 ? "file" : "files"} • `}
              {job.finalPath}
            </p>
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            onClick={() => onOpenFolder(job.finalPath)}
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-success-container px-3 py-1.5 text-xs font-medium text-on-success-container transition hover:brightness-95 dark:hover:brightness-110"
          >
            <FolderOpen className="h-3.5 w-3.5" />
            <span className="hidden sm:inline">Open Folder</span>
          </button>
          <button
            type="button"
            onClick={() => onRemove(job.id)}
            title="Remove from list"
            aria-label="Remove download from list"
            className="cursor-pointer rounded-full p-1.5 text-on-surface-muted transition hover:bg-surface-container hover:text-on-surface"
          >
            <Trash2 className="h-4 w-4" />
          </button>
        </div>
      </div>
    );
  }

  return (
    <div
      id={`job-card-${job.id}`}
      className={`rounded-3xl border bg-surface-card p-5 shadow-md-1 transition-all duration-300 ${
        highlighted
          ? "border-primary ring-2 ring-primary/35 ring-offset-2 ring-offset-surface"
          : "border-outline-variant/80"
      }`}
    >
      {/* Header row */}
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 items-center gap-3.5">
          <div
            className={`flex h-10 w-10 shrink-0 items-center justify-center rounded-2xl ${statusMeta.iconClass}`}
          >
            {job.isFolder ? (
              <Folder className="h-5 w-5" />
            ) : (
              <FileVideo className="h-5 w-5" />
            )}
          </div>

          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <h3
                className="truncate text-[15px] font-medium tracking-[-0.01em] text-on-surface"
                title={job.itemName}
              >
                {job.itemName}
              </h3>
              <span
                className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-medium tabular-nums ${statusMeta.badgeClass}`}
              >
                {job.status === "queued" && <Clock className="h-3 w-3" />}
                {job.status === "preparing" && <Loader2 className="h-3 w-3 animate-spin" />}
                {(job.status === "failed" || job.status === "auth_expired") && (
                  <AlertCircle className="h-3 w-3" />
                )}
                {statusMeta.label}
              </span>
            </div>
            <p
              className="mt-0.5 truncate text-xs text-on-surface-muted"
              title={job.finalPath}
            >
              {job.finalPath}
            </p>
          </div>
        </div>

        {!isActive && (
          <button
            type="button"
            onClick={() => onRemove(job.id)}
            title={isQueued ? "Remove from queue" : "Remove"}
            aria-label={isQueued ? "Remove from queue" : "Remove download"}
            className="cursor-pointer rounded-full p-2 text-on-surface-muted transition hover:bg-surface-container hover:text-on-surface"
          >
            <Trash2 className="h-4 w-4" />
          </button>
        )}
      </div>

      {/* Material 3 Linear Progress Indicator */}
      {showProgressBar && (
        <div className="mt-4">
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-surface-high">
            {job.status === "preparing" && job.totalBytes === 0 ? (
              <div className="animate-md-indeterminate h-full w-1/3 rounded-full bg-primary" />
            ) : (
              <div
                className={`h-full rounded-full transition-all duration-300 ${statusMeta.barClass}`}
                style={{ width: `${percent}%` }}
              />
            )}
          </div>

          <div className="mt-2 flex flex-wrap items-center justify-between gap-2 text-xs text-on-surface-muted">
            <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
              {job.totalBytes > 0 ? (
                <span className="font-medium tabular-nums text-on-surface">
                  {formatBytes(job.bytesTransferred)} / {formatBytes(job.totalBytes)} ({percent}%)
                </span>
              ) : job.bytesTransferred > 0 ? (
                <span className="font-medium tabular-nums text-on-surface">
                  {formatBytes(job.bytesTransferred)}
                </span>
              ) : (
                <span>{job.status === "preparing" ? "Checking files..." : ""}</span>
              )}

              {job.totalFiles > 0 && (
                <span className="tabular-nums">
                  • {job.filesTransferred}/{job.totalFiles} files
                </span>
              )}
            </div>

            {job.status === "downloading" && (
              <div className="flex items-center gap-2 font-medium tabular-nums text-primary">
                {job.speedBps > 0 && <span>{formatSpeed(job.speedBps)}</span>}
                {job.etaSeconds != null && job.etaSeconds > 0 && (
                  <span className="font-normal text-on-surface-muted">
                    • {formatEta(job.etaSeconds)}
                  </span>
                )}
              </div>
            )}
          </div>
        </div>
      )}

      {/* Active files */}
      {job.status === "downloading" && job.transferring.length > 0 && (
        <div className="mt-3 space-y-2 rounded-2xl bg-surface-low px-3.5 py-2.5">
          {job.transferring.slice(0, 3).map((file) => (
            <div key={file.name} className="flex items-center gap-2.5 text-xs">
              <span
                className="min-w-0 flex-1 truncate text-on-surface-variant"
                title={file.name}
              >
                {file.name}
              </span>
              <div className="h-1.5 w-16 shrink-0 overflow-hidden rounded-full bg-surface-high">
                <div
                  className="h-full rounded-full bg-primary transition-all duration-300"
                  style={{ width: `${Math.min(100, Math.max(0, file.percentage))}%` }}
                />
              </div>
              <span className="w-8 shrink-0 text-right tabular-nums text-on-surface-muted">
                {Math.round(file.percentage)}%
              </span>
            </div>
          ))}
        </div>
      )}

      {/* Error / status note */}
      {job.errorMessage && (
        <div
          className={`mt-3 rounded-2xl px-3.5 py-2.5 text-xs ${
            job.status === "paused" || job.status === "auth_expired"
              ? "bg-warning-container text-on-warning-container"
              : "bg-error-container text-on-error-container"
          }`}
        >
          {job.errorMessage}
        </div>
      )}

      {/* Material 3 Pill Actions */}
      <div className="mt-4 flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          {isActive && (
            <>
              <button
                type="button"
                onClick={() => onPause(job.id)}
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-surface-container px-4 py-1.5 text-xs font-medium text-on-surface transition hover:bg-surface-high"
              >
                <Pause className="h-3.5 w-3.5" />
                <span>Pause</span>
              </button>
              <button
                type="button"
                onClick={() => onCancel(job.id)}
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-outline-variant px-4 py-1.5 text-xs font-medium text-on-surface-variant transition hover:border-error/40 hover:bg-error-container hover:text-on-error-container"
              >
                <X className="h-3.5 w-3.5" />
                <span>Cancel</span>
              </button>
            </>
          )}

          {isQueued && onStartNow && (
            <button
              type="button"
              disabled={authExpired || disableActions}
              onClick={() => onStartNow(job.id)}
              title={
                hasActiveDownload
                  ? "Start immediately and move the active download to #1 in queue"
                  : "Start downloading now"
              }
              className={`inline-flex cursor-pointer items-center gap-1.5 rounded-full px-4 py-1.5 text-xs font-medium transition disabled:cursor-not-allowed disabled:opacity-45 ${
                hasActiveDownload
                  ? "bg-primary-container text-on-primary-container hover:bg-primary hover:text-on-primary"
                  : "bg-primary text-on-primary hover:bg-primary-hover"
              }`}
            >
              <Play className="h-3.5 w-3.5" />
              <span>Start now</span>
            </button>
          )}

          {job.status === "paused" && (
            <button
              type="button"
              disabled={authExpired || disableActions}
              onClick={() => onResume(job.id)}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-primary px-4 py-1.5 text-xs font-medium text-on-primary transition hover:bg-primary-hover disabled:cursor-not-allowed disabled:opacity-45"
            >
              <Play className="h-3.5 w-3.5" />
              <span>Resume</span>
            </button>
          )}

          {job.status === "auth_expired" &&
            (authExpired ? (
              <button
                type="button"
                disabled={disableActions}
                onClick={onReconnect}
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-warning px-4 py-1.5 text-xs font-medium text-on-warning transition hover:bg-warning-hover disabled:cursor-not-allowed disabled:opacity-45"
              >
                <span>Sign in</span>
              </button>
            ) : (
              <button
                type="button"
                disabled={disableActions}
                onClick={() => onResume(job.id)}
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-primary px-4 py-1.5 text-xs font-medium text-on-primary transition hover:bg-primary-hover disabled:cursor-not-allowed disabled:opacity-45"
              >
                <Play className="h-3.5 w-3.5" />
                <span>Resume</span>
              </button>
            ))}

          {(job.status === "failed" || job.status === "cancelled") && (
            <button
              type="button"
              disabled={authExpired || disableActions}
              onClick={() => onResume(job.id)}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-primary px-4 py-1.5 text-xs font-medium text-on-primary transition hover:bg-primary-hover disabled:cursor-not-allowed disabled:opacity-45"
            >
              <RotateCcw className="h-3.5 w-3.5" />
              <span>Retry</span>
            </button>
          )}

          {(job.status === "paused" || job.status === "failed") && (
            <button
              type="button"
              onClick={() => onOpenFolder(job.finalPath)}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-outline-variant bg-surface-card px-4 py-1.5 text-xs font-medium text-on-surface-variant transition hover:bg-surface-container hover:text-on-surface"
            >
              <FolderOpen className="h-3.5 w-3.5" />
              <span>Open Folder</span>
            </button>
          )}
        </div>

        {/* Queue reorder controls */}
        {isQueued && queueTotal !== undefined && queueTotal > 1 && onMoveUp && onMoveDown && (
          <div className="inline-flex items-center rounded-full border border-outline-variant bg-surface-low p-0.5">
            <button
              type="button"
              disabled={!canMoveUp}
              onClick={() => onMoveUp(job.id)}
              title="Move up in queue"
              aria-label="Move up in queue"
              className="inline-flex h-7 w-7 cursor-pointer items-center justify-center rounded-full text-on-surface-variant transition hover:bg-surface-container hover:text-on-surface disabled:cursor-not-allowed disabled:opacity-35 disabled:hover:bg-transparent"
            >
              <ArrowUp className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              disabled={!canMoveDown}
              onClick={() => onMoveDown(job.id)}
              title="Move down in queue"
              aria-label="Move down in queue"
              className="inline-flex h-7 w-7 cursor-pointer items-center justify-center rounded-full text-on-surface-variant transition hover:bg-surface-container hover:text-on-surface disabled:cursor-not-allowed disabled:opacity-35 disabled:hover:bg-transparent"
            >
              <ArrowDown className="h-3.5 w-3.5" />
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

function getStatusMeta(
  job: DownloadJob,
  queuePosition?: number,
): {
  label: string;
  badgeClass: string;
  iconClass: string;
  barClass: string;
} {
  switch (job.status) {
    case "queued":
      return {
        label: queuePosition !== undefined ? `Queued • #${queuePosition}` : "Queued",
        badgeClass: "bg-surface-container text-on-surface-variant",
        iconClass: "bg-surface-container text-on-surface-variant",
        barClass: "bg-outline",
      };
    case "preparing":
      return {
        label: "Preparing",
        badgeClass: "bg-primary-container text-on-primary-container",
        iconClass: "bg-primary-container text-on-primary-container",
        barClass: "bg-primary",
      };
    case "downloading":
      return {
        label: "Downloading",
        badgeClass: "bg-primary-container text-on-primary-container",
        iconClass: "bg-primary-container text-on-primary-container",
        barClass: "bg-primary",
      };
    case "paused":
      return {
        label: "Paused",
        badgeClass: "bg-warning-container text-on-warning-container",
        iconClass: "bg-warning-container text-on-warning-container",
        barClass: "bg-warning",
      };
    case "completed":
      return {
        label: "Verified",
        badgeClass: "bg-success-container text-on-success-container",
        iconClass: "bg-success-container text-on-success-container",
        barClass: "bg-success",
      };
    case "auth_expired":
      return {
        label: "Expired",
        badgeClass: "bg-warning-container text-on-warning-container",
        iconClass: "bg-warning-container text-on-warning-container",
        barClass: "bg-warning",
      };
    case "failed":
      return {
        label: job.failedCount > 1 ? `${job.failedCount} Failed` : "Failed",
        badgeClass: "bg-error-container text-on-error-container",
        iconClass: "bg-error-container text-on-error-container",
        barClass: "bg-error",
      };
    case "cancelled":
      return {
        label: "Cancelled",
        badgeClass: "bg-neutral-container text-on-neutral-container",
        iconClass: "bg-neutral-container text-on-neutral-container",
        barClass: "bg-outline",
      };
  }
}
