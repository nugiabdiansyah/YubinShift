import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import App from "./App";
import "./i18n";
import "./index.css";

async function boot() {
  // Hanya dev server dengan `VITE_MOCK_IPC=1`; kondisi ini dihapus saat build produksi.
  if (import.meta.env.VITE_MOCK_IPC === "1") {
    const { installMock } = await import("./mock/ipc");
    installMock();
  }
  const root = document.getElementById("root");
  if (root) {
    createRoot(root).render(
      <StrictMode>
        <App />
      </StrictMode>,
    );
  }
}

void boot();
