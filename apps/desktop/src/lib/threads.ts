import type { RemoteThread } from "../bindings/RemoteThread";

export type ResolveAction = {
  /** `true`: resolver; `false`: reabrir. */
  resolve: boolean;
  label: string;
  allowed: boolean;
  /** Por que no se puede, para mostrarlo junto al boton deshabilitado. */
  reason: string | null;
};

/** Accion de resolucion disponible para un hilo segun su estado en GitHub. */
export function resolveAction(thread: RemoteThread): ResolveAction {
  const resolve = !thread.resolved;
  const label = resolve ? "Resolver" : "Reabrir";
  if (thread.nodeId === null) {
    return { resolve, label, allowed: false, reason: "No se pudo leer el estado del hilo en GitHub." };
  }
  const allowed = resolve ? thread.canResolve : thread.canUnresolve;
  return {
    resolve,
    label,
    allowed,
    reason: allowed ? null : `Tu cuenta no tiene permiso para ${resolve ? "resolver" : "reabrir"} este hilo.`,
  };
}

export function threadCounts(threads: RemoteThread[]): { open: number; resolved: number } {
  const resolved = threads.filter((t) => t.resolved).length;
  return { open: threads.length - resolved, resolved };
}
