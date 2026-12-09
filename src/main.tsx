import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./index.css";
import { ControlPanel } from "@/features/audio/ControlPanel";
import { followSystemTheme } from "@/lib/theme";

followSystemTheme();
const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <ControlPanel />
    </StrictMode>,
  );
}
