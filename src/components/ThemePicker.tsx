import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { CATEGORY_LABEL, THEMES, themeVars, type ThemeCategory, type ThemeDef } from "../lib/themes";
import type { ThemeChoice } from "../lib/theme";
import { IconAuto } from "./icons";
import "./themepicker.css";

const CATEGORIES = Object.keys(CATEGORY_LABEL) as ThemeCategory[];

const IconCheck = () => (
  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="m5 12 5 5L20 7" />
  </svg>
);

function Mock({ def }: { def?: ThemeDef }) {
  return (
    <div className="tp-mock" style={def ? (themeVars(def) as React.CSSProperties) : undefined} aria-hidden="true">
      <div className="tp-mock-top">
        <i className="tp-dot" />
        <i className="tp-bar" />
        <i className="tp-pill" />
      </div>
      <div className="tp-mock-body">
        <div className="tp-mock-canvas">
          <i className="tp-mon big" />
          <i className="tp-mon small" />
        </div>
        <div className="tp-mock-panel">
          <i className="tp-line w80" />
          <i className="tp-line w55" />
          <i className="tp-btn" />
        </div>
      </div>
    </div>
  );
}

/** Vista previa del modo "Sistema": mitad oscura, mitad clara (usa los temas por defecto). */
function SystemMock({ dark, light }: { dark?: ThemeDef; light?: ThemeDef }) {
  return (
    <div className="tp-split">
      <Mock def={dark} />
      <Mock def={light} />
    </div>
  );
}

function Card({
  selected,
  onClick,
  name,
  description,
  badge,
  children,
}: {
  selected: boolean;
  onClick: () => void;
  name: string;
  description: string;
  badge: string;
  children: React.ReactNode;
}) {
  return (
    <button type="button" className={`tp-card ${selected ? "selected" : ""}`} aria-pressed={selected} onClick={onClick}>
      <div className="tp-preview">
        {children}
        {selected && (
          <span className="tp-check">
            <IconCheck />
          </span>
        )}
      </div>
      <div className="tp-info">
        <span className="tp-name">
          <strong>{name}</strong>
          <span className="tp-badge">{badge}</span>
        </span>
        <small>{description}</small>
      </div>
    </button>
  );
}

export function ThemeGallery({ value, onChange }: { value: ThemeChoice; onChange: (t: ThemeChoice) => void }) {
  const [cat, setCat] = useState<ThemeCategory | "todos">("todos");
  const shown = useMemo(() => THEMES.filter((t) => cat === "todos" || t.category === cat), [cat]);
  const dark = THEMES.find((t) => t.scheme === "dark");
  const light = THEMES.find((t) => t.scheme === "light");

  return (
    <div className="tp">
      <div className="tp-chips" role="group" aria-label="Filtrar por categoría">
        {(["todos", ...CATEGORIES] as const).map((c) => (
          <button
            key={c}
            type="button"
            className={`tp-chip ${cat === c ? "active" : ""}`}
            aria-pressed={cat === c}
            onClick={() => setCat(c)}
          >
            {c === "todos" ? "Todos" : CATEGORY_LABEL[c]}
          </button>
        ))}
      </div>
      <div className="tp-grid">
        {cat === "todos" && (
          <Card
            selected={value === "system"}
            onClick={() => onChange("system")}
            name="Sistema"
            description="Sigue al escritorio (claro u oscuro)."
            badge="Auto"
          >
            <SystemMock dark={dark} light={light} />
          </Card>
        )}
        {shown.map((t) => (
          <Card
            key={t.id}
            selected={value === t.id}
            onClick={() => onChange(t.id)}
            name={t.name}
            description={t.description}
            badge={t.scheme === "dark" ? "Oscuro" : "Claro"}
          >
            <Mock def={t} />
          </Card>
        ))}
      </div>
    </div>
  );
}

interface QuickProps {
  value: ThemeChoice;
  onChange: (t: ThemeChoice) => void;
  onMore: () => void;
  onClose: () => void;
  anchor?: HTMLElement | null;
}

export function ThemeQuickMenu({ value, onChange, onMore, onClose, anchor }: QuickProps) {
  const ref = useRef<HTMLDivElement>(null);
  // onClose suele ser una función nueva en cada render del padre: no debe reiniciar el foco.
  const closeRef = useRef(onClose);
  closeRef.current = onClose;
  const [pos, setPos] = useState<{ top: number; right: number }>({ top: 52, right: 12 });

  useLayoutEffect(() => {
    if (!anchor) return;
    const r = anchor.getBoundingClientRect();
    setPos({ top: r.bottom + 8, right: Math.max(8, window.innerWidth - r.right) });
  }, [anchor]);

  useEffect(() => {
    const prev = document.activeElement as HTMLElement | null;
    const items = () => [...(ref.current?.querySelectorAll<HTMLElement>("button") ?? [])];
    (items().find((b) => b.getAttribute("aria-checked") === "true") ?? items()[0])?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        e.preventDefault();
        closeRef.current();
        return;
      }
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        const list = items();
        const i = list.indexOf(document.activeElement as HTMLElement);
        const n = e.key === "ArrowDown" ? i + 1 : i - 1;
        list[(n + list.length) % list.length]?.focus();
      } else if (e.key === "Tab") {
        closeRef.current();
      }
    };
    const onDown = (e: MouseEvent) => {
      const t = e.target as Node;
      if (!ref.current?.contains(t) && !anchor?.contains(t)) closeRef.current();
    };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("mousedown", onDown, true);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("mousedown", onDown, true);
      prev?.focus?.();
    };
  }, [anchor]);

  const swatch = (def: ThemeDef) => {
    const v = themeVars(def);
    return [v["--bg"], v["--surface"], v["--accent"], v["--brand-1"] ?? v["--accent"]];
  };

  return (
    <div ref={ref} className="tq" style={{ top: pos.top, right: pos.right }} role="menu" aria-label="Tema">
      <button
        type="button"
        role="menuitemradio"
        aria-checked={value === "system"}
        className="tq-item"
        onClick={() => {
          onChange("system");
          onClose();
        }}
      >
        <span className="tq-auto"><IconAuto /></span>
        <span className="tq-name">Sistema</span>
        {value === "system" && <IconCheck />}
      </button>
      <div className="tq-scroll">
        {CATEGORIES.map((c) => {
          const list = THEMES.filter((t) => t.category === c);
          if (list.length === 0) return null;
          return (
            <div key={c} role="group" aria-label={CATEGORY_LABEL[c]}>
              <div className="tq-cat">{CATEGORY_LABEL[c]}</div>
              {list.map((t) => (
                <button
                  key={t.id}
                  type="button"
                  role="menuitemradio"
                  aria-checked={value === t.id}
                  className="tq-item"
                  title={t.description}
                  onClick={() => {
                    onChange(t.id);
                    onClose();
                  }}
                >
                  <span className="tq-sw">
                    {swatch(t).map((col, i) => (
                      <i key={i} style={{ background: col }} />
                    ))}
                  </span>
                  <span className="tq-name">{t.name}</span>
                  {value === t.id && <IconCheck />}
                </button>
              ))}
            </div>
          );
        })}
      </div>
      <button
        type="button"
        role="menuitem"
        className="tq-item tq-more"
        onClick={() => {
          onClose();
          onMore();
        }}
      >
        <span className="tq-name">Más opciones…</span>
      </button>
    </div>
  );
}
