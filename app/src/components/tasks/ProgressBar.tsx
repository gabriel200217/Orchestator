import { formatProgress, progressRatio } from "../../tasks";
import type { Progress } from "../../types";

export function ProgressBar({ progress }: { progress: Progress }) {
  return (
    <span className="progress" title={formatProgress(progress)}>
      <span className="progress-track">
        <span className="progress-fill" style={{ width: `${progressRatio(progress) * 100}%` }} />
      </span>
      <span className="progress-label">{formatProgress(progress)}</span>
    </span>
  );
}
