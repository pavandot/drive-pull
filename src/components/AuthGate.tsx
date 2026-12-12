import { useState } from "react";
import { KeyRound, Loader2, ShieldCheck } from "lucide-react";
import type { AuthState } from "../types";
import { DrivePullMark } from "./DrivePullMark";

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
      <div className="mx-auto mt-8 max-w-md rounded-[28px] border border-outline-variant bg-surface-card p-7 shadow-md-1">
        <div className="mb-5 flex items-center gap-3.5">
          <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-warning-container text-on-warning-container">
            <KeyRound className="h-5 w-5" />
          </div>
          <div>
            <h2 className="text-base font-medium tracking-[-0.015em] text-on-surface">
              Google OAuth Setup
            </h2>
            <p className="text-xs text-on-surface-muted">
              One-time desktop client credentials
            </p>
          </div>
        </div>

        <form onSubmit={handleSave} className="space-y-4">
          <div>
            <label className="mb-1.5 block text-xs font-medium text-on-surface-variant">
              Client ID
            </label>
            <input
              type="text"
              value={clientId}
              onChange={(e) => setClientId(e.target.value)}
              placeholder="1234567890-xxxx.apps.googleusercontent.com"
              className="w-full rounded-2xl border border-outline-variant bg-surface-low px-4 py-2.5 text-sm text-on-surface placeholder:text-on-surface-muted transition focus:border-primary focus:bg-surface-card focus:outline-none focus:ring-2 focus:ring-primary/20"
              required
            />
          </div>
          <div>
            <label className="mb-1.5 block text-xs font-medium text-on-surface-variant">
              Client Secret
            </label>
            <input
              type="password"
              value={clientSecret}
              onChange={(e) => setClientSecret(e.target.value)}
              placeholder="GOCSPX-..."
              className="w-full rounded-2xl border border-outline-variant bg-surface-low px-4 py-2.5 text-sm text-on-surface placeholder:text-on-surface-muted transition focus:border-primary focus:bg-surface-card focus:outline-none focus:ring-2 focus:ring-primary/20"
              required
            />
          </div>

          {configError && (
            <p className="rounded-2xl bg-error-container px-4 py-2.5 text-xs text-on-error-container">
              {configError}
            </p>
          )}

          <button
            type="submit"
            disabled={savingConfig}
            className="ai-primary-btn w-full cursor-pointer rounded-full px-5 py-3 text-sm font-medium text-on-primary transition active:scale-[0.98] disabled:opacity-55"
          >
            {savingConfig ? "Saving..." : "Continue"}
          </button>
        </form>
      </div>
    );
  }

  return (
    <div
      className={`mx-auto mt-10 max-w-md rounded-[32px] border p-8 text-center transition-all duration-300 ${
        signingIn ? "ai-energy-card" : "border-outline-variant bg-surface-card shadow-md-1"
      }`}
    >
      <div className="mb-5 flex justify-center">
        <DrivePullMark size="lg" active={signingIn} />
      </div>

      <h2 className="text-[22px] font-medium tracking-[-0.025em] text-on-surface">
        Welcome to DrivePull
      </h2>
      <p className="mx-auto mt-2 max-w-[320px] text-sm leading-relaxed text-on-surface-variant">
        Download large Google Drive files and folders easily — with pause, resume, and automatic verification.
      </p>

      {authError && (
        <div className="mt-5 rounded-2xl bg-error-container px-4 py-3 text-left text-xs leading-relaxed text-on-error-container">
          {authError}
        </div>
      )}

      {signingIn ? (
        <div className="mt-7 space-y-3">
          <div className="flex items-center justify-center gap-2.5 rounded-full bg-primary-container px-5 py-3.5 text-sm font-medium text-on-primary-container">
            <Loader2 className="h-4 w-4 animate-spin" />
            <span>Continue in your browser...</span>
          </div>
          <p className="text-xs text-on-surface-muted">
            Please complete sign-in in the Google tab that just opened.
          </p>
          <button
            type="button"
            onClick={onCancelSignIn}
            className="cursor-pointer rounded-full px-4 py-1.5 text-xs font-medium text-on-surface-muted transition hover:bg-surface-container hover:text-on-surface"
          >
            Cancel sign-in
          </button>
        </div>
      ) : (
        <button
          type="button"
          onClick={onSignIn}
          className="ai-primary-btn mt-7 flex w-full cursor-pointer items-center justify-center gap-3 rounded-full px-6 py-3.5 text-sm font-medium text-on-primary transition-all duration-200 active:scale-[0.98]"
        >
          <GoogleMark />
          <span>Sign in with Google</span>
        </button>
      )}

      <div className="mt-6 flex items-center justify-center gap-2 rounded-2xl bg-surface-low px-4 py-2.5 text-xs text-on-surface-variant">
        <ShieldCheck className="h-4 w-4 shrink-0 text-success" />
        <span>Read-only access — your Drive files stay untouched</span>
      </div>
    </div>
  );
}

export function GoogleMark() {
  return (
    <span className="flex h-6 w-6 items-center justify-center rounded-full bg-white shadow-xs">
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
