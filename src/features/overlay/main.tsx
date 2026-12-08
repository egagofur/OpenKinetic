import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@/styles/tokens.css";
import { CaptionStage } from "@/features/caption/CaptionStage";
import { TauriChannelSource } from "@/renderer/sources/TauriChannelSource";

// Only tokens and caption.css load here (through CaptionView): index.css would paint a page background.
const source = new TauriChannelSource();
const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <CaptionStage source={source} />
    </StrictMode>,
  );
}
