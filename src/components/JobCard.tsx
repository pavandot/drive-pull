import {
  AlertCircle,
  CheckCircle2,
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
  onPause: (jobId: string) => void;
  onResume: (jobId: string) => void;
  onCancel: (jobId: string) => void;
  onRemove: (jobId: string) => void;
  onOpenFolder: (path: string) => void;
  onReconnect: () => void;
}

export function JobCard({
  job,
  authExpired,
  onPause,
  onResume,
  onCancel,
  onRemove,
  onOpenFolder,
  onReconnect,
}: JobCardProps) {
  const percent =
    job.status === "completed"
      ? 100
      : computePercent(job.bytesTransferred, job.totalBytes);

  const isActive = job.status === "downloading" || job.status === "preparing";

  const statusMeta = getStatusMeta(job);

  return (
    <div className="rounded-2xl border border-slate-200 bg-white p-4 shadow-sm transition">
      {/* Header row */}
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 items-start gap-3">
          <div
            className={`mt-0.5 flex h-10 w-10 shrink-0 items-center justify-center rounded-xl ${
              job.status === "completed"
                ? "bg-emerald-50 text-emerald-600"
                : job.status === "failed"
                  ? "bg-red-50 text-red-600"
                  : job.status === "auth_expired" || job.status === "paused"
                    ? "bg-amber-50 text-amber-600"
                    : "bg-blue-50 text-blue-600"
            }`}
          >
            {job.isFolder ? (
              <Folder className="h-5 w-5" />
            ) : (
              <FileVideo className="h-5 w-5" />
            )}
          </div>

          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="truncate text-sm font-bold text-slate-900" title={job.itemName}>
                {job.itemName}
              </h3>
              <span
                className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-xs font-semibold ${statusMeta.badgeClass}`}
              >
                {job.status === "preparing" && <Loader2 className="h-3 w-3 animate-spin" />}
                {job.status === "completed" && <CheckCircle2 className="h-3 w-3" />}
                {(job.status === "failed" || job.status === "auth_expired") && (
                  <AlertCircle className="h-3 w-3" />
                )}
                {statusMeta.label}
              </span>
            </div>
            <p
              className="mt-0.5 truncate text-xs text-slate-500"
              title={job.finalPath}
            >
              Saving to: <span className="font-medium text-slate-700">{job.finalPath}</span>
            </p>
          </div>
        </div>

        {/* Dismiss button for non-active jobs */}
        {!isActive && (
          <button
            type="button"
            onClick={() => onRemove(job.id)}
            title="Remove from list (keeps downloaded files)"
            className="cursor-pointer rounded-lg p-1.5 text-slate-400 transition hover:bg-slate-100 hover:text-slate-600"
          >
            <Trash2 className="h-4 w-4" />
          </button>
        )}
      </div>

      {/* Progress bar */}
      <div className="mt-3.5">
        <div className="h-2.5 w-full overflow-hidden rounded-full bg-slate-100">
          {job.status === "preparing" && job.totalBytes === 0 ? (
            <div className="h-full w-1/3 animate-pulse rounded-full bg-blue-500" />
          ) : (
            <div
              className={`h-full rounded-full transition-all duration-300 ${statusMeta.barClass}`}
              style={{ width: `${percent}%` }}
            />
          )}
        </div>

        <div className="mt-2 flex flex-wrap items-center justify-between gap-2 text-xs text-slate-600">
          <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1">
            {job.totalBytes > 0 ? (
              <span className="font-semibold text-slate-800">
                {formatBytes(job.bytesTransferred)} / {formatBytes(job.totalBytes)} ({percent}%)
              </span>
            ) : job.bytesTransferred > 0 ? (
              <span className="font-semibold text-slate-800">
                {formatBytes(job.bytesTransferred)} downloaded
              </span>
            ) : (
              <span className="text-slate-500">
                {job.status === "preparing" ? "Checking folder contents..." : "Ready"}
              </span>
            )}

            {job.totalFiles > 0 && (
              <span className="text-slate-500">
                • {job.filesTransferred} / {job.totalFiles}{" "}
                {job.totalFiles === 1 ? "file" : "files"}
              </span>
            )}
          </div>

          {job.status === "downloading" && (
            <div className="flex items-center gap-2 font-medium text-blue-700">
              {job.speedBps > 0 && <span>{formatSpeed(job.speedBps)}</span>}
              {job.etaSeconds != null && job.etaSeconds > 0 && (
                <span className="text-slate-500">• {formatEta(job.etaSeconds)}</span>
              )}
            </div>
          )}
        </div>
      </div>

      {/* Currently downloading files */}
      {job.status === "downloading" && job.transferring.length > 0 && (
        <div className="mt-3 rounded-xl bg-slate-50 p-2.5">
          <p className="mb-1.5 text-[11px] font-semibold uppercase tracking-wide text-slate-400">
            Active files
          </p>
          <div className="space-y-1.5">
            {job.transferring.slice(0, 3).map((file) => (
              <div key={file.name} className="flex items-center gap-2 text-xs">
                <span className="min-w-0 flex-1 truncate text-slate-700" title={file.name}>
                  {file.name}
                </span>
                <div className="h-1.5 w-20 shrink-0 overflow-hidden rounded-full bg-slate-200">
                  <div
                    className="h-full rounded-full bg-blue-500 transition-all duration-300"
                    style={{ width: `${Math.min(100, Math.max(0, file.percentage))}%` }}
                  />
                </div>
                <span className="w-9 shrink-0 text-right tabular-nums text-slate-500">
                  {Math.round(file.percentage)}%
                </span>
              </div>
            ))}
          </div>
        </div>
      )}

      {/* Error / info message */}
      {job.errorMessage && (
        <div
          className={`mt-3 rounded-xl px-3.5 py-2.5 text-xs leading-relaxed ${
            job.status === "paused" || job.status === "auth_expired"
              ? "border border-amber-200 bg-amber-50 text-amber-900"
              : "border border-red-200 bg-red-50 text-red-700"
          }`}
        >
          {job.errorMessage}
        </div>
      )}

      {/* Action buttons */}
      <div className="mt-3.5 flex flex-wrap items-center gap-2">
        {isActive && (
          <>
            <button
              type="button"
              onClick={() => onPause(job.id)}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-xs font-semibold text-slate-700 transition hover:bg-slate-50"
            >
              <Pause className="h-3.5 w-3.5" />
              <span>Pause</span>
            </button>
            <button
              type="button"
              onClick={() => onCancel(job.id)}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs font-medium text-slate-500 transition hover:border-red-200 hover:bg-red-50 hover:text-red-600"
            >
              <X className="h-3.5 w-3.5" />
              <span>Cancel</span>
            </button>
          </>
        )}

        {job.status === "paused" && (
          <button
            type="button"
            disabled={authExpired}
            onClick={() => onResume(job.id)}
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg bg-blue-600 px-3.5 py-1.5 text-xs font-semibold text-white transition hover:bg-blue-700 disabled:cursor-not-allowed disabled:opacity-50"
          >
            <Play className="h-3.5 w-3.5" />
            <span>Resume Download</span>
          </button>
        )}

        {job.status === "auth_expired" &&
          (authExpired ? (
            <button
              type="button"
              onClick={onReconnect}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg bg-amber-600 px-3.5 py-1.5 text-xs font-semibold text-white transition hover:bg-amber-700"
            >
              <span>Sign in again to resume</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={() => onResume(job.id)}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg bg-blue-600 px-3.5 py-1.5 text-xs font-semibold text-white transition hover:bg-blue-700"
            >
              <Play className="h-3.5 w-3.5" />
              <span>Resume Download</span>
            </button>
          ))}

        {(job.status === "failed" || job.status === "cancelled") && (
          <button
            type="button"
            disabled={authExpired}
            onClick={() => onResume(job.id)}
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg bg-blue-600 px-3.5 py-1.5 text-xs font-semibold text-white transition hover:bg-blue-700 disabled:cursor-not-allowed disabled:opacity-50"
          >
            <RotateCcw className="h-3.5 w-3.5" />
            <span>
              {job.status === "failed" ? "Retry Remaining Files" : "Start Again"}
            </span>
          </button>
        )}

        {(job.status === "completed" ||
          job.status === "paused" ||
          job.status === "failed") && (
          <button
            type="button"
            onClick={() => onOpenFolder(job.finalPath)}
            className={`inline-flex cursor-pointer items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-xs font-semibold transition ${
              job.status === "completed"
                ? "bg-emerald-600 text-white hover:bg-emerald-700"
                : "border border-slate-300 bg-white text-slate-700 hover:bg-slate-50"
            }`}
          >
            <FolderOpen className="h-3.5 w-3.5" />
            <span>Open Folder</span>
          </button>
        )}
      </div>
    </div>
  );
}

function getStatusMeta(job: DownloadJob): {
  label: string;
  badgeClass: string;
  barClass: string;
} {
  switch (job.status) {
    case "preparing":
      return {
        label: "Checking folder...",
        badgeClass: "bg-blue-50 text-blue-700",
        barClass: "bg-blue-500",
      };
    case "downloading":
      return {
        label: "Downloading",
        badgeClass: "bg-blue-100 text-blue-800",
        barClass: "bg-blue-600",
      };
    case "paused":
      return {
        label: "Paused",
        badgeClass: "bg-amber-100 text-amber-800",
        barClass: "bg-amber-500",
      };
    case "completed":
      return {
        label: "Downloaded & Verified",
        badgeClass: "bg-emerald-100 text-emerald-800",
        barClass: "bg-emerald-500",
      };
    case "auth_expired":
      return {
        label: "Sign-in Expired",
        badgeClass: "bg-amber-100 text-amber-800",
        barClass: "bg-amber-500",
      };
    case "failed":
      return {
        label:
          job.failedCount > 1
            ? `${job.failedCount} Files Failed`
            : "Needs Attention",
        badgeClass: "bg-red-100 text-red-700",
        barClass: "bg-red-500",
      };
    case "cancelled":
      return {
        label: "Cancelled",
        badgeClass: "bg-slate-100 text-slate-600",
        barClass: "bg-slate-400",
      };
  }
}
