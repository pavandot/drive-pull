import { useState } from "react";
import { Download, Link2, Loader2 } from "lucide-react";
import type { ComposerFeedback } from "../types";

interface DownloadComposerProps {
  disabled: boolean;
  busyLabel: string | null;
  feedback: ComposerFeedback | null;
  onStartFromUrl: (url: string, createSubfolder: boolean) => Promise<boolean>;
  onClearFeedback: () => void;
}

export function DownloadComposer({
  disabled,
  busyLabel,
  feedback,
  onStartFromUrl,
  onClearFeedback,
}: DownloadComposerProps) {
  const [url, setUrl] = useState("");
  const [createSubfolder, setCreateSubfolder] = useState(true);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!url.trim() || disabled || busyLabel) return;
    const shouldClear = await onStartFromUrl(url.trim(), createSubfolder);
    if (shouldClear) {
      setUrl("");
    }
  };

  const feedbackClass =
    feedback?.tone === "info"
      ? "bg-primary-container text-on-primary-container"
      : feedback?.tone === "warning"
        ? "bg-warning-container text-on-warning-container"
        : "bg-error-container text-on-error-container";

  return (
    <form
      onSubmit={handleSubmit}
      className="rounded-3xl border border-outline-variant/80 bg-surface-card p-5 shadow-md-1 transition-colors"
    >
      <div className="flex flex-col gap-2.5 sm:flex-row">
        <div className="relative flex-1">
          <Link2 className="pointer-events-none absolute top-1/2 left-4 h-4 w-4 -translate-y-1/2 text-on-surface-muted" />
          <input
            id="drive-url-input"
            type="text"
            value={url}
            disabled={disabled || Boolean(busyLabel)}
            onChange={(e) => {
              setUrl(e.target.value);
              if (feedback) onClearFeedback();
            }}
            placeholder="Paste Google Drive link..."
            className="w-full rounded-full border border-transparent bg-surface-low py-2.5 pr-4 pl-10 text-sm text-on-surface placeholder:text-on-surface-muted transition focus:border-primary focus:bg-surface-card focus:outline-none focus:ring-2 focus:ring-primary/20 disabled:cursor-not-allowed disabled:opacity-60"
          />
        </div>

        <button
          type="submit"
          disabled={disabled || Boolean(busyLabel) || !url.trim()}
          className="inline-flex cursor-pointer items-center justify-center gap-2 rounded-full bg-primary px-6 py-2.5 text-sm font-medium text-on-primary transition hover:bg-primary-hover active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-45"
        >
          {busyLabel ? (
            <>
              <Loader2 className="h-4 w-4 animate-spin" />
              <span>{busyLabel}</span>
            </>
          ) : (
            <>
              <Download className="h-4 w-4" />
              <span>Download</span>
            </>
          )}
        </button>
      </div>

      <label className="mt-3 ml-1 inline-flex cursor-pointer items-center gap-2 text-xs text-on-surface-variant select-none">
        <input
          type="checkbox"
          checked={createSubfolder}
          onChange={(e) => setCreateSubfolder(e.target.checked)}
          disabled={disabled}
          className="h-3.5 w-3.5 rounded accent-primary"
        />
        <span>Create subfolder</span>
      </label>

      {feedback && (
        <div className={`mt-3 rounded-2xl px-4 py-2.5 text-xs font-medium ${feedbackClass}`}>
          {feedback.text}
        </div>
      )}
    </form>
  );
}
