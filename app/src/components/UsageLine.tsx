import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { formatCost, formatTokens } from "../format";

/** Consumo en vivo de una sesión; no se muestra si el agente no reporta uso. */
export function UsageLine({ sessionId }: { sessionId: string }) {
  const usage = useQuery({
    queryKey: ["usage", "session", sessionId],
    queryFn: () => api.sessionUsage(sessionId),
  });
  const u = usage.data;
  if (!u || u.messages === 0) return null;
  const cache = u.cacheRead + u.cacheWrite5m + u.cacheWrite1h;
  return (
    <div className="usage-line" title="Costo estimado a precio de API">
      Entrada {formatTokens(u.input)} · Salida {formatTokens(u.output)} · Caché {formatTokens(cache)} ·{" "}
      {formatCost(u.costUsd)}
      {u.unpricedMessages > 0 && (
        <span className="warn-text"> · precio desconocido en {u.unpricedMessages} mensaje(s)</span>
      )}
    </div>
  );
}
