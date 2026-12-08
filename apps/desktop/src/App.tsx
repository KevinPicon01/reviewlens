import { useState } from "react";
import type { Snapshot } from "./bindings/Snapshot";
import { SetupScreen } from "./components/SetupScreen";
import { Workspace } from "./components/Workspace";

export default function App() {
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);

  if (!snapshot) return <SetupScreen onOpen={setSnapshot} />;
  return <Workspace snapshot={snapshot} onSnapshot={setSnapshot} onClose={() => setSnapshot(null)} />;
}
