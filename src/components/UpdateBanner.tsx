import { ArrowDownCircle, Loader2, RefreshCw, X } from "lucide-react";
import { computePercent, formatBytes } from "../utils/format";

export interface UpdateProgress {
  downloaded: number;
  total: number;
  phase: "idle" | "downloading" | "installing";
}

export const UPDATE_DISABLED_TOOLTIP =
  "Finish or pause active downloads before updating";

interface UpdateBannerProps {
  version: string;
  notes: string | null;
  progress: UpdateProgress;
  error: string | null;
  hasActiveDownloads: boolean;
  onInstall: () => void;
  onDismiss: () => void;
}

export function UpdateBanner({
  version,
  notes,
  progress,
  error,
  hasActiveDownloads,
  onInstall,
  onDismiss,
}: UpdateBannerProps) {
  const isBusy = progress.phase !== "idle";
  const percent = computePercent(progress.downloaded, progress.total);

  return (
    <div className="mb-4 rounded-3xl bg-primary-container px-5 py-4 text-on-primary-container shadow-md-1">
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex min-w-0 items-center gap-3.5">
          <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-2xl bg-primary text-on-primary">
            {isBusy ? (
              <Loader2 className="h-4.5 w-4.5 animate-spin" />
            ) : (
              <ArrowDownCircle className="h-4.5 w-4.5" />
            )}
          </div>
          <div className="min-w-0">
            <h3 className="text-sm font-medium">Update available — v{version}</h3>
            {notes && !isBusy && (
              <p className="truncate text-xs opacity-80" title={notes}>
                {notes}
              </p>
            )}
            {progress.phase === "downloading" && (
              <p className="text-xs font-medium tabular-nums">
                Downloading{" "}
                {progress.total > 0
                  ? `${formatBytes(progress.downloaded)} / ${formatBytes(progress.total)} (${percent}%)`
                  : formatBytes(progress.downloaded)}
              </p>
            )}
            {progress.phase === "installing" && (
              <p className="text-xs font-medium">Installing &amp; restarting...</p>
            )}
            {error && <p className="mt-1 text-xs font-medium text-error">{error}</p>}
          </div>
        </div>

        {!isBusy && (
          <div className="flex shrink-0 items-center gap-1.5">
            <span
              className="group relative inline-flex"
              title={hasActiveDownloads ? UPDATE_DISABLED_TOOLTIP : undefined}
            >
              <button
                type="button"
                disabled={hasActiveDownloads}
                onClick={onInstall}
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-primary px-4 py-2 text-xs font-medium text-on-primary transition hover:bg-primary-hover active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-45"
              >
                <RefreshCw className="h-3.5 w-3.5" />
                <span>{error ? "Retry" : "Update"}</span>
              </button>
              {hasActiveDownloads && (
                <span
                  role="tooltip"
                  className="pointer-events-none absolute top-full right-0 z-20 mt-2 w-max max-w-[240px] rounded-xl bg-on-surface px-3 py-1.5 text-[11px] font-medium text-surface opacity-0 shadow-md-2 transition-opacity duration-150 group-hover:opacity-100"
                >
                  {UPDATE_DISABLED_TOOLTIP}
                </span>
              )}
            </span>
            <button
              type="button"
              onClick={onDismiss}
              title="Later"
              aria-label="Dismiss update"
              className="cursor-pointer rounded-full p-2 text-on-primary-container/70 transition hover:bg-primary/15 hover:text-on-primary-container"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        )}
      </div>

      {isBusy && (
        <div className="mt-3 h-1.5 w-full overflow-hidden rounded-full bg-on-primary-container/15">
          {progress.phase === "installing" || progress.total === 0 ? (
            <div className="animate-md-indeterminate h-full w-1/3 rounded-full bg-primary" />
          ) : (
            <div
              className="h-full rounded-full bg-primary transition-all duration-200"
              style={{ width: `${percent}%` }}
            />
          )}
        </div>
      )}
    </div>
  );
}
