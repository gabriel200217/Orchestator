import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";

export function useStepRun(projectId: string) {
  const qc = useQueryClient();
  const [error, setError] = useState<string | null>(null);
  const run = async (action: () => Promise<unknown>): Promise<boolean> => {
    setError(null);
    try {
      await action();
      return true;
    } catch (e) {
      setError(String(e));
      return false;
    } finally {
      qc.invalidateQueries({ queryKey: ["steps", projectId] });
    }
  };
  return { run, error };
}
