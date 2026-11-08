import { createRoot } from "react-dom/client";
import App from "./App";
import "./styles.css";

// Sin StrictMode: su doble montaje en dev lanzaría dos procesos PTY por pestaña.
createRoot(document.getElementById("root")!).render(<App />);
