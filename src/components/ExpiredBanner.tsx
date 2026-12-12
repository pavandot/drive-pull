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
    <div className="mb-5 rounded-[26px] border border-warning/25 bg-warning-container px-5 py-4 text-on-warning-container shadow-md-1">
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex items-center gap-3.5">
          <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-2xl bg-warning/18 text-on-warning-container">
            <AlertTriangle className="h-4.5 w-4.5" />
          </div>
          <div>
            <h3 className="text-sm font-medium tracking-[-0.01em]">
              Your Google sign-in has expired
            </h3>
            <p className="mt-0.5 text-xs opacity-85">
              {auth.email
                ? `Please sign in again as ${auth.email} to continue downloading.`
                : "Please sign in again to continue downloading."}
            </p>
            {authError && (
              <p className="mt-1 text-xs font-medium text-error">{authError}</p>
            )}
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-2">
          {signingIn ? (
            <>
              <div className="inline-flex items-center gap-2 rounded-full bg-warning px-4 py-2 text-xs font-medium text-on-warning">
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
                <span>Waiting for browser...</span>
              </div>
              <button
                type="button"
                onClick={onCancelSignIn}
                className="cursor-pointer rounded-full px-3 py-1.5 text-xs font-medium text-on-warning-container/80 transition hover:bg-warning/15 hover:text-on-warning-container"
              >
                Cancel
              </button>
            </>
          ) : (
            <button
              type="button"
              onClick={onSignIn}
              className="cursor-pointer rounded-full bg-warning px-4 py-2 text-xs font-medium text-on-warning transition hover:bg-warning-hover active:scale-[0.98]"
            >
              Sign in again
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
