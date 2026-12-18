// Pemformatan angka, ukuran, tanggal, dan durasi menurut locale UI.
import type { TFunction } from "i18next";

export function formatNumber(n: number, locale: string): string {
  return new Intl.NumberFormat(locale).format(n);
}

/** `2.4 GB`: satuan biner dengan label yang lazim, satu desimal. */
export function formatBytes(bytes: number, locale: string): string {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  const nf = new Intl.NumberFormat(locale, { maximumFractionDigits: i === 0 ? 0 : 1, minimumFractionDigits: 0 });
  return `${nf.format(v)} ${units[i]}`;
}

/** Zona waktu lokal: `12 Mar 2024`, atau `12 Mar, 09:14` untuk tahun ini. */
export function formatShortDate(epochSec: number, locale: string, now = new Date()): string {
  const d = new Date(epochSec * 1000);
  if (d.getFullYear() === now.getFullYear()) {
    return new Intl.DateTimeFormat(locale, {
      day: "numeric",
      month: "short",
      hour: "2-digit",
      minute: "2-digit",
    }).format(d);
  }
  return new Intl.DateTimeFormat(locale, { day: "numeric", month: "short", year: "numeric" }).format(d);
}

export function formatDateTime(epochSec: number, locale: string): string {
  return new Intl.DateTimeFormat(locale, {
    day: "numeric",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  }).format(new Date(epochSec * 1000));
}

export function formatDuration(ms: number, t: TFunction): string {
  const total = Math.max(0, Math.round(ms / 1000));
  const hour = Math.floor(total / 3600);
  const min = Math.floor((total % 3600) / 60);
  const sec = total % 60;
  if (hour > 0) return t("duration.hourMin", { hour, min });
  if (min > 0) return t("duration.minSec", { min, sec });
  return t("duration.sec", { sec });
}

/** Nama dasar dari path Windows atau POSIX. */
export function baseName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] ?? path;
}

export function parentDir(path: string): string {
  const i = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return i > 0 ? path.slice(0, i) : "";
}
