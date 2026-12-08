import type { DiffLine } from "../bindings/DiffLine";
import type { FileChange } from "../bindings/FileChange";

type Props = { file: FileChange; statusLabel: string };

const ROW_TONE: Record<DiffLine["kind"], string> = {
  ADD: "bg-emerald-950/60",
  DELETE: "bg-red-950/60",
  CONTEXT: "",
};

const PREFIX: Record<DiffLine["kind"], string> = { ADD: "+", DELETE: "-", CONTEXT: " " };

/** Diff unificado de un archivo. Muestra metadata aunque no haya hunks inspeccionables. */
export function DiffView({ file, statusLabel }: Props) {
  const renamed = file.oldPath && file.newPath && file.oldPath !== file.newPath;

  return (
    <article aria-label={`Diff de ${file.newPath ?? file.oldPath}`}>
      <header className="sticky top-0 z-10 border-b border-zinc-800 bg-zinc-950/95 px-4 py-2 text-xs">
        <div className="font-mono text-sm">
          {renamed ? (
            <>
              {file.oldPath} &rarr; {file.newPath}
            </>
          ) : (
            (file.newPath ?? file.oldPath)
          )}
        </div>
        <div className="mt-0.5 text-zinc-400">
          {statusLabel}
          {file.modeChange && ` · modo ${file.modeChange}`}
          {file.binary && " · binario"}
        </div>
      </header>

      {file.binary ? (
        <Notice>Archivo binario: su contenido no se puede inspeccionar en el diff.</Notice>
      ) : file.hunks.length === 0 ? (
        <Notice>Sin cambios de contenido (renombre, cambio de modo o archivo vacio).</Notice>
      ) : (
        <table className="w-full border-collapse font-mono text-xs leading-5">
          <colgroup>
            <col className="w-12" />
            <col className="w-12" />
            <col />
          </colgroup>
          {file.hunks.map((hunk, hi) => (
            <tbody key={hi}>
              <tr className="bg-sky-950/40 text-sky-300">
                <td colSpan={3} className="px-4 py-1">
                  @@ -{hunk.oldStart},{hunk.oldLines} +{hunk.newStart},{hunk.newLines} @@ {hunk.section}
                </td>
              </tr>
              {hunk.lines.map((line) => (
                <tr key={line.id} id={line.id} className={ROW_TONE[line.kind]}>
                  <td className="select-none px-2 text-right text-zinc-500">{line.oldLine ?? ""}</td>
                  <td className="select-none px-2 text-right text-zinc-500">{line.newLine ?? ""}</td>
                  <td className="whitespace-pre px-2">
                    <span className="select-none text-zinc-500">{PREFIX[line.kind]}</span>
                    {line.content}
                    {line.noNewlineAtEof && (
                      <span className="ml-2 select-none text-zinc-500" title="Sin salto de linea al final del archivo">
                        (sin salto de linea final)
                      </span>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          ))}
        </table>
      )}
    </article>
  );
}

function Notice({ children }: { children: React.ReactNode }) {
  return <p className="p-6 text-sm text-zinc-400">{children}</p>;
}
