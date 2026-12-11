import { cn } from "@/lib/utils";

/**
 * The OpenKinetic mark: a dark rounded square, two caption lines and a tilted orange word pill.
 * Decorative: the app name written beside it carries the meaning.
 */
export function Logo({ className }: { className?: string }) {
  return (
    <svg aria-hidden="true" focusable="false" viewBox="0 0 48 48" className={cn("size-logo shrink-0", className)}>
      <rect x="0.5" y="0.5" width="47" height="47" rx="12.5" className="fill-(--logo-ground) stroke-(--border-subtle)" />
      <rect x="10.6" y="16.3" width="26.8" height="3.6" rx="1.8" className="fill-(--logo-bar)" />
      <rect x="10.6" y="26.4" width="8.4" height="3.6" rx="1.8" className="fill-(--logo-bar)" />
      <rect x="20.4" y="23.6" width="16.2" height="9.2" rx="4.6" transform="rotate(-7 28.5 28.2)" className="fill-(--logo-accent)" />
    </svg>
  );
}
