// Satu sesi PST pada satu waktu. Open dan close diurutkan lewat antrean supaya pola
// open → close → open (misalnya StrictMode atau pindah PST cepat) tidak saling menyalip.
import { api } from "../api";

let chain: Promise<unknown> = Promise.resolve();

export function enqueue<T>(f: () => Promise<T>): Promise<T> {
  const p = chain.then(f, f);
  chain = p.catch(() => undefined);
  return p;
}

export const openSession = (path: string) => enqueue(() => api.sessionOpen(path));
export const closeSession = () => enqueue(() => api.sessionClose());
