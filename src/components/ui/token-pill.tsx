import { cn } from "@/lib/utils";

export interface TokenOption {
  value: string;
  label: string;
}

export interface TokenPillProps {
  /** Accessible name of the choice, e.g. "Sumber suara". */
  label: string;
  value: string;
  options: TokenOption[];
  onChange: (value: string) => void;
  disabled?: boolean;
}

/**
 * A tappable word inside a sentence. The visible pill shows the current choice; a transparent
 * native <select> covers it, so the OS menu, keyboard and screen readers all work as usual.
 */
export function TokenPill({ label, value, options, onChange, disabled = false }: TokenPillProps) {
  const current = options.find((o) => o.value === value)?.label ?? options[0]?.label ?? "";
  return (
    <span
      data-disabled={disabled || undefined}
      className={cn(
        "ok-token relative inline-flex max-w-full items-center rounded-token py-px align-baseline text-action font-medium",
        // While a session runs the choice is fixed, so the pill turns back into a plain word.
        disabled ? "px-0 text-ink" : "bg-accent-wash px-2 text-accent",
      )}
    >
      <span aria-hidden="true" className="truncate">
        {current}
      </span>
      <select
        aria-label={label}
        value={value}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value)}
        className="absolute inset-0 h-full w-full cursor-pointer disabled:cursor-default"
      >
        {options.map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
      </select>
    </span>
  );
}
