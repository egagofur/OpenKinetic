import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@/index.css";
import { SpeechPage } from "@/features/webspeech/SpeechPage";
import { followSystemTheme } from "@/lib/theme";

followSystemTheme();
const params = new URLSearchParams(window.location.search);
const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <SpeechPage token={params.get("token") ?? ""} lang={params.get("lang") ?? "id-ID"} />
    </StrictMode>,
  );
}
