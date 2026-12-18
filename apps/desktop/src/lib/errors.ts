// Kode error (`UiError.code`) → key i18n (docs/ui/desktop-v1.md §5.3, keputusan APIN-503).
// UI hanya memakai kode. Teks bebas dari core (`FolderReport.error`, `Failure.reason`,
// `SkippedFolder.reason`) tidak pernah dirender atau dicatat.

const KEYS: Readonly<Record<string, string>> = {
  open: "error.open",
  not_pst: "error.notPst",
  pst: "error.pst",
  panicked: "error.panicked",
  write: "error.write",
  storage_full: "error.diskFull",
  output_exists: "error.outputExists",
  unknown_folder: "error.unknownFolder",
  session_closed: "error.sessionClosed",
  item: "preview.message.error",
  unknown_message: "preview.message.error",
  cancelled: "convert.status.cancelled",
};

/** Kode `invalid_request`, `folder_filter_in_batch`, `internal`, lapisan Tauri, dan kode tak dikenal → `error.internal`. */
export function errorKey(code: string | null | undefined): string {
  if (code && Object.hasOwn(KEYS, code)) return KEYS[code] ?? "error.internal";
  return "error.internal";
}

/** Kegagalan membuka satu pesan di preview: hanya pesan itu yang terdampak (§5.3), kecuali sesi tertutup. */
export function previewMessageKey(code: string | null | undefined): string {
  if (code === "session_closed") return "error.sessionClosed";
  if (code === "unknown_folder") return "error.unknownFolder";
  return "preview.message.error";
}
