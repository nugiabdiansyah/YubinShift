import { type ReactNode, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";

import { STEPS, type Step } from "../lib/model";
import { Icon } from "./Icon";

interface ShellProps {
  step: Step;
  /** Konversi berjalan atau sedang disiapkan: semua langkah non-interaktif. */
  locked: boolean;
  onStep: (s: Step) => void;
  dialog: ReactNode;
  children: ReactNode;
}

/** Kerangka jendela (§3): header 56px dengan stepper, konten, footer 64px (footer dirender layar). */
export function Shell({ step, locked, onStep, dialog, children }: ShellProps) {
  const { t } = useTranslation();
  const cur = STEPS.indexOf(step);
  return (
    <div className="app">
      <div className="app-body" inert={dialog !== null}>
        <header className="top">
          <div className="brand">
            <span className="mark" aria-hidden="true">
              <Icon name="mark" />
            </span>
            {t("app.name")}
          </div>
          <nav aria-label={t("nav.steps.label")}>
            <ol className={locked ? "steps locked" : "steps"}>
              {STEPS.map((s, i) => {
                const done = i < cur;
                // Langkah selesai berupa tombol, kecuali Convert (sementara) dan saat konversi berjalan.
                const interactive = done && !locked && s !== "convert";
                const label = t(`nav.step.${s}`);
                const num = (
                  <span className="n" aria-hidden="true">
                    {done ? "✓" : i + 1}
                  </span>
                );
                return (
                  <li key={s}>
                    {interactive ? (
                      <button type="button" className="step done" onClick={() => onStep(s)}>
                        {num}
                        {label}
                      </button>
                    ) : (
                      <span
                        className={`step${done ? " done" : ""}${i === cur ? " cur" : ""}`}
                        aria-current={i === cur ? "step" : undefined}
                      >
                        {num}
                        {label}
                      </span>
                    )}
                  </li>
                );
              })}
            </ol>
          </nav>
        </header>
        {children}
      </div>
      {dialog}
    </div>
  );
}

export function Footer({ hint, children }: { hint?: ReactNode; children?: ReactNode }) {
  return (
    <footer className="foot">
      <span className="hint" aria-live="polite">
        {hint}
      </span>
      {children}
    </footer>
  );
}

interface DialogProps {
  title: string;
  body: string;
  safeLabel: string;
  dangerLabel: string;
  /** Tombol bahaya sudah ditekan; menunggu core. */
  busyLabel: string | null;
  onSafe: () => void;
  onDanger: () => void;
}

const FOCUSABLE = "button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), [tabindex]:not([tabindex='-1'])";

/**
 * Dialog modal (§3): focus trap, `Esc` = tombol aman, fokus awal di tombol aman, fokus kembali ke
 * pemicu. Latar di belakangnya `inert`.
 */
export function ConfirmDialog({ title, body, safeLabel, dangerLabel, busyLabel, onSafe, onDanger }: DialogProps) {
  const root = useRef<HTMLDivElement>(null);
  const safe = useRef<HTMLButtonElement>(null);
  const onSafeRef = useRef(onSafe);
  onSafeRef.current = onSafe;

  // Pemicu dicatat saat render pertama (sebelum fokus pindah) supaya tahan terhadap efek ganda StrictMode.
  const trigger = useRef<HTMLElement | null>(null);
  if (trigger.current === null && document.activeElement instanceof HTMLElement) {
    trigger.current = document.activeElement;
  }

  useEffect(() => {
    safe.current?.focus();
    return () => {
      if (trigger.current?.isConnected) trigger.current.focus();
    };
  }, []);

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onSafeRef.current();
      return;
    }
    if (e.key !== "Tab" || !root.current) return;
    const items = Array.from(root.current.querySelectorAll<HTMLElement>(FOCUSABLE));
    const first = items[0];
    const last = items[items.length - 1];
    if (!first || !last) return;
    const active = document.activeElement;
    if (e.shiftKey && active === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && active === last) {
      e.preventDefault();
      first.focus();
    } else if (!root.current.contains(active)) {
      e.preventDefault();
      first.focus();
    }
  };

  return (
    <div className="scrim" onKeyDown={onKeyDown}>
      <div
        className="dialog"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="dlg-title"
        aria-describedby="dlg-body"
        ref={root}
      >
        <h2 id="dlg-title">{title}</h2>
        <p id="dlg-body">{body}</p>
        <div className="acts">
          <button type="button" className="btn danger" onClick={onDanger} disabled={busyLabel !== null}>
            {busyLabel ?? dangerLabel}
          </button>
          <button type="button" className="btn primary" ref={safe} onClick={onSafe}>
            {safeLabel}
          </button>
        </div>
      </div>
    </div>
  );
}
