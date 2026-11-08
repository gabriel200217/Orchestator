import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export default function App() {
  const [status, setStatus] = useState("conectando…");
  useEffect(() => {
    invoke<string>("ping")
      .then(setStatus)
      .catch((e) => setStatus(`error: ${String(e)}`));
  }, []);
  return (
    <main className="boot">
      <h1>Orchestator</h1>
      <p>núcleo: {status}</p>
    </main>
  );
}
