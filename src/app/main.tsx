import React from "react";
import ReactDOM from "react-dom/client";
import App from "../App";
import OverlayApp from "../routes/Overlay";
import { windowLabel } from "../lib/bridge";
import "../styles.css";
import "../shared/theme/tokens.css";
import "../shared/theme/base.css";

const overlay = windowLabel() === "overlay";
if (overlay) {
  document.documentElement.classList.add("dictation-overlay");
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    {overlay ? <OverlayApp /> : <App />}
  </React.StrictMode>,
);
