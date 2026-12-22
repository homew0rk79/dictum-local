import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "../App";
import OverlayApp from "../routes/Overlay";
import { isTauri } from "../shared/ipc/invoke";
import "../styles.css";
import "../shared/theme/tokens.css";
import "../shared/theme/base.css";

const overlay = (isTauri() ? getCurrentWindow().label : new URLSearchParams(location.search).get("window")) === "overlay";
if (overlay) {
  document.documentElement.classList.add("dictation-overlay");
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    {overlay ? <OverlayApp /> : <App />}
  </React.StrictMode>,
);
