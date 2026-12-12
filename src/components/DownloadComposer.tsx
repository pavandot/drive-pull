import { useState } from "react";
import { Download, Loader2 } from "lucide-react";

interface DownloadComposerProps {
  disabled: boolean;
  busyLabel: string | null;
  error: string | null;
  onStartFromUrl: (url: string, createSubfolder: boolean) => Promise<boolean>;
  onClearError: () => void;
}

export function DownloadComposer({
  disabled,
  busyLabel,
  error,
  onStartFromUrl,
  onClearError,
}: DownloadComposerProps) {
  const [url, setUrl] = useState("");
  const [createSubfolder, setCreateSubfolder] = useState(true);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!url.trim() || disabled || busyLabel) return;
    const started = await onStartFromUrl(url.trim(), createSubfolder);
    if (started) {
      setUrl("");
    }
  };

  return (
    <form
      onSubmit={handleSubmit}
      className="rounded-2xl border border-slate-200 bg-white p-4 shadow-sm"
    >
      <div className="flex flex-col gap-2.5 sm:flex-row">
        <input
          id="drive-url-input"
          type="text"
          value={url}
          disabled={disabled || Boolean(busyLabel)}
          onChange={(e) => {
            setUrl(e.target.value);
            if (error) onClearError();
          }}
          placeholder="Paste Google Drive link..."
          className="flex-1 rounded-xl border border-slate-300 bg-slate-50/70 px-3.5 py-2.5 text-sm text-slate-900 placeholder:text-slate-400 focus:border-blue-500 focus:bg-white focus:outline-none focus:ring-2 focus:ring-blue-100 disabled:cursor-not-allowed disabled:opacity-60"
        />

        <button
          type="submit"
          disabled={disabled || Boolean(busyLabel) || !url.trim()}
          className="inline-flex cursor-pointer items-center justify-center gap-2 rounded-xl bg-blue-600 px-5 py-2.5 text-sm font-semibold text-white shadow-sm transition hover:bg-blue-700 active:scale-[0.99] disabled:cursor-not-allowed disabled:opacity-50"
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

      <label className="mt-2.5 inline-flex cursor-pointer items-center gap-2 text-xs text-slate-500 select-none">
        <input
          type="checkbox"
          checked={createSubfolder}
          onChange={(e) => setCreateSubfolder(e.target.checked)}
          disabled={disabled}
          className="h-3.5 w-3.5 rounded border-slate-300 text-blue-600 focus:ring-blue-500"
        />
        <span>Create subfolder</span>
      </label>

      {error && (
        <div className="mt-3 rounded-xl border border-red-200 bg-red-50 px-3.5 py-2 text-xs text-red-700">
          {error}
        </div>
      )}
    </form>
  );
}
