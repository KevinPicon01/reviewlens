import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import type { InboxEntry } from "./bindings/InboxEntry";
import type { Snapshot } from "./bindings/Snapshot";
import { SetupScreen } from "./components/SetupScreen";
import { ViewBar } from "./components/ViewBar";
import { Workspace } from "./components/Workspace";
import { inboxApi, toAppError } from "./lib/api";
import { loadVisibility, nextToReview } from "./lib/inbox";
import { openInboxEntry } from "./lib/openEntry";

export default function App() {
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [next, setNext] = useState<InboxEntry | null>(null);
  const [updating, setUpdating] = useState(false);

  // La version nueva ya se instalo en segundo plano; la app se reinicia en unos segundos.
  useEffect(() => {
    const off = listen<number>("update-installed", () => setUpdating(true));
    return () => {
      off.then((stop) => stop()).catch(() => {});
    };
  }, []);

  // Siguiente PR por revisar segun la bandeja guardada (no usa la red).
  useEffect(() => {
    setNext(null);
    if (!snapshot) return;
    inboxApi
      .get()
      .then((inbox) => setNext(nextToReview(inbox.entries, snapshot.pr, loadVisibility())))
      .catch(() => setNext(null));
  }, [snapshot?.id]);

  const pr = snapshot?.pr;
  const main =
    snapshot && pr ? (
    <Workspace
      key={`${pr.owner}/${pr.repo}#${pr.number}`}
      snapshot={snapshot}
      onSnapshot={setSnapshot}
      onClose={() => setSnapshot(null)}
      next={
        next && {
          label: `${next.item.repo}#${next.item.number} ${next.item.title}`,
          open: async () => {
            try {
              setSnapshot(await openInboxEntry(next));
              return null;
            } catch (e) {
              return toAppError(e).message;
            }
          },
        }
      }
    />
    ) : (
      <SetupScreen onOpen={setSnapshot} />
    );

  return (
    <div className="flex h-full flex-col">
      {updating && (
        <div role="status" className="shrink-0 bg-sky-900/80 px-4 py-1.5 text-center text-xs text-sky-100">
          Se instalo una version nueva de ReviewLens. Reiniciando en unos segundos...
        </div>
      )}
      <div className="min-h-0 flex-1 overflow-auto">{main}</div>
      <ViewBar />
    </div>
  );
}
