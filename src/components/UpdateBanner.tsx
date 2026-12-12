import { ArrowDownCircle, Loader2, RefreshCw, X } from "lucide-react";
import { computePercent, formatBytes } from "../utils/format";

export interface UpdateProgress {
  downloaded: number;
  total: number;
  phase: "idle" | "downloading" | "installing";
}

interface UpdateBannerProps {
  version: string;
  notes: string | null;
  hasActiveDownloads: boolean;
  progress: UpdateProgress;
  error: string | null;
  onInstall: () => void;
  onDismiss: () => void;
}

export function UpdateBanner({
  version,
  notes,
  hasActiveDownloads,
  progress,
  error,
  onInstall,
  onDismiss,
}: UpdateBannerProps) {
  const isBusy = progress.phase !== "idle";
  const percent = computePercent(progress.downloaded, progress.total);

  return (
    <div className="mb-5 rounded-2xl border-2 border-blue-200 bg-blue-50/90 p-4 shadow-sm">
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex items-start gap-3">
          <div className="mt-0.5 flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-blue-600 text-white">
            {isBusy ? (
              <Loader2 className="h-5 w-5 animate-spin" />
            ) : (
              <ArrowDownCircle className="h-5 w-5" />
            )}
          </div>
          <div className="min-w-0">
            <h3 className="text-sm font-bold text-blue-950">
              Update available — DrivePull v{version}
            </h3>
            {notes && !isBusy && (
              <p className="mt-0.5 line-clamp-2 text-xs leading-relaxed text-blue-900/80">
                {notes}
              </p>
            )}
            {hasActiveDownloads && !isBusy && (
              <p className="mt-1 text-xs font-medium text-blue-800">
                Active downloads will pause safely and resume after DrivePull restarts.
              </p>
            )}
            {progress.phase === "downloading" && (
              <p className="mt-1 text-xs font-medium text-blue-800">
                Downloading update...{" "}
                {progress.total > 0
                  ? `${formatBytes(progress.downloaded)} / ${formatBytes(progress.total)} (${percent}%)`
                  : formatBytes(progress.downloaded)}
              </p>
            )}
            {progress.phase === "installing" && (
              <p className="mt-1 text-xs font-medium text-blue-800">
                Installing update and restarting DrivePull...
              </p>
            )}
            {error && <p className="mt-1.5 text-xs font-medium text-red-700">{error}</p>}
          </div>
        </div>

        {!isBusy && (
          <div className="flex shrink-0 items-center gap-2">
            <button
              type="button"
              onClick={onInstall}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl bg-blue-600 px-4 py-2 text-xs font-semibold text-white shadow-sm transition hover:bg-blue-700 active:scale-[0.99]"
            >
              <RefreshCw className="h-3.5 w-3.5" />
              <span>{error ? "Try Again" : "Update & Restart"}</span>
            </button>
            <button
              type="button"
              onClick={onDismiss}
              title="Remind me later"
              className="cursor-pointer rounded-lg p-1.5 text-blue-700/70 transition hover:bg-blue-100 hover:text-blue-900"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        )}
      </div>

      {isBusy && (
        <div className="mt-3 h-2 w-full overflow-hidden rounded-full bg-blue-200/80">
          {progress.phase === "installing" || progress.total === 0 ? (
            <div className="h-full w-1/2 animate-pulse rounded-full bg-blue-600" />
          ) : (
            <div
              className="h-full rounded-full bg-blue-600 transition-all duration-200"
              style={{ width: `${percent}%` }}
            />
          )}
        </div>
      )}
    </div>
  );
}
