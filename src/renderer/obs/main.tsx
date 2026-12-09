import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@/styles/tokens.css";
import { CaptionStage } from "@/features/caption/CaptionStage";
import { defaultWebSocketUrl, WebSocketSource } from "@/renderer/sources/WebSocketSource";

// OBS Browser Source page. Only tokens and caption.css load, so the page background stays transparent. It draws
// the session's OBS look (the panel's "OBS style", AEL live run by default), which may differ from the overlay.
document.documentElement.dataset.target = "obs";
const source = new WebSocketSource({ url: defaultWebSocketUrl() });
const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <CaptionStage source={source} target="obs" />
    </StrictMode>,
  );
}
