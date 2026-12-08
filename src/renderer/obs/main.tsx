import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@/styles/tokens.css";
import { CaptionStage } from "@/features/caption/CaptionStage";
import { defaultWebSocketUrl, WebSocketSource } from "@/renderer/sources/WebSocketSource";

// OBS Browser Source page. Only tokens and caption.css load, so the page background stays transparent.
const source = new WebSocketSource({ url: defaultWebSocketUrl() });
const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <CaptionStage source={source} />
    </StrictMode>,
  );
}
