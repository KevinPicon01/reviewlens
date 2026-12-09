import { useEffect, useState } from "react";
import type { RepoAccounts } from "../bindings/RepoAccounts";
import { accountApi, toAppError } from "../lib/api";

/** Cuenta de gh con la que se importa, actualiza y publica en este repositorio. */
export function AccountPicker({
  owner,
  repo,
  onAccount,
}: {
  owner: string;
  repo: string;
  /** Cuenta efectiva para publicar: la elegida o la activa de gh. */
  onAccount?: (login: string | null) => void;
}) {
  const [data, setData] = useState<RepoAccounts | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    accountApi
      .list(owner, repo)
      .then(setData)
      .catch((e) => setError(toAppError(e).message));
  }, [owner, repo]);

  useEffect(() => {
    if (!data) return;
    onAccount?.(data.selected ?? data.accounts.find((a) => a.active)?.login ?? null);
  }, [data, onAccount]);

  if (error) return <span className="text-xs text-red-400" title={error}>gh sin cuentas</span>;
  if (!data || data.accounts.length < 2) return null;
  const active = data.accounts.find((a) => a.active)?.login ?? "activa";

  const change = async (value: string) => {
    const login = value === "" ? null : value;
    try {
      await accountApi.set(owner, repo, login);
      setData({ ...data, selected: login });
    } catch (e) {
      setError(toAppError(e).message);
    }
  };

  return (
    <label className="flex items-center gap-1 text-xs text-zinc-400" title="Cuenta de gh para este repositorio">
      Cuenta
      <select
        value={data.selected ?? ""}
        onChange={(e) => change(e.target.value)}
        className="rounded border border-zinc-700 bg-zinc-900 px-1 py-0.5 text-zinc-200"
      >
        <option value="">Activa de gh ({active})</option>
        {data.accounts
          .filter((a) => !a.active)
          .map((a) => (
            <option key={a.login} value={a.login}>
              {a.login}
            </option>
          ))}
      </select>
    </label>
  );
}
