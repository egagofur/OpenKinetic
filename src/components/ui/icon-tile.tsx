import type { LucideIcon } from "lucide-react";
import { cn } from "@/lib/utils";

export type Tint = "blue" | "green" | "indigo" | "orange" | "red" | "gray" | "teal" | "pink" | "purple";

const tints: Record<Tint, string> = {
  blue: "bg-(--tint-blue)",
  green: "bg-(--tint-green)",
  indigo: "bg-(--tint-indigo)",
  orange: "bg-(--tint-orange)",
  red: "bg-(--tint-red)",
  gray: "bg-(--tint-gray)",
  teal: "bg-(--tint-teal)",
  pink: "bg-(--tint-pink)",
  purple: "bg-(--tint-purple)",
};

/** A small tinted square with a white glyph. Decorative: the row's text carries the meaning. */
export function IconTile({ icon: Icon, tint, size = "row" }: { icon: LucideIcon; tint: Tint; size?: "inline" | "row" }) {
  return (
    <span aria-hidden="true" data-tint={tint} className={cn("ok-tile", size === "row" ? "size-tile-row" : "size-tile", tints[tint])}>
      <Icon strokeWidth={2} />
    </span>
  );
}
