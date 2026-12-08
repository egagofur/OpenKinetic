import { cva, type VariantProps } from "class-variance-authority";
import type { ButtonHTMLAttributes } from "react";
import { cn } from "@/lib/utils";

const button = cva("ok-button inline-flex items-center justify-center rounded-md text-sm font-medium disabled:opacity-50", {
  variants: {
    variant: {
      primary: "bg-primary text-primary-foreground",
      secondary: "bg-secondary text-secondary-foreground border border-input",
      ghost: "text-foreground",
    },
    size: { md: "h-10 px-4", sm: "h-8 px-3" },
  },
  defaultVariants: { variant: "secondary", size: "md" },
});

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement>, VariantProps<typeof button> {}

export function Button({ className, variant, size, type = "button", ...props }: ButtonProps) {
  return <button type={type} className={cn(button({ variant, size }), className)} {...props} />;
}
