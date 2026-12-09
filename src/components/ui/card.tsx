import type { CSSProperties, HTMLAttributes } from "react";
import { cn } from "@/lib/utils";

export interface CardProps extends HTMLAttributes<HTMLElement> {
  /** Position in the entrance stagger. Omit for no entrance. */
  enter?: number;
}

/** A rounded surface for one sentence or one status row. Cards never nest. */
export function Card({ className, enter, style, ...props }: CardProps) {
  const s = enter === undefined ? style : ({ ...style, "--ok-i": enter } as CSSProperties);
  return <section className={cn("flex flex-col gap-3 rounded-card bg-card p-gutter text-ink", enter !== undefined && "ok-enter", className)} style={s} {...props} />;
}
