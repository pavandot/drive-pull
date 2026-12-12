import { AlertTriangle, Loader2 } from "lucide-react";
import type { AuthState } from "../types";

interface ExpiredBannerProps {
  auth: AuthState;
  signingIn: boolean;
  authError: string | null;
  onSignIn: () => void;
  onCancelSignIn: () => void;
}

export function ExpiredBanner({
  auth,
  signingIn,
  authError,
  onSignIn,
  onCancelSignIn,
}: ExpiredBannerProps) {
  return (
    <div className="mb-4 rounded-2xl border border-amber-300 bg-amber-50 px-4 py-3.5 shadow-sm">
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex items-center gap-3">
          <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-amber-200/80 text-amber-800">
            <AlertTriangle className="h-4 w-4" />
          </div>
          <div>
            <h3 className="text-sm font-bold text-amber-950">Sign-in expired</h3>
            <p className="text-xs text-amber-900/80">
              {auth.email ? `Reconnect ${auth.email} to resume.` : "Sign in again to resume."}
            </p>
            {authError && (
              <p className="mt-1 text-xs font-medium text-red-700">{authError}</p>
            )}
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-2">
          {signingIn ? (
            <>
              <div className="inline-flex items-center gap-2 rounded-xl bg-amber-600 px-3.5 py-2 text-xs font-semibold text-white">
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
                <span>Waiting...</span>
              </div>
              <button
                type="button"
                onClick={onCancelSignIn}
                className="cursor-pointer text-xs text-amber-800 hover:text-amber-950"
              >
                Cancel
              </button>
            </>
          ) : (
            <button
              type="button"
              onClick={onSignIn}
              className="cursor-pointer rounded-xl bg-amber-600 px-4 py-2 text-xs font-semibold text-white shadow-sm transition hover:bg-amber-700 active:scale-[0.99]"
            >
              Sign in again
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
