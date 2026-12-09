import type { DraftStatus } from "../bindings/DraftStatus";

export type DraftAction = "edit" | "approve" | "publish" | "discard" | "delete" | "reanchor" | "restore";

/** Acciones disponibles para un borrador segun su estado. */
export function draftActions(status: DraftStatus, anchored: boolean): DraftAction[] {
  const actions: DraftAction[] = (() => {
    switch (status) {
      case "pending":
        return ["edit", "approve", "publish", "discard", "delete"];
      case "approved":
        return ["edit", "publish", "discard"];
      case "obsolete":
        return ["reanchor", "edit", "discard", "delete"];
      case "unconfirmed":
        return ["publish"];
      case "discarded":
        return ["restore", "delete"];
      case "published":
        return [];
    }
  })();
  return anchored ? actions : actions.filter((a) => a !== "publish");
}

export function isActive(status: DraftStatus): boolean {
  return status === "pending" || status === "approved" || status === "obsolete" || status === "unconfirmed";
}

export const STATUS_LABEL: Record<DraftStatus, { text: string; tone: string }> = {
  pending: { text: "Borrador", tone: "text-zinc-400" },
  approved: { text: "Aprobado para enviar", tone: "text-emerald-300" },
  obsolete: { text: "Obsoleto: su linea cambio", tone: "text-amber-300" },
  unconfirmed: { text: "Envio sin confirmar", tone: "text-amber-300" },
  discarded: { text: "Descartado", tone: "text-zinc-500" },
  published: { text: "Publicado", tone: "text-sky-300" },
};
