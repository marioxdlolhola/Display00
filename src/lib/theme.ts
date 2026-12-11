/** Tema de la interfaz: "system" sigue al tema del escritorio (GTK). */
import { useEffect, useRef, useState } from "react";
import { runWithTransition } from "./motion.ts";
import { COLOR_TOKENS, DEFAULT_DARK, DEFAULT_LIGHT, getTheme, type ThemeDef } from "./themes.ts";

export type ThemeChoice = "system" | string;
/** Alias de compatibilidad. */
export type Theme = ThemeChoice;

const KEY = "display00.theme";
const MIGRATED_KEY = "display00.themeMigrated";
const media = () => window.matchMedia("(prefers-color-scheme: dark)");

export function storedTheme(): ThemeChoice {
  let t = localStorage.getItem(KEY);
  // Migración única: "medianoche" venía de la migración automática de "dark" (0.4.3).
  if (localStorage.getItem(MIGRATED_KEY) !== "2") {
    if (t === "medianoche") {
      t = "grafito";
      localStorage.setItem(KEY, t);
    }
    localStorage.setItem(MIGRATED_KEY, "2");
  }
  if (t === "dark") return DEFAULT_DARK;
  if (t === "light") return DEFAULT_LIGHT;
  return t && getTheme(t) ? t : "system";
}

export function resolveTheme(choice: ThemeChoice, prefersDark: boolean): ThemeDef {
  const def = choice === "system" ? undefined : getTheme(choice);
  return def ?? (getTheme(prefersDark ? DEFAULT_DARK : DEFAULT_LIGHT) as ThemeDef);
}

/** Último tema pedido; evita un segundo fundido cuando varias instancias de useTheme
 *  (barra superior y Ajustes) aplican el mismo cambio, o en el doble efecto de StrictMode. */
let requested: ThemeChoice | undefined;

/** Aplica el tema al documento (también se llama antes del primer render). */
export function applyTheme(choice: ThemeChoice, animate = false) {
  if (!animate) paintTheme(choice);
  else if (choice !== requested) {
    requested = choice;
    runWithTransition(() => paintTheme(choice));
  }
}

function paintTheme(choice: ThemeChoice) {
  requested = choice;
  const def = resolveTheme(choice, media().matches);
  const root = document.documentElement;
  root.dataset.theme = def.id;
  root.dataset.scheme = def.scheme;
  if (def.decor) root.dataset.decor = def.decor;
  else delete root.dataset.decor;
  root.style.colorScheme = def.scheme;
  for (const k of COLOR_TOKENS) root.style.setProperty(`--${k}`, def.tokens[k]);
}

export function themeLabel(choice: ThemeChoice): string {
  return choice === "system" ? "Sistema" : (getTheme(choice)?.name ?? "Sistema");
}

export function useTheme() {
  const [theme, setTheme] = useState<ThemeChoice>(storedTheme);
  const booted = useRef(false);

  useEffect(() => {
    // El primer pase ya lo pintó main.tsx (sin transición); solo los cambios del usuario se funden.
    applyTheme(theme, booted.current);
    booted.current = true;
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

  const set = (t: ThemeChoice) => {
    localStorage.setItem(KEY, t);
    setTheme(t);
    window.dispatchEvent(new Event("display00-theme"));
  };

  return [theme, set] as const;
}

/** Compatibilidad: etiqueta por id de tema (incluye "system"). */
export const THEME_LABEL: Record<string, string> = new Proxy({} as Record<string, string>, {
  get: (_t, k) => themeLabel(String(k)),
});
