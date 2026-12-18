// Pembungkus bertipe untuk command Tauri (lapisan A, APIN-502). Tipe argumen dan hasil berasal
// dari `src/bindings/` (di-generate dari Rust oleh ts-rs), bukan ditulis tangan.
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";

import type { ConvertEvent } from "./bindings/ConvertEvent";
import type { ConvertJob } from "./bindings/ConvertJob";
import type { InspectReport } from "./bindings/InspectReport";
import type { MessagePage } from "./bindings/MessagePage";
import type { MessagePreview } from "./bindings/MessagePreview";
import type { UiError } from "./bindings/UiError";

/** Daftar command; harus sama dengan `build.rs` dan `capabilities/default.json` (dites di `api.test.ts`). */
export const COMMANDS = [
  "find_psts",
  "inspect_pst",
  "plan_outputs",
  "session_open",
  "session_list",
  "session_preview",
  "session_close",
  "check_existing",
  "convert_start",
  "convert_cancel",
  "quit_after_cancel",
  "get_last_out_dir",
  "set_last_out_dir",
  "open_out_dir",
  "open_log",
] as const;
export type CommandName = (typeof COMMANDS)[number];

/** Nama event dari Rust saat jendela diminta tutup sementara konversi berjalan. */
export const CLOSE_REQUESTED_EVENT = "close-requested";

/**
 * Error command. Hanya `code` (`Error::code()` core atau kode lapisan Tauri); tidak pernah teks core.
 * Bentuk yang tidak dikenal (misalnya penolakan IPC berupa string) menjadi `internal`.
 */
export class CommandError extends Error {
  readonly code: string;
  constructor(code: string) {
    super(code);
    this.name = "CommandError";
    this.code = code;
  }
}

export function toUiError(e: unknown): UiError {
  if (typeof e === "object" && e !== null && "code" in e) {
    const code = (e as { code: unknown }).code;
    if (typeof code === "string" && /^[a-z_]{1,40}$/.test(code)) return { code };
  }
  return { code: "internal" };
}

async function call<T>(cmd: CommandName, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw new CommandError(toUiError(e).code);
  }
}

export const api = {
  findPsts: (dir: string) => call<string[]>("find_psts", { dir }),
  inspectPst: (path: string) => call<InspectReport>("inspect_pst", { path }),
  planOutputs: (paths: string[]) => call<string[]>("plan_outputs", { paths }),
  sessionOpen: (path: string) => call<InspectReport>("session_open", { path }),
  sessionList: (folderId: number, offset: number, limit: number) =>
    call<MessagePage>("session_list", { folder_id: folderId, offset, limit }),
  sessionPreview: (messageId: number) =>
    call<MessagePreview>("session_preview", { message_id: messageId }),
  sessionClose: () => call<null>("session_close"),
  checkExisting: (outDir: string, stems: string[]) =>
    call<string[]>("check_existing", { out_dir: outDir, stems }),
  /** Kembali segera; progress dan hasil datang lewat `onEvent`, pesan terakhir `batch_end`. */
  convertStart: (
    jobs: ConvertJob[],
    outDir: string,
    meta: boolean,
    overwrite: boolean,
    onEvent: (ev: ConvertEvent) => void,
  ) => {
    const channel = new Channel<ConvertEvent>();
    channel.onmessage = onEvent;
    return call<null>("convert_start", {
      jobs,
      out_dir: outDir,
      meta,
      overwrite,
      on_event: channel,
    });
  },
  convertCancel: () => call<null>("convert_cancel"),
  quitAfterCancel: () => call<null>("quit_after_cancel"),
  getLastOutDir: () => call<string | null>("get_last_out_dir"),
  setLastOutDir: (dir: string) => call<null>("set_last_out_dir", { dir }),
  openOutDir: (outDir: string) => call<null>("open_out_dir", { out_dir: outDir }),
  openLog: (outDir: string, stem: string) => call<null>("open_log", { out_dir: outDir, stem }),
};

export function onCloseRequested(cb: () => void): Promise<UnlistenFn> {
  return listen(CLOSE_REQUESTED_EVENT, cb);
}

/** Dialog pilih file `.pst` (satu atau banyak). `null` bila dibatalkan. */
export async function pickPstFiles(): Promise<string[] | null> {
  const r = await open({ multiple: true, filters: [{ name: "PST", extensions: ["pst"] }] });
  return r ?? null;
}

/** Dialog pilih folder. `null` bila dibatalkan. */
export async function pickDirectory(): Promise<string | null> {
  const r = await open({ directory: true, multiple: false });
  return r ?? null;
}
