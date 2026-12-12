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
    <div className="mb-5 rounded-2xl border-2 border-amber-300 bg-amber-50 p-5 shadow-sm">
      <div className="flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex items-start gap-3">
          <div className="mt-0.5 flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-amber-200/80 text-amber-800">
            <AlertTriangle className="h-5 w-5" />
          </div>
          <div>
            <h3 className="text-base font-bold text-amber-950">
              Your Google sign-in has expired
            </h3>
            <p className="mt-0.5 text-sm text-amber-900/90">
              {auth.email
                ? `Click the button to reconnect ${auth.email} in your browser.`
                : "Click the button to sign in again in your browser."}{" "}
              Any paused downloads will pick up right where they left off.
            </p>
            {authError && (
              <p className="mt-2 text-xs font-medium text-red-700">{authError}</p>
            )}
          </div>
        </div>

        <div className="flex shrink-0 flex-col items-stretch sm:items-end">
          {signingIn ? (
            <div className="flex flex-col items-center gap-1.5">
              <div className="inline-flex items-center gap-2 rounded-xl bg-amber-600 px-4 py-2.5 text-sm font-semibold text-white">
                <Loader2 className="h-4 w-4 animate-spin" />
                <span>Waiting for browser...</span>
              </div>
              <button
                type="button"
                onClick={onCancelSignIn}
                className="text-xs font-medium text-amber-800 underline hover:text-amber-950"
              >
                Cancel
              </button>
            </div>
          ) : (
            <button
              type="button"
              onClick={onSignIn}
              className="cursor-pointer rounded-xl bg-amber-600 px-5 py-2.5 text-sm font-semibold text-white shadow-sm transition hover:bg-amber-700 active:scale-[0.99]"
            >
              Click here to sign in again
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
