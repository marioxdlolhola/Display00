/** Tema de la interfaz: "system" sigue al tema del escritorio (GTK). */
import { useEffect, useState } from "react";

export type Theme = "system" | "light" | "dark";

const KEY = "display00.theme";
const media = () => window.matchMedia("(prefers-color-scheme: dark)");

export function storedTheme(): Theme {
  const t = localStorage.getItem(KEY);
  return t === "light" || t === "dark" ? t : "system";
}

/** Aplica el tema al documento (también se llama antes del primer render). */
export function applyTheme(theme: Theme) {
  const resolved = theme === "system" ? (media().matches ? "dark" : "light") : theme;
  document.documentElement.dataset.theme = resolved;
}

export function useTheme() {
  const [theme, setTheme] = useState<Theme>(storedTheme);

  useEffect(() => {
    applyTheme(theme);
    localStorage.setItem(KEY, theme);
    if (theme !== "system") return;
    // Seguir los cambios del tema del escritorio en vivo.
    const mq = media();
    const onChange = () => applyTheme("system");
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, [theme]);

  // Sincroniza entre componentes (Ajustes y barra superior).
  useEffect(() => {
    const onStorage = () => setTheme(storedTheme());
    window.addEventListener("display00-theme", onStorage);
    return () => window.removeEventListener("display00-theme", onStorage);
  }, []);

  const set = (t: Theme) => {
    localStorage.setItem(KEY, t);
    setTheme(t);
    window.dispatchEvent(new Event("display00-theme"));
  };

  return [theme, set] as const;
}

export const THEME_LABEL: Record<Theme, string> = {
  system: "Sistema",
  light: "Claro",
  dark: "Oscuro",
};
