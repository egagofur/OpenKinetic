import { useEffect, useState } from "react";
import type { LevelSource } from "./sessionApi";

/** Latest input level in dBFS, or `null` until the first report. Resets when `active` turns false. */
export function useLevel(source: LevelSource, active: boolean): number | null {
  const [db, setDb] = useState<number | null>(null);
  useEffect(() => {
    if (!active) {
      setDb(null);
      return;
    }
    return source.subscribe(setDb);
  }, [source, active]);
  return db;
}
