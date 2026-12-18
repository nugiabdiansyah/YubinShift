import { type RefObject, useEffect, useRef } from "react";

/** Fokus pindah ke `<h1 tabindex="-1">` saat layar muncul (§3). */
export function useHeadingFocus<T extends HTMLElement = HTMLHeadingElement>(): RefObject<T | null> {
  const ref = useRef<T | null>(null);
  useEffect(() => {
    ref.current?.focus({ preventScroll: true });
  }, []);
  return ref;
}
