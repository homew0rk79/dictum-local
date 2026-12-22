import React from "react";
import ReactDOM from "react-dom/client";
import App from "../App";
import { windowLabel } from "../lib/bridge";
import "../styles.css";
import "../shared/theme/tokens.css";
import "../shared/theme/base.css";

if (windowLabel() === "overlay") {
  document.documentElement.classList.add("dictation-overlay");
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
