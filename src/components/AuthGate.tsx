import { useState } from "react";
import { CloudDownload, KeyRound, Loader2, ShieldCheck } from "lucide-react";
import type { AuthState } from "../types";

interface AuthGateProps {
  auth: AuthState;
  signingIn: boolean;
  authError: string | null;
  onSignIn: () => void;
  onCancelSignIn: () => void;
  onSaveOAuthConfig: (clientId: string, clientSecret: string) => Promise<void>;
}

export function AuthGate({
  auth,
  signingIn,
  authError,
  onSignIn,
  onCancelSignIn,
  onSaveOAuthConfig,
}: AuthGateProps) {
  const [clientId, setClientId] = useState("");
  const [clientSecret, setClientSecret] = useState("");
  const [savingConfig, setSavingConfig] = useState(false);
  const [configError, setConfigError] = useState<string | null>(null);

  if (auth.status === "not_configured") {
    const handleSave = async (e: React.FormEvent) => {
      e.preventDefault();
      setConfigError(null);
      setSavingConfig(true);
      try {
        await onSaveOAuthConfig(clientId, clientSecret);
      } catch (err) {
        setConfigError(String(err));
      } finally {
        setSavingConfig(false);
      }
    };

    return (
      <div className="mx-auto mt-6 max-w-lg rounded-2xl border border-slate-200 bg-white p-7 shadow-sm">
        <div className="mb-4 flex items-center gap-3">
          <div className="flex h-11 w-11 items-center justify-center rounded-xl bg-amber-100 text-amber-700">
            <KeyRound className="h-5 w-5" />
          </div>
          <div>
            <h2 className="text-lg font-semibold text-slate-900">One-Time App Setup</h2>
            <p className="text-sm text-slate-500">
              Google OAuth credentials were not baked into this dev build.
            </p>
          </div>
        </div>

        <p className="mb-4 text-sm leading-relaxed text-slate-600">
          Enter your Google Cloud Desktop OAuth Client ID and Secret below (see{" "}
          <span className="font-mono text-xs text-slate-800">README.md</span> for the 3-minute setup).
          When built via GitHub Actions with repository secrets, your friend will never see this screen.
        </p>

        <form onSubmit={handleSave} className="space-y-3">
          <div>
            <label className="mb-1 block text-xs font-medium text-slate-700">
              Google Client ID
            </label>
            <input
              type="text"
              value={clientId}
              onChange={(e) => setClientId(e.target.value)}
              placeholder="1234567890-xxxx.apps.googleusercontent.com"
              className="w-full rounded-lg border border-slate-300 px-3 py-2 text-sm focus:border-blue-500 focus:outline-none focus:ring-2 focus:ring-blue-100"
              required
            />
          </div>
          <div>
            <label className="mb-1 block text-xs font-medium text-slate-700">
              Google Client Secret
            </label>
            <input
              type="password"
              value={clientSecret}
              onChange={(e) => setClientSecret(e.target.value)}
              placeholder="GOCSPX-..."
              className="w-full rounded-lg border border-slate-300 px-3 py-2 text-sm focus:border-blue-500 focus:outline-none focus:ring-2 focus:ring-blue-100"
              required
            />
          </div>

          {configError && (
            <p className="rounded-lg bg-red-50 px-3 py-2 text-xs text-red-700">{configError}</p>
          )}

          <button
            type="submit"
            disabled={savingConfig}
            className="w-full rounded-xl bg-blue-600 px-4 py-2.5 text-sm font-semibold text-white transition hover:bg-blue-700 disabled:opacity-60"
          >
            {savingConfig ? "Saving..." : "Save Credentials & Continue"}
          </button>
        </form>
      </div>
    );
  }

  return (
    <div className="mx-auto mt-8 max-w-md rounded-2xl border border-slate-200 bg-white p-8 text-center shadow-sm">
      <div className="mx-auto mb-5 flex h-14 w-14 items-center justify-center rounded-2xl bg-blue-600 text-white shadow-md shadow-blue-200">
        <CloudDownload className="h-7 w-7" />
      </div>

      <span className="inline-block rounded-full bg-blue-50 px-3 py-1 text-xs font-semibold text-blue-700">
        Step 1 of 2
      </span>
      <h2 className="mt-3 text-xl font-bold text-slate-900">Sign in with your Google Account</h2>
      <p className="mt-2 text-sm leading-relaxed text-slate-600">
        Sign in first so DrivePull can download shared client folders directly to your computer — no
        broken Chrome downloads and no zip files to extract.
      </p>

      {authError && (
        <div className="mt-4 rounded-xl border border-red-200 bg-red-50 px-4 py-3 text-left text-sm text-red-700">
          {authError}
        </div>
      )}

      {signingIn ? (
        <div className="mt-6 space-y-3">
          <div className="flex items-center justify-center gap-2.5 rounded-xl border border-blue-200 bg-blue-50 px-4 py-3.5 text-sm font-medium text-blue-800">
            <Loader2 className="h-4 w-4 animate-spin" />
            <span>Finish signing in inside your browser...</span>
          </div>
          <button
            type="button"
            onClick={onCancelSignIn}
            className="text-xs font-medium text-slate-500 underline underline-offset-2 hover:text-slate-700"
          >
            Cancel and try again
          </button>
        </div>
      ) : (
        <button
          type="button"
          onClick={onSignIn}
          className="mt-6 flex w-full cursor-pointer items-center justify-center gap-3 rounded-xl bg-blue-600 px-5 py-3.5 text-sm font-semibold text-white shadow-sm transition hover:bg-blue-700 active:scale-[0.99]"
        >
          <GoogleMark />
          <span>Sign in with Google</span>
        </button>
      )}

      <div className="mt-5 flex items-center justify-center gap-1.5 text-xs text-slate-500">
        <ShieldCheck className="h-4 w-4 text-emerald-600" />
        <span>Read-only Google Drive access — we never modify or delete files.</span>
      </div>
    </div>
  );
}

export function GoogleMark() {
  return (
    <span className="flex h-5 w-5 items-center justify-center rounded-full bg-white">
      <svg viewBox="0 0 24 24" className="h-3.5 w-3.5" aria-hidden="true">
        <path
          fill="#4285F4"
          d="M23.49 12.27c0-.79-.07-1.54-.2-2.27H12v4.51h6.47a5.53 5.53 0 0 1-2.4 3.63v3.01h3.88c2.27-2.09 3.54-5.17 3.54-8.88z"
        />
        <path
          fill="#34A853"
          d="M12 24c3.24 0 5.95-1.07 7.94-2.91l-3.88-3.01c-1.07.72-2.44 1.15-4.06 1.15-3.12 0-5.77-2.11-6.72-4.95H1.27v3.1A12 12 0 0 0 12 24z"
        />
        <path
          fill="#FBBC05"
          d="M5.28 14.28A7.2 7.2 0 0 1 4.9 12c0-.79.14-1.56.38-2.28v-3.1H1.27A12 12 0 0 0 0 12c0 1.94.46 3.77 1.27 5.38l4.01-3.1z"
        />
        <path
          fill="#EA4335"
          d="M12 4.77c1.76 0 3.34.61 4.58 1.8l3.44-3.44C17.95 1.19 15.24 0 12 0A12 12 0 0 0 1.27 6.62l4.01 3.1c.95-2.84 3.6-4.95 6.72-4.95z"
        />
      </svg>
    </span>
  );
}
