// Envoltorios tipados sobre el IPC de Tauri. Los tipos vienen de Rust (src/bindings).
import { invoke } from "@tauri-apps/api/core";
import type { AppError } from "../bindings/AppError";
import type { HealthReport } from "../bindings/HealthReport";
import type { Snapshot } from "../bindings/Snapshot";

export function isAppError(value: unknown): value is AppError {
  return typeof value === "object" && value !== null && "code" in value && "message" in value;
}

/** Normaliza cualquier rechazo del IPC a un AppError. */
export function toAppError(value: unknown): AppError {
  if (isAppError(value)) return value;
  return { code: "INTERNAL", message: String(value), retryable: false };
}

export const api = {
  getHealth: () => invoke<HealthReport>("get_health"),
  importPr: (url: string) => invoke<Snapshot>("import_pr", { url }),
};
