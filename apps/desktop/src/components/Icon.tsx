import type { ReactNode } from "react";

// Ikon garis 24×24 (stroke `currentColor`), digambar sendiri; tanpa pustaka ikon.
const PATHS: Record<IconName, ReactNode> = {
  mark: (
    <>
      <path d="M3 7l9 6 9-6" /><rect x="3" y="5" width="18" height="14" rx="2" /><path d="M15 17h6m-2-2 2 2-2 2" />
    </>
  ),
  file: (
    <>
      <path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" /><path d="M14 3v5h5" />
    </>
  ),
  folder: (
    <>
      <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
    </>
  ),
  plus: (
    <>
      <path d="M12 5v14M5 12h14" />
    </>
  ),
  x: (
    <>
      <path d="M6 6l12 12M18 6 6 18" />
    </>
  ),
  check: (
    <>
      <path d="M5 12l5 5 9-10" />
    </>
  ),
  minus: (
    <>
      <path d="M6 12h12" />
    </>
  ),
  lock: (
    <>
      <rect x="5" y="11" width="14" height="9" rx="2" /><path d="M8 11V8a4 4 0 0 1 8 0v3" />
    </>
  ),
  warn: (
    <>
      <path d="M12 4 2.5 20h19z" /><path d="M12 10v4M12 17v.5" />
    </>
  ),
  err: (
    <>
      <circle cx="12" cy="12" r="9" /><path d="M12 7.5v5.5M12 16v.5" />
    </>
  ),
  info: (
    <>
      <circle cx="12" cy="12" r="9" /><path d="M12 11v5M12 8v.5" />
    </>
  ),
  ok: (
    <>
      <circle cx="12" cy="12" r="9" /><path d="M8 12.5l3 3 5-6" />
    </>
  ),
  wait: (
    <>
      <circle cx="12" cy="12" r="9" />
    </>
  ),
  stop: (
    <>
      <circle cx="12" cy="12" r="9" /><path d="M9 9h6v6H9z" />
    </>
  ),
  down: (
    <>
      <path d="M6 9l6 6 6-6" />
    </>
  ),
  right: (
    <>
      <path d="M9 6l6 6-6 6" />
    </>
  ),
  left: (
    <>
      <path d="M15 6l-6 6 6 6" />
    </>
  ),
  clip: (
    <>
      <path d="M20 11.5 12 19.5a5 5 0 0 1-7-7l8.5-8.5a3.3 3.3 0 0 1 4.7 4.7L9.7 17.2a1.7 1.7 0 0 1-2.4-2.4L15 7" />
    </>
  ),
  img: (
    <>
      <rect x="3" y="5" width="18" height="14" rx="2" /><circle cx="9" cy="10" r="1.5" /><path d="M21 16l-5-5-8 8" />
    </>
  ),
  mail: (
    <>
      <rect x="3" y="5" width="18" height="14" rx="2" /><path d="M3 7l9 6 9-6" />
    </>
  ),
  shield: (
    <>
      <path d="M12 3l8 3v6c0 4.5-3.4 8.2-8 9-4.6-.8-8-4.5-8-9V6z" />
    </>
  ),
  cal: (
    <>
      <rect x="4" y="5" width="16" height="15" rx="2" /><path d="M4 10h16M9 3v4M15 3v4" />
    </>
  ),
  copy: (
    <>
      <rect x="8" y="8" width="12" height="12" rx="2" /><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2" />
    </>
  ),
  log: (
    <>
      <path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" /><path d="M14 3v5h5M9 13h6M9 17h6" />
    </>
  ),
};

export type IconName =
  | "mark"
  | "file"
  | "folder"
  | "plus"
  | "x"
  | "check"
  | "minus"
  | "lock"
  | "warn"
  | "err"
  | "info"
  | "ok"
  | "wait"
  | "stop"
  | "down"
  | "right"
  | "left"
  | "clip"
  | "img"
  | "mail"
  | "shield"
  | "cal"
  | "copy"
  | "log";

/** Dekoratif (`aria-hidden`); teks atau `aria-label` ada di elemen induk. */
export function Icon({ name, className }: { name: IconName; className?: string }) {
  return (
    <svg className={className ? `i ${className}` : "i"} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      {PATHS[name]}
    </svg>
  );
}
