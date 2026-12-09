import { cn } from "@/lib/utils";

export type PillTone = "neutral" | "active" | "danger";

const tones: Record<PillTone, string> = {
  neutral: "bg-fill text-ink2",
  active: "bg-accent-wash text-accent",
  danger: "bg-fill text-danger",
};

/** Status is always written out; color only reinforces it. */
export function StatusPill({ tone = "neutral", children }: { tone?: PillTone; children: string }) {
  return (
    <span role="status" data-tone={tone} className={cn("inline-flex h-7 shrink-0 items-center rounded-pill px-3 text-small font-medium", tones[tone])}>
      {children}
    </span>
  );
}
