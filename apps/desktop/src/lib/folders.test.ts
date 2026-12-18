import { describe, expect, it } from "vitest";

import type { FolderReport } from "../bindings/FolderReport";
import type { InspectReport } from "../bindings/InspectReport";
import {
  buildFilter,
  checkState,
  convertedFolders,
  emailItems,
  firstFolderToShow,
  kindKey,
  localDayStart,
  summarize,
  toggleNode,
} from "./folders";

function f(id: number, name: string, items: number, children: FolderReport[] = [], converted = true): FolderReport {
  return {
    id,
    name,
    items,
    children,
    converted,
    zimbra_path: converted ? name : null,
    container_class: converted ? "IPF.Note" : "IPF.Appointment",
    error: null,
  };
}

// 1 Inbox ─ 2 Proyek ─ 3 Lama ; 4 Sent ; 5 Calendar (tidak dikonversi)
const report: InspectReport = {
  file: "x.pst",
  size_bytes: 1,
  format: "unicode",
  password_protected: false,
  total_items: 100,
  folders: [f(1, "Inbox", 10, [f(2, "Proyek", 5, [f(3, "Lama", 2)])]), f(4, "Sent", 7), f(5, "Calendar", 3, [], false)],
};
const all = new Set([1, 2, 3, 4]);

describe("pohon folder (C1)", () => {
  it("hanya folder yang dikonversi dihitung", () => {
    expect(convertedFolders(report.folders).map((x) => x.id)).toEqual([1, 2, 3, 4]);
    expect(emailItems(report)).toBe(24);
  });

  it("semua tercentang → Filter tanpa seleksi folder", () => {
    const flt = buildFilter(report, all, { since: null, until: null, subjects: [] });
    expect(flt).toEqual({ folders: [], folders_exact: [], exclude_folders: [], since: null, until: null, subjects: [] });
  });

  it("induk tercentang, anak tidak, cucu tercentang diwakili persis (tanpa kunci turunan)", () => {
    const checked = new Set([1, 3, 4]);
    const flt = buildFilter(report, checked, { since: 10, until: 20, subjects: ["a"] });
    expect(flt.folders).toEqual([]);
    expect(flt.exclude_folders).toEqual([]);
    expect(flt.folders_exact).toEqual([1, 3, 4]);
    expect([flt.since, flt.until, flt.subjects]).toEqual([10, 20, ["a"]]);
    const inbox = report.folders[0] as FolderReport;
    expect(checkState(inbox, checked)).toBe("mixed");
    expect(checkState(inbox.children[0] as FolderReport, checked)).toBe("mixed");
    expect(checkState(f(9, "z", 0), checked)).toBe("unchecked");
  });

  it("satu folder saja → folders_exact berisi satu ID", () => {
    expect(buildFilter(report, new Set([4]), { since: null, until: null, subjects: [] }).folders_exact).toEqual([4]);
  });

  it("induk mengubah semua turunan; mixed → penuh; penuh → kosong", () => {
    const inbox = report.folders[0] as FolderReport;
    expect([...toggleNode(inbox, all)].sort()).toEqual([4]);
    expect([...toggleNode(inbox, new Set([3, 4]))].sort()).toEqual([1, 2, 3, 4]);
    expect([...toggleNode(inbox, new Set())].sort()).toEqual([1, 2, 3]);
  });

  it("ringkasan seleksi", () => {
    expect(summarize(report, all)).toEqual({ selected: 4, folders: 4, items: 24 });
    expect(summarize(report, new Set([2, 4]))).toEqual({ selected: 2, folders: 4, items: 12 });
  });

  it("folder pertama yang ditampilkan: dikonversi dengan item", () => {
    expect(firstFolderToShow(report)?.id).toBe(1);
  });

  it("jenis folder non-email dari container_class", () => {
    expect(kindKey("IPF.Appointment")).toBe("preview.tree.kind.calendar");
    expect(kindKey("IPF.Contact")).toBe("preview.tree.kind.contacts");
    expect(kindKey("IPF.Task")).toBe("preview.tree.kind.tasks");
    expect(kindKey("IPF.StickyNote")).toBe("preview.tree.kind.notes");
    expect(kindKey("IPF.Journal")).toBe("preview.tree.kind.journal");
    expect(kindKey("IPF.Foo")).toBe("preview.tree.kind.other");
    expect(kindKey(null)).toBe("preview.tree.kind.other");
  });
});

describe("tanggal filter", () => {
  it("00:00 lokal tanggal From, dan sehari setelah To (eksklusif)", () => {
    const from = localDayStart("2023-01-01");
    const to = localDayStart("2023-12-31", 1);
    expect(from).toBe(Math.floor(new Date(2023, 0, 1).getTime() / 1000));
    expect(to).toBe(Math.floor(new Date(2024, 0, 1).getTime() / 1000));
  });

  it("bentuk tidak valid → null", () => {
    expect(localDayStart("")).toBeNull();
    expect(localDayStart("2023-1-1")).toBeNull();
    expect(localDayStart("abc")).toBeNull();
  });
});

describe("kelas pesan", () => {
  it("cermin class_is_email core", async () => {
    const { classIsEmail } = await import("./folders");
    expect(classIsEmail("IPM.Note")).toBe(true);
    expect(classIsEmail("IPM.Note.SMIME")).toBe(true);
    expect(classIsEmail("IPM.Unknown.Thing")).toBe(true);
    expect(classIsEmail("")).toBe(true);
    for (const c of ["IPM.Appointment", "ipm.contact", "IPM.DistList", "IPM.Task.Foo", "IPM.StickyNote", "IPM.Activity"]) {
      expect(classIsEmail(c), c).toBe(false);
    }
  });
});
