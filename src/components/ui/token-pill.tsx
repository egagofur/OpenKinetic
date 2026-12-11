import { cn } from "@/lib/utils";

export interface TokenOption {
  value: string;
  label: string;
  /** Options with a group are listed under that heading in the menu, in the order the groups first appear. */
  group?: string;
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
        className="absolute -top-1 right-0 -bottom-1 left-0 h-auto w-full cursor-pointer disabled:cursor-default"
      >
        {groupsOf(options).map(([group, items]) =>
          group === undefined ? (
            items.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))
          ) : (
            <optgroup key={group} label={group}>
              {items.map((o) => (
                <option key={o.value} value={o.value}>
                  {o.label}
                </option>
              ))}
            </optgroup>
          ),
        )}
      </select>
    </span>
  );
}

/** Options in runs by group, keeping the order in which each group first appears. */
function groupsOf(options: TokenOption[]): Array<[string | undefined, TokenOption[]]> {
  const out: Array<[string | undefined, TokenOption[]]> = [];
  for (const o of options) {
    const last = out[out.length - 1];
    const found = out.find(([g]) => g === o.group && g !== undefined);
    if (found) found[1].push(o);
    else if (last && last[0] === undefined && o.group === undefined) last[1].push(o);
    else out.push([o.group, [o]]);
  }
  return out;
}
