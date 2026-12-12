import { useId } from "react";

interface DrivePullMarkProps {
  size?: "sm" | "md" | "lg";
  active?: boolean;
  className?: string;
}

const SIZE_CLASSES = {
  sm: "h-9 w-9",
  md: "h-12 w-12",
  lg: "h-14 w-14",
} as const;

/**
 * Bespoke DrivePull app mark following Google's AI Era Visual Identity:
 * - Dominant single-hue identity (Energized Blue) for instant recognition
 * - Unified rounded contours echoing Pixel hardware & Google Search
 * - Translucent overlapping planes ("1 + 1 = 3" chromatic principle) where
 *   blue and electric cyan intersect to spark an internal luminous violet glow
 */
export function DrivePullMark({
  size = "sm",
  active = false,
  className = "",
}: DrivePullMarkProps) {
  const uid = useId().replace(/:/g, "");
  const bgId = `dp-bg-${uid}`;
  const leftPlaneId = `dp-left-${uid}`;
  const rightPlaneId = `dp-right-${uid}`;
  const intersectId = `dp-intersect-${uid}`;

  return (
    <span
      className={`relative inline-flex shrink-0 items-center justify-center ${SIZE_CLASSES[size]} ${className}`}
      aria-hidden="true"
    >
      {active && (
        <span className="pointer-events-none absolute -inset-1 rounded-[20px] bg-gradient-to-tr from-[#1a73e8]/30 via-[#06b6d4]/25 to-[#7c5cff]/30 blur-md" />
      )}
      <svg
        viewBox="0 0 48 48"
        fill="none"
        xmlns="http://www.w3.org/2000/svg"
        className="relative h-full w-full"
      >
        <defs>
          {/* Soft super-ellipse surface */}
          <linearGradient id={bgId} x1="6" y1="4" x2="42" y2="44" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#1A73E8" stopOpacity="0.14" />
            <stop offset="52%" stopColor="#06B6D4" stopOpacity="0.12" />
            <stop offset="100%" stopColor="#7C5CFF" stopOpacity="0.16" />
          </linearGradient>

          {/* Primary energized blue plane */}
          <linearGradient id={leftPlaneId} x1="10" y1="12" x2="28" y2="36" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#1A73E8" />
            <stop offset="100%" stopColor="#3B82F6" />
          </linearGradient>

          {/* Hue-shifted electric cyan plane */}
          <linearGradient id={rightPlaneId} x1="20" y1="12" x2="39" y2="35" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#06B6D4" />
            <stop offset="100%" stopColor="#38BDF8" />
          </linearGradient>

          {/* "1 + 1 = 3" additive luminous violet intersection */}
          <linearGradient id={intersectId} x1="19" y1="15" x2="29" y2="33" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#7C5CFF" />
            <stop offset="100%" stopColor="#A78BFA" />
          </linearGradient>
        </defs>

        {/* Unified Pixel-inspired squircle base */}
        <rect
          x="2"
          y="2"
          width="44"
          height="44"
          rx="14"
          fill={`url(#${bgId})`}
          className="stroke-primary/20 dark:stroke-primary/30"
          strokeWidth="1"
        />

        {/* Left translucent rounded facet (Drive cloud wing) */}
        <rect
          x="9.5"
          y="13"
          width="17"
          height="20"
          rx="7.5"
          fill={`url(#${leftPlaneId})`}
          fillOpacity="0.92"
        />

        {/* Right translucent rounded facet (Pull stream) */}
        <rect
          x="21.5"
          y="15"
          width="17"
          height="18"
          rx="7.5"
          fill={`url(#${rightPlaneId})`}
          fillOpacity="0.88"
        />

        {/* Luminous intersection core ("1 + 1 = 3" violet bloom) */}
        <rect
          x="21.5"
          y="15"
          width="5"
          height="18"
          rx="2.5"
          fill={`url(#${intersectId})`}
        />

        {/* Crisp downward pull arrow silhouette */}
        <path
          d="M24 18.25V28.25M24 28.25L19.75 24M24 28.25L28.25 24"
          stroke="white"
          strokeWidth="2.5"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
        {/* Grounded base shelf */}
        <path
          d="M17.5 34.5H30.5"
          stroke="currentColor"
          className="text-primary"
          strokeWidth="2.4"
          strokeLinecap="round"
        />
      </svg>
    </span>
  );
}
