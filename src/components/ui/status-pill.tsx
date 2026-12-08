import { cn } from "@/lib/utils";

export type PillTone = "neutral" | "active" | "danger";

const tones: Record<PillTone, string> = {
  neutral: "bg-secondary text-muted-foreground",
  active: "bg-primary text-primary-foreground",
  danger: "bg-destructive text-primary-foreground",
};

/** Status is always written out; color only reinforces it. */
export function StatusPill({ tone = "neutral", children }: { tone?: PillTone; children: string }) {
  return (
    <span role="status" data-tone={tone} className={cn("inline-flex h-6 items-center rounded-md px-2 text-xs font-medium", tones[tone])}>
      {children}
    </span>
  );
}
