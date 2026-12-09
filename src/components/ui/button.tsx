import { cva, type VariantProps } from "class-variance-authority";
import type { ButtonHTMLAttributes } from "react";
import { cn } from "@/lib/utils";

const button = cva("ok-button inline-flex items-center justify-center gap-2 text-center font-medium disabled:opacity-50", {
  variants: {
    variant: {
      primary: "bg-accent text-accent-foreground",
      quiet: "bg-fill text-ink",
    },
    size: {
      md: "min-h-button rounded-button px-6 text-action",
      sm: "min-h-10 rounded-pill px-4 text-label",
    },
  },
  defaultVariants: { variant: "quiet", size: "md" },
});

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement>, VariantProps<typeof button> {}

export function Button({ className, variant, size, type = "button", ...props }: ButtonProps) {
  return <button type={type} className={cn(button({ variant, size }), className)} {...props} />;
}
