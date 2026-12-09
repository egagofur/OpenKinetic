const MIN_DB = -90;

/** 0..1 position of a level on the meter. */
export function levelFraction(dbfs: number): number {
  if (!Number.isFinite(dbfs)) return 0;
  return Math.min(1, Math.max(0, (dbfs - MIN_DB) / -MIN_DB));
}

/** The number is always written out; the bar only repeats it. */
export function LevelMeter({ dbfs, label }: { dbfs: number; label: string }) {
  const shown = Number.isFinite(dbfs) ? Math.max(MIN_DB, Math.min(0, dbfs)) : MIN_DB;
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-baseline justify-between gap-3">
        <span className="text-label">{label}</span>
        <span className="text-small text-ink2 tabular-nums">{Math.round(shown)} dBFS</span>
      </div>
      <div role="meter" aria-label={label} aria-valuemin={MIN_DB} aria-valuemax={0} aria-valuenow={Math.round(shown)} className="h-1.5 overflow-hidden rounded-pill bg-fill">
        <div className="h-full origin-left rounded-pill bg-(--tint-pink)" style={{ transform: `scaleX(${levelFraction(shown)})` }} />
      </div>
    </div>
  );
}
