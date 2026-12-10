import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { applyTheme, storedTheme } from "./lib/theme";
import "./styles/theme.css";
import "./styles/themes.css";

// Antes del primer render, para que no haya un destello del otro tema.
applyTheme(storedTheme());

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);

// Quita las transiciones del arranque (evita el fundido desde el tema por defecto).
requestAnimationFrame(() => requestAnimationFrame(() => document.documentElement.classList.remove("boot")));
