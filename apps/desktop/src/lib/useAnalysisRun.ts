import { useSyncExternalStore } from "react";
import { analysisRuns } from "./api";
import type { Run } from "./analysisRun";

/** Estado del analisis en curso del snapshot, compartido entre vistas. */
export function useAnalysisRun(snapshotId: string): Run | undefined {
  return useSyncExternalStore(analysisRuns.subscribe, () => analysisRuns.get(snapshotId));
}
