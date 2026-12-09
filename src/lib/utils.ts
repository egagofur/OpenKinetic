import { clsx, type ClassValue } from "clsx";
import { extendTailwindMerge } from "tailwind-merge";

// The type scale from tokens.css. Without this, tailwind-merge reads `text-label` as a color
// and drops it when a `text-ink2` follows.
const twMerge = extendTailwindMerge({
  extend: {
    theme: { text: ["large", "title", "action", "body", "label", "small"] },
  },
});

export function cn(...inputs: ClassValue[]): string {
  return twMerge(clsx(inputs));
}
