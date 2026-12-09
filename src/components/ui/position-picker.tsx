import { cn } from "@/lib/utils";

export interface PositionOption {
  value: string;
  /** Spoken name of the spot, e.g. "Bawah tengah". */
  label: string;
}

export interface PositionPickerProps {
  /** Accessible name of the whole choice, e.g. "Posisi overlay". */
  label: string;
  value: string;
  /** Nine spots in reading order: top row left to right, then the middle row, then the bottom row. */
  options: PositionOption[];
  onChange: (value: string) => void;
}

/**
 * A small screen with nine spots. The chosen spot shows a miniature caption, so the user sees where the overlay
 * will sit before and while a session runs. Native radio buttons sit underneath: arrow keys, Tab and screen
 * readers work as usual.
 */
export function PositionPicker({ label, value, options, onChange }: PositionPickerProps) {
  return (
    <fieldset className="m-0 min-w-0 border-0 p-0">
      <legend className="sr-only">{label}</legend>
      <div className="relative grid aspect-video grid-cols-3 grid-rows-3 gap-1 overflow-hidden rounded-token bg-fill p-1">
        {/* The menu bar, so the miniature reads as a screen. */}
        <span aria-hidden="true" className="absolute inset-x-0 top-0 h-1 bg-hairline" />
        {options.map((o, i) => {
          const chosen = o.value === value;
          return (
            <label key={o.value} className="ok-spot relative flex cursor-pointer rounded-token" style={{ justifyContent: ALIGN[i % 3], alignItems: ALIGN[Math.floor(i / 3)] }}>
              <input type="radio" name={label} value={o.value} checked={chosen} onChange={() => onChange(o.value)} aria-label={o.label} className="sr-only" />
              {chosen ? <MiniCaption /> : <span aria-hidden="true" className="m-2 size-1.5 rounded-pill bg-ink3" />}
            </label>
          );
        })}
      </div>
    </fieldset>
  );
}

const ALIGN = ["flex-start", "center", "flex-end"] as const;

/** Two lines of caption with the newest word on the orange pill, drawn with shapes only. */
function MiniCaption() {
  return (
    <span aria-hidden="true" className={cn("m-1.5 flex flex-col items-center gap-1 rounded-token bg-ink px-2 py-1.5")}>
      <span className="h-1 w-12 rounded-pill bg-card" />
      <span className="flex items-center gap-1">
        <span className="h-1 w-6 rounded-pill bg-card" />
        <span className="h-2 w-5 rounded-pill bg-(--pop-pill)" />
      </span>
    </span>
  );
}
