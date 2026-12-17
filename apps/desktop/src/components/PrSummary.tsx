import { createContext, useContext, useEffect, useMemo, useState } from "react";
import type { Analysis } from "../bindings/Analysis";
import type { PrImage } from "../bindings/PrImage";
import { api } from "../lib/api";
import type { Block } from "../bindings/Block";
import type { Risk } from "../bindings/Risk";
import type { Scope } from "../bindings/Scope";
import type { Snapshot } from "../bindings/Snapshot";
import { CATEGORY_LABEL, blockLines, categoryDistribution, riskCounts } from "../lib/analysis";
import { avatar } from "../lib/avatar";
import { inlineParts } from "../lib/commentFormat";
import { type ListItem, type MdBlock, type Section, type SectionKind, isPlaceholder, parseBody } from "../lib/prBody";

const KIND: Record<SectionKind, { label: string; accent: string; icon: string }> = {
  problem: { label: "El problema", accent: "border-t-amber-500/70", icon: "?" },
  what: { label: "Que hace", accent: "border-t-sky-500/70", icon: "✦" },
  test: { label: "Como se prueba", accent: "border-t-emerald-500/70", icon: "✓" },
  risk: { label: "Riesgos", accent: "border-t-red-500/70", icon: "!" },
  links: { label: "Enlaces", accent: "border-t-zinc-600", icon: "↗" },
  visual: { label: "Capturas", accent: "border-t-violet-500/70", icon: "▣" },
  other: { label: "", accent: "border-t-zinc-700", icon: "·" },
};

const RISK_BAR: Record<Risk, { label: string; color: string; text: string }> = {
  high: { label: "Alto", color: "bg-red-500", text: "text-red-300" },
  medium: { label: "Medio", color: "bg-amber-500", text: "text-amber-300" },
  low: { label: "Bajo", color: "bg-emerald-500", text: "text-emerald-300" },
  unknown: { label: "Desconocido", color: "bg-zinc-500", text: "text-zinc-300" },
};

const RISK_CHIP: Record<Risk, string> = {
  high: "bg-red-950/70 text-red-300",
  medium: "bg-amber-950/70 text-amber-300",
  low: "bg-emerald-950/70 text-emerald-300",
  unknown: "bg-zinc-800 text-zinc-300",
};

const SCOPE_CHIP: Record<Scope, { label: string; tone: string }> = {
  necessary: { label: "Necesario", tone: "text-emerald-300" },
  justified: { label: "Justificado", tone: "text-sky-300" },
  doubtful: { label: "Dudoso", tone: "text-amber-300" },
  noEvidence: { label: "Sin evidencia", tone: "text-zinc-400" },
};

type Props = { analysis: Analysis; snapshot: Snapshot; onOpenBlock: (index: number) => void };

/** Resumen del PR: lo que dice el autor, lo que entiende el agente y el tamano del cambio. */
/** Imagenes de la descripcion por URL original; `undefined` mientras cargan. */
const ImagesContext = createContext<Map<string, PrImage> | undefined>(undefined);

function imageSources(sections: Section[]): string[] {
  const out = new Set<string>();
  for (const s of sections) for (const b of s.blocks) if (b.kind === "image") out.add(b.src);
  return [...out];
}

export function PrSummary({ analysis, snapshot, onOpenBlock }: Props) {
  const meta = snapshot.meta;
  const sections = useMemo(() => parseBody(meta.body), [meta.body]);
  const sources = useMemo(() => imageSources(sections), [sections]);
  const [images, setImages] = useState<Map<string, PrImage> | undefined>(undefined);
  useEffect(() => {
    setImages(undefined);
    if (sources.length === 0) return;
    let active = true;
    api
      .prImages(snapshot.id, sources)
      .then((list) => active && setImages(new Map(list.map((i) => [i.src, i]))))
      .catch(() => active && setImages(new Map()));
    return () => {
      active = false;
    };
  }, [snapshot.id, sources]);
  const filled = sections.filter((s) => !isPlaceholder(s));
  const empty = sections.filter((s) => isPlaceholder(s) && s.title);
  const links = filled.filter((s) => s.kind === "links");
  // Una seccion de enlaces con texto propio (por ejemplo, dependencias) tambien va como tarjeta.
  const main = filled.filter((s) => s.kind !== "links" || hasProse(s));
  const author = avatar(meta.author);
  const blocks = analysis.blocks.map((b, i) => ({ block: b, index: i })).filter(({ block }) => !block.unclassified);
  const findings = analysis.blocks.flatMap((b) => b.findings);
  const serious = findings.filter((f) => f.severity === "major" || f.severity === "critical").length;
  const coverage = analysis.coverage.totalLines
    ? Math.round((analysis.coverage.coveredLines / analysis.coverage.totalLines) * 100)
    : 100;

  return (
    <ImagesContext.Provider value={images}>
    <div className="mx-auto reading max-w-5xl space-y-8 p-6 text-sm">
      <header className="space-y-3">
        <h1 className="text-xl font-semibold leading-snug tracking-tight text-zinc-50">{meta.title}</h1>
        <div className="flex flex-wrap items-center gap-x-4 gap-y-2 text-xs text-zinc-400">
          <span className="flex items-center gap-2">
            <span
              className="flex h-5 w-5 items-center justify-center rounded-full text-[9px] font-semibold text-white"
              style={{ backgroundColor: `hsl(${author.hue} 45% 32%)` }}
              aria-hidden="true"
            >
              {author.initials}
            </span>
            <span className="text-zinc-200">{meta.author}</span>
          </span>
          <span className="font-mono">
            {meta.headRefName} <span className="text-zinc-600">→</span> {meta.baseRefName}
          </span>
          <span>
            {meta.changedFiles} archivos <span className="text-emerald-400">+{meta.additions}</span>{" "}
            <span className="text-red-400">−{meta.deletions}</span>
          </span>
          {meta.isDraft && <span className="rounded-full bg-zinc-800 px-2 py-0.5">Draft</span>}
          {links.flatMap((s) => linkChips(s)).map((l) => (
            <a
              key={l.href}
              href={l.href}
              target="_blank"
              rel="noreferrer"
              className="rounded-full border border-zinc-700 px-2 py-0.5 text-sky-300 hover:bg-zinc-800"
            >
              {l.text}
            </a>
          ))}
        </div>
      </header>

      <section className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <Stat label="Bloques" value={String(blocks.length)} hint="unidades de cambio" />
        <Stat
          label="Hallazgos"
          value={String(findings.length)}
          hint={serious ? `${serious} de severidad alta` : "ninguno grave"}
          tone={serious ? "text-orange-300" : undefined}
        />
        <RiskStat analysis={analysis} />
        <div className="rounded-xl border border-zinc-800 bg-zinc-900/40 p-3">
          <p className="text-[11px] uppercase tracking-wide text-zinc-500">Cobertura</p>
          <p className="mt-1 text-xl font-semibold tabular-nums text-zinc-100">{coverage}%</p>
          <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-zinc-800">
            <div className="h-full rounded-full bg-sky-500" style={{ width: `${coverage}%` }} />
          </div>
          <p className="mt-1 text-[11px] text-zinc-500">
            {analysis.coverage.unclassifiedLines > 0
              ? `${analysis.coverage.unclassifiedLines} lineas sin clasificar`
              : `${analysis.coverage.totalLines} lineas clasificadas`}
          </p>
        </div>
      </section>

      {analysis.warnings.length > 0 && (
        <section className="rounded-xl border border-amber-800/60 bg-amber-950/20 p-4">
          <h2 className="mb-1 text-xs font-medium text-amber-300">Avisos del analisis</h2>
          <ul className="list-disc space-y-1 pl-5 text-amber-200/90">
            {analysis.warnings.map((w, i) => (
              <li key={i}>{w}</li>
            ))}
          </ul>
        </section>
      )}

      <section className="space-y-3">
        <SectionTitle title="Lo que dice el autor" />
        {main.length === 0 ? (
          <p className="rounded-xl border border-dashed border-zinc-800 p-4 text-zinc-500">El PR no tiene descripcion.</p>
        ) : (
          <div className="grid gap-3 lg:grid-cols-2">
            {main.map((s, i) => (
              <AuthorCard
                key={i}
                section={s}
                wide={s.kind === "what" || s.kind === "other" || main.length === 1 || s.blocks.some((b) => b.kind === "image")}
              />
            ))}
          </div>
        )}
        {empty.length > 0 && (
          <p className="text-xs text-zinc-600">Sin contenido: {empty.map((s) => s.title).join(", ")}.</p>
        )}
      </section>

      <section className="space-y-3">
        <SectionTitle title="Lo que entiende el agente" hint="Intenciones inferidas del codigo. Abre una para revisarla." />
        <div className="grid gap-3 md:grid-cols-2">
          {blocks.map(({ block, index }) => (
            <IntentCard key={block.id} block={block} lines={blockLines(analysis, block)} onOpen={() => onOpenBlock(index)} />
          ))}
        </div>
      </section>

      <section className="space-y-3">
        <SectionTitle title="Donde esta el cambio" />
        <CategoryBars analysis={analysis} />
      </section>

      <p className="border-t border-zinc-800 pt-4 text-xs text-zinc-600">
        Analisis de {analysis.adapter} ({analysis.promptVersion}), {new Date(analysis.createdAt).toLocaleString()}. La
        confianza del agente es cualitativa, no una probabilidad.
      </p>
    </div>
    </ImagesContext.Provider>
  );
}

function SectionTitle({ title, hint }: { title: string; hint?: string }) {
  return (
    <div className="flex items-baseline gap-3">
      <h2 className="text-sm font-semibold text-zinc-200">{title}</h2>
      {hint && <span className="text-xs text-zinc-500">{hint}</span>}
    </div>
  );
}

function Stat({ label, value, hint, tone }: { label: string; value: string; hint: string; tone?: string }) {
  return (
    <div className="rounded-xl border border-zinc-800 bg-zinc-900/40 p-3">
      <p className="text-[11px] uppercase tracking-wide text-zinc-500">{label}</p>
      <p className={`mt-1 text-xl font-semibold tabular-nums ${tone ?? "text-zinc-100"}`}>{value}</p>
      <p className="mt-1 text-[11px] text-zinc-500">{hint}</p>
    </div>
  );
}

function RiskStat({ analysis }: { analysis: Analysis }) {
  const counts = riskCounts(analysis);
  const total = Object.values(counts).reduce((a, b) => a + b, 0) || 1;
  const order: Risk[] = ["high", "medium", "low", "unknown"];
  const top = order.find((r) => counts[r] > 0) ?? "unknown";
  return (
    <div className="rounded-xl border border-zinc-800 bg-zinc-900/40 p-3">
      <p className="text-[11px] uppercase tracking-wide text-zinc-500">Riesgo</p>
      <p className={`mt-1 text-xl font-semibold ${RISK_BAR[top].text}`}>{RISK_BAR[top].label}</p>
      <div className="mt-2 flex h-1.5 overflow-hidden rounded-full bg-zinc-800">
        {order.map((r) =>
          counts[r] ? (
            <div key={r} className={RISK_BAR[r].color} style={{ width: `${(counts[r] / total) * 100}%` }} title={`${RISK_BAR[r].label}: ${counts[r]}`} />
          ) : null,
        )}
      </div>
      <p className="mt-1 text-[11px] text-zinc-500">
        {order
          .filter((r) => counts[r])
          .map((r) => `${counts[r]} ${RISK_BAR[r].label.toLowerCase()}`)
          .join(" · ")}
      </p>
    </div>
  );
}

function AuthorCard({ section, wide }: { section: Section; wide: boolean }) {
  const kind = KIND[section.kind];
  return (
    <article className={`rounded-xl border border-t-2 border-zinc-800 bg-zinc-900/40 p-4 ${kind.accent} ${wide ? "lg:col-span-2" : ""}`}>
      <header className="mb-2 flex items-center gap-2">
        <span className="flex h-5 w-5 items-center justify-center rounded-md bg-zinc-800 text-[11px] text-zinc-300" aria-hidden="true">
          {kind.icon}
        </span>
        <h3 className="font-medium text-zinc-100">{section.title ?? "Descripcion"}</h3>
        {kind.label && section.title && kind.label.toLowerCase() !== section.title.toLowerCase() && (
          <span className="text-[11px] text-zinc-500">{kind.label}</span>
        )}
      </header>
      <div className="space-y-2 leading-relaxed text-zinc-300">
        {section.blocks.map((b, i) => (
          <MdBlockView key={i} block={b} steps={section.kind === "test"} />
        ))}
      </div>
    </article>
  );
}

function MdBlockView({ block, steps }: { block: MdBlock; steps: boolean }) {
  if (block.kind === "paragraph") {
    return (
      <p>
        <Inline text={block.text} />
      </p>
    );
  }
  if (block.kind === "code") {
    return <pre className="overflow-x-auto rounded-lg bg-zinc-950 px-3 py-2 font-mono text-xs text-zinc-300">{block.text}</pre>;
  }
  if (block.kind === "image") return <PrImageView src={block.src} alt={block.alt} />;
  return <ListView items={block.items} ordered={block.ordered} steps={steps} />;
}

/** Imagen de la descripcion: se descarga con la cuenta de gh del repo; clic para verla grande. */
function PrImageView({ src, alt }: { src: string; alt: string }) {
  const images = useContext(ImagesContext);
  const [zoom, setZoom] = useState(false);
  const image = images?.get(src);
  if (!images) {
    return <div className="flex h-40 animate-pulse items-center justify-center rounded-lg bg-zinc-800/60 text-xs text-zinc-500">Cargando imagen...</div>;
  }
  if (!image?.dataUrl) {
    return (
      <p className="rounded-lg border border-dashed border-zinc-700 px-3 py-2 text-xs text-zinc-400">
        No se pudo mostrar la imagen{image?.error ? `: ${image.error}` : "."}{" "}
        <a href={src} target="_blank" rel="noreferrer" className="text-sky-300 hover:underline">
          Abrir en GitHub
        </a>
      </p>
    );
  }
  return (
    <>
      <button type="button" onClick={() => setZoom(true)} className="block w-full cursor-zoom-in" title="Ver en grande">
        <img src={image.dataUrl} alt={alt} className="max-h-[420px] w-full rounded-lg border border-zinc-800 object-contain" />
      </button>
      {zoom && (
        <button
          type="button"
          onClick={() => setZoom(false)}
          className="fixed inset-0 z-50 flex cursor-zoom-out items-center justify-center bg-black/80 p-6"
          aria-label="Cerrar imagen"
        >
          <img src={image.dataUrl} alt={alt} className="max-h-full max-w-full rounded-lg object-contain" />
        </button>
      )}
    </>
  );
}

function ListView({ items, ordered, steps, depth = 0 }: { items: ListItem[]; ordered: boolean; steps: boolean; depth?: number }) {
  return (
    <ul className={`space-y-1.5 ${depth ? "mt-1.5 pl-4" : ""}`}>
      {items.map((item, i) => (
        <li key={i} className="flex gap-2.5">
          <Marker item={item} index={i} ordered={ordered} steps={steps && depth === 0} />
          <div className="min-w-0 flex-1">
            <span className={item.checked ? "text-zinc-400" : undefined}>
              <Inline text={item.text} />
            </span>
            {item.children.length > 0 && <ListView items={item.children} ordered={false} steps={false} depth={depth + 1} />}
          </div>
        </li>
      ))}
    </ul>
  );
}

function Marker({ item, index, ordered, steps }: { item: ListItem; index: number; ordered: boolean; steps: boolean }) {
  if (item.checked !== null) {
    return (
      <span
        className={`mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded border text-[10px] ${item.checked ? "border-emerald-600 bg-emerald-900/60 text-emerald-300" : "border-zinc-600"}`}
        aria-label={item.checked ? "Hecho" : "Pendiente"}
      >
        {item.checked ? "✓" : ""}
      </span>
    );
  }
  if (steps || ordered) {
    return (
      <span className="mt-0.5 flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-zinc-800 text-[10px] font-medium tabular-nums text-zinc-300">
        {index + 1}
      </span>
    );
  }
  return <span className="mt-2 h-1.5 w-1.5 shrink-0 rounded-full bg-zinc-500" aria-hidden="true" />;
}

function Inline({ text }: { text: string }) {
  return (
    <>
      {inlineParts(text).map((part, i) =>
        part.kind === "bold" ? (
          <strong key={i} className="font-semibold text-zinc-100">
            {part.text}
          </strong>
        ) : part.kind === "code" ? (
          <code key={i} className="rounded bg-zinc-800 px-1 py-px font-mono text-[12px] text-zinc-200">
            {part.text}
          </code>
        ) : part.kind === "link" ? (
          <a key={i} href={part.href} target="_blank" rel="noreferrer" className="text-sky-300 hover:underline">
            {part.text}
          </a>
        ) : (
          <span key={i}>{part.text}</span>
        ),
      )}
    </>
  );
}

function IntentCard({ block, lines, onOpen }: { block: Block; lines: number; onOpen: () => void }) {
  const scope = block.scope ? SCOPE_CHIP[block.scope] : null;
  const findings = block.findings.length;
  return (
    <button
      type="button"
      onClick={onOpen}
      className="group flex flex-col gap-2 rounded-xl border border-zinc-800 bg-zinc-900/40 p-4 text-left hover:border-zinc-700 hover:bg-zinc-900/80"
    >
      <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
        <span className="rounded-full bg-zinc-800 px-2 py-0.5 text-zinc-300">{CATEGORY_LABEL[block.category]}</span>
        <span className={`rounded-full px-2 py-0.5 ${RISK_CHIP[block.risk]}`}>Riesgo {RISK_BAR[block.risk].label.toLowerCase()}</span>
        {scope && <span className={`px-1 ${scope.tone}`}>{scope.label}</span>}
        <span className="ml-auto text-zinc-500">{lines} lineas</span>
      </div>
      <h3 className="font-medium leading-snug text-zinc-100">{block.title}</h3>
      <p className="line-clamp-3 leading-relaxed text-zinc-400">{block.intent}</p>
      <div className="mt-auto flex items-center pt-1 text-xs">
        {findings > 0 ? (
          <span className="text-orange-300">
            {findings} {findings === 1 ? "hallazgo" : "hallazgos"}
          </span>
        ) : (
          <span className="text-zinc-600">Sin hallazgos</span>
        )}
        <span className="ml-auto text-zinc-500 transition-transform group-hover:translate-x-0.5" aria-hidden="true">
          Revisar →
        </span>
      </div>
    </button>
  );
}

function CategoryBars({ analysis }: { analysis: Analysis }) {
  const rows = categoryDistribution(analysis);
  const max = Math.max(1, ...rows.map((r) => r.lines));
  return (
    <div className="space-y-2 rounded-xl border border-zinc-800 bg-zinc-900/40 p-4">
      {rows.map((r) => (
        <div key={r.category} className="grid grid-cols-[120px_1fr_auto] items-center gap-3 text-xs">
          <span className="text-zinc-300">{CATEGORY_LABEL[r.category]}</span>
          <div className="h-2 overflow-hidden rounded-full bg-zinc-800">
            <div className="h-full rounded-full bg-sky-600/80" style={{ width: `${(r.lines / max) * 100}%` }} />
          </div>
          <span className="tabular-nums text-zinc-500">
            {r.lines} lineas · {r.blocks} {r.blocks === 1 ? "bloque" : "bloques"}
          </span>
        </div>
      ))}
    </div>
  );
}

/** Enlaces de una seccion de issues, como etiquetas compactas. */
function linkChips(section: Section): { text: string; href: string }[] {
  const out: { text: string; href: string }[] = [];
  const visit = (text: string) => {
    for (const p of inlineParts(text)) if (p.kind === "link") out.push({ text: p.text, href: p.href });
  };
  for (const b of section.blocks) {
    if (b.kind === "paragraph") visit(b.text);
    if (b.kind === "list") {
      const walk = (items: ListItem[]) =>
        items.forEach((i) => {
          visit(i.text);
          walk(i.children);
        });
      walk(b.items);
    }
  }
  return out;
}

function hasProse(section: Section): boolean {
  return section.blocks.some(
    (b) =>
      b.kind !== "paragraph" ||
      inlineParts(b.text).some((p) => p.kind !== "link" && p.text.replace(/[\s,.;:|-]/g, "").length > 0),
  );
}
