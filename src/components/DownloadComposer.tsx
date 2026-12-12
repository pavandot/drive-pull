import { useState } from "react";
import {
  AlertCircle,
  AlertTriangle,
  ClipboardPaste,
  Download,
  FolderPlus,
  Info,
  Link2,
  Loader2,
  X,
} from "lucide-react";
import type { ComposerFeedback } from "../types";

interface DownloadComposerProps {
  disabled: boolean;
  busyLabel: string | null;
  feedback: ComposerFeedback | null;
  onStartFromUrl: (url: string, createSubfolder: boolean) => Promise<boolean>;
  onClearFeedback: () => void;
}

function looksLikeDriveLink(value: string): boolean {
  const trimmed = value.trim().toLowerCase();
  return (
    trimmed.includes("drive.google.com") ||
    trimmed.includes("docs.google.com") ||
    trimmed.includes("drive.usercontent.google.com")
  );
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
  const [pasteHint, setPasteHint] = useState<string | null>(null);

  const isBusy = Boolean(busyLabel);
  const isDriveUrl = looksLikeDriveLink(url);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!url.trim() || disabled || isBusy) return;
    setPasteHint(null);
    const shouldClear = await onStartFromUrl(url.trim(), createSubfolder);
    if (shouldClear) {
      setUrl("");
    }
  };

  const handlePasteClick = async () => {
    if (disabled || isBusy) return;
    setPasteHint(null);
    try {
      const text = await navigator.clipboard.readText();
      const cleaned = text.trim();
      if (cleaned) {
        setUrl(cleaned);
        if (feedback) onClearFeedback();
      } else {
        setPasteHint("Your clipboard is empty. Please copy a Google Drive link first.");
      }
    } catch {
      // Fallback: focus the input so the user can press Ctrl+V / Cmd+V directly
      const input = document.getElementById("drive-url-input");
      input?.focus();
      setPasteHint("Please press Ctrl+V to paste your link.");
    }
  };

  const feedbackMeta =
    feedback?.tone === "info"
      ? {
          container: "bg-primary-container/90 text-on-primary-container",
          Icon: Info,
        }
      : feedback?.tone === "warning"
        ? {
            container: "bg-warning-container text-on-warning-container",
            Icon: AlertTriangle,
          }
        : {
            container: "bg-error-container text-on-error-container",
            Icon: AlertCircle,
          };

  return (
    <form
      onSubmit={handleSubmit}
      className="rounded-[28px] border border-outline-variant bg-surface-card p-5 shadow-md-1 transition-all duration-200"
    >
      {/* Search-bar-inspired Google AI-era input shell */}
      <div className="flex flex-col gap-2.5 sm:flex-row sm:items-center">
        <div
          className={`ai-search-shell relative flex flex-1 items-center rounded-full border border-outline-variant/80 bg-surface-low ${
            isBusy ? "ai-search-shell-busy" : ""
          }`}
        >
          <Link2
            className={`pointer-events-none ml-4 h-4 w-4 shrink-0 transition-colors ${
              isDriveUrl ? "text-primary" : "text-on-surface-muted"
            }`}
          />
          <input
            id="drive-url-input"
            type="text"
            value={url}
            disabled={disabled || isBusy}
            onChange={(e) => {
              setUrl(e.target.value);
              if (pasteHint) setPasteHint(null);
              if (feedback) onClearFeedback();
            }}
            placeholder="Paste a Google Drive file or folder link..."
            aria-label="Google Drive link"
            className="w-full bg-transparent py-3 pr-2 pl-2.5 text-sm text-on-surface placeholder:text-on-surface-muted focus:outline-none disabled:cursor-not-allowed disabled:opacity-60"
          />

          {url ? (
            <button
              type="button"
              disabled={disabled || isBusy}
              onClick={() => {
                setUrl("");
                setPasteHint(null);
                if (feedback) onClearFeedback();
              }}
              aria-label="Clear link"
              title="Clear link"
              className="mr-2 inline-flex h-7 w-7 shrink-0 cursor-pointer items-center justify-center rounded-full text-on-surface-muted transition hover:bg-surface-container hover:text-on-surface disabled:opacity-40"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          ) : (
            <button
              type="button"
              disabled={disabled || isBusy}
              onClick={handlePasteClick}
              title="Paste link from clipboard"
              className="mr-1.5 inline-flex shrink-0 cursor-pointer items-center gap-1.5 rounded-full bg-surface-card px-3 py-1.5 text-xs font-medium text-on-surface-variant shadow-xs transition hover:bg-surface-container hover:text-on-surface disabled:cursor-not-allowed disabled:opacity-45"
            >
              <ClipboardPaste className="h-3.5 w-3.5 text-primary" />
              <span>Paste</span>
            </button>
          )}
        </div>

        <button
          type="submit"
          disabled={disabled || isBusy || !url.trim()}
          className="ai-primary-btn inline-flex shrink-0 cursor-pointer items-center justify-center gap-2 rounded-full px-6 py-3 text-sm font-medium text-on-primary transition-all duration-200 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-45 disabled:shadow-none"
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

      {/* Friendly folder option row */}
      <div className="mt-3.5 flex flex-wrap items-center justify-between gap-2 px-1">
        <button
          type="button"
          role="switch"
          aria-checked={createSubfolder}
          disabled={disabled || isBusy}
          onClick={() => setCreateSubfolder((v) => !v)}
          className="group inline-flex cursor-pointer items-center gap-2.5 text-left text-xs text-on-surface-variant transition hover:text-on-surface disabled:cursor-not-allowed disabled:opacity-50"
        >
          <span
            className={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors duration-200 ${
              createSubfolder ? "bg-primary" : "bg-surface-high"
            }`}
          >
            <span
              className={`inline-block h-3.5 w-3.5 transform rounded-full shadow-xs transition-all duration-200 ${
                createSubfolder
                  ? "translate-x-[18px] bg-on-primary"
                  : "translate-x-[3px] bg-surface-card dark:bg-on-surface-variant"
              }`}
            />
          </span>
          <span className="inline-flex items-center gap-1.5 font-medium">
            <FolderPlus className="h-3.5 w-3.5 text-on-surface-muted transition group-hover:text-primary" />
            <span>Save in a separate folder</span>
          </span>
          <span className="hidden text-on-surface-muted sm:inline">
            {createSubfolder
              ? "— keeps files neatly organised"
              : "— saves directly in the chosen folder"}
          </span>
        </button>
      </div>

      {pasteHint && !feedback && (
        <p className="mt-2.5 px-1 text-xs text-on-surface-muted">{pasteHint}</p>
      )}

      {feedback && (
        <div
          role="status"
          className={`mt-3.5 flex items-start justify-between gap-2.5 rounded-2xl px-4 py-3 text-xs font-medium ${feedbackMeta.container}`}
        >
          <div className="flex items-start gap-2.5">
            <feedbackMeta.Icon className="mt-0.5 h-4 w-4 shrink-0" />
            <span className="leading-relaxed">{feedback.text}</span>
          </div>
          <button
            type="button"
            onClick={onClearFeedback}
            aria-label="Dismiss message"
            className="shrink-0 cursor-pointer rounded-full p-0.5 opacity-70 transition hover:opacity-100"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}
    </form>
  );
}
