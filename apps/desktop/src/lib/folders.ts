// Pohon folder, seleksi, dan pemetaan ke `Filter` core (docs/ui/desktop-v1.md §4.3, keputusan C1).
import type { FolderReport } from "../bindings/FolderReport";
import type { Filter } from "../bindings/Filter";
import type { InspectReport } from "../bindings/InspectReport";

export type CheckState = "checked" | "unchecked" | "mixed";

/** Folder yang dikonversi, urutan pohon (induk sebelum anak). */
export function convertedFolders(folders: readonly FolderReport[]): FolderReport[] {
  const out: FolderReport[] = [];
  const walk = (list: readonly FolderReport[]) => {
    for (const f of list) {
      if (f.converted) out.push(f);
      walk(f.children);
    }
  };
  walk(folders);
  return out;
}

export function allConvertedIds(report: InspectReport): Set<number> {
  return new Set(convertedFolders(report.folders).map((f) => f.id));
}

/** Jumlah item di folder email (kolom Email items di Files). */
export function emailItems(report: InspectReport): number {
  return convertedFolders(report.folders).reduce((n, f) => n + f.items, 0);
}

/** Folder itu sendiri (bila dikonversi) dan semua turunan yang dikonversi. */
function scope(node: FolderReport): FolderReport[] {
  return convertedFolders([node]);
}

export function checkState(node: FolderReport, checked: ReadonlySet<number>): CheckState {
  const s = scope(node);
  if (s.length === 0) return "unchecked";
  const on = s.filter((f) => checked.has(f.id)).length;
  if (on === 0) return "unchecked";
  return on === s.length ? "checked" : "mixed";
}

/** Induk menyeragamkan semua turunan: centang penuh → kosong; kosong atau sebagian → penuh. */
export function toggleNode(node: FolderReport, checked: ReadonlySet<number>): Set<number> {
  const next = new Set(checked);
  const turnOn = checkState(node, checked) !== "checked";
  for (const f of scope(node)) {
    if (turnOn) next.add(f.id);
    else next.delete(f.id);
  }
  return next;
}

export interface SelectionSummary {
  selected: number;
  folders: number;
  items: number;
}

export function summarize(report: InspectReport, checked: ReadonlySet<number>): SelectionSummary {
  const conv = convertedFolders(report.folders);
  const on = conv.filter((f) => checked.has(f.id));
  return { selected: on.length, folders: conv.length, items: on.reduce((n, f) => n + f.items, 0) };
}

export interface FilterOptions {
  since: number | null;
  until: number | null;
  subjects: readonly string[];
}

/**
 * Semua folder yang dikonversi tercentang → seleksi kosong (core memilih semuanya). Selain itu
 * `folders_exact` berisi ID persis folder tercentang; `folders` dan `exclude_folders` tidak dipakai.
 * Tanpa folder tercentang, pemanggil tidak boleh mengirim PST ini: seleksi kosong berarti semua.
 */
export function buildFilter(
  report: InspectReport,
  checked: ReadonlySet<number>,
  opts: FilterOptions,
): Filter {
  const conv = convertedFolders(report.folders);
  const all = conv.every((f) => checked.has(f.id));
  return {
    folders: [],
    folders_exact: all ? [] : conv.filter((f) => checked.has(f.id)).map((f) => f.id),
    exclude_folders: [],
    since: opts.since,
    until: opts.until,
    subjects: [...opts.subjects],
  };
}

/** `YYYY-MM-DD` → 00:00 lokal tanggal itu, epoch UTC detik; `plusDays` 1 untuk batas atas eksklusif. */
export function localDayStart(date: string, plusDays = 0): number | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date);
  if (!m) return null;
  const d = new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]) + plusDays);
  return Number.isNaN(d.getTime()) ? null : Math.floor(d.getTime() / 1000);
}

/** Jenis folder non-email dari `container_class`; key `preview.tree.kind.*`. */
export function kindKey(containerClass: string | null): string {
  switch (containerClass) {
    case "IPF.Appointment":
      return "preview.tree.kind.calendar";
    case "IPF.Contact":
      return "preview.tree.kind.contacts";
    case "IPF.Task":
      return "preview.tree.kind.tasks";
    case "IPF.StickyNote":
      return "preview.tree.kind.notes";
    case "IPF.Journal":
      return "preview.tree.kind.journal";
    default:
      return "preview.tree.kind.other";
  }
}

/** Folder pertama yang dikonversi dan berisi item; bila tidak ada, yang dikonversi pertama. */
export function firstFolderToShow(report: InspectReport): FolderReport | null {
  const conv = convertedFolders(report.folders);
  return conv.find((f) => f.items > 0) ?? conv[0] ?? report.folders[0] ?? null;
}

export function findFolder(folders: readonly FolderReport[], id: number): FolderReport | null {
  for (const f of folders) {
    if (f.id === id) return f;
    const inner = findFolder(f.children, id);
    if (inner) return inner;
  }
  return null;
}

/**
 * Cermin `yubin_core::pst::class_is_email` (core tidak mengirim penandanya): kelas di luar lingkup v1
 * adalah kalender, kontak, daftar distribusi, tugas, catatan, dan jurnal; kelas tak dikenal dianggap email.
 */
export function classIsEmail(cls: string): boolean {
  const skip = ["IPM.Appointment", "IPM.Contact", "IPM.DistList", "IPM.Task", "IPM.StickyNote", "IPM.Activity"];
  const head = (n: number) => cls.slice(0, n).toLowerCase();
  return !skip.some((p) => head(p.length) === p.toLowerCase());
}
