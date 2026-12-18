// Halaman SEMENTARA untuk menguji lapisan Tauri (APIN-502): satu tombol per command dan JSON
// mentah hasilnya. Diganti UI lengkap di APIN-503. Tanpa styling khusus.
import { useEffect, useState } from "react";

import { api, CommandError, onCloseRequested, pickDirectory, pickPstFiles } from "./api";
import type { ConvertEvent } from "./bindings/ConvertEvent";
import type { ConvertJob } from "./bindings/ConvertJob";
import { Button } from "./components/ui/button";

const MAX_EVENTS = 200;

export default function App() {
  const [dir, setDir] = useState("");
  const [paths, setPaths] = useState("");
  const [stems, setStems] = useState<string[]>([]);
  const [outDir, setOutDir] = useState("");
  const [folderId, setFolderId] = useState(0);
  const [messageId, setMessageId] = useState(0);
  const [meta, setMeta] = useState(true);
  const [overwrite, setOverwrite] = useState(false);
  const [result, setResult] = useState<unknown>(null);
  const [events, setEvents] = useState<ConvertEvent[]>([]);
  const [closeAsked, setCloseAsked] = useState(false);
  const [bootError, setBootError] = useState<string | null>(null);

  const pathList = () =>
    paths
      .split("\n")
      .map((s) => s.trim())
      .filter(Boolean);
  const first = () => pathList()[0] ?? "";

  async function run(label: string, f: () => Promise<unknown>) {
    try {
      setResult({ command: label, ok: await f() });
    } catch (e) {
      setResult({ command: label, error: e instanceof CommandError ? { code: e.code } : "?" });
    }
  }

  useEffect(() => {
    const un = onCloseRequested(() => setCloseAsked(true));
    api
      .getLastOutDir()
      .then((d) => d && setOutDir(d))
      .catch((e: unknown) => setBootError(e instanceof CommandError ? e.code : "?"));
    return () => {
      void un.then((f) => f());
    };
  }, []);

  const start = () =>
    run("convert_start", async () => {
      setEvents([]);
      const jobs: ConvertJob[] = pathList().map((path, i) => ({
        path,
        stem: stems[i] ?? "",
        filter: {
          folders: [],
          folders_exact: [],
          exclude_folders: [],
          since: null,
          until: null,
          subjects: [],
        },
      }));
      return api.convertStart(jobs, outDir, meta, overwrite, (ev) =>
        setEvents((prev) => [...prev.slice(-(MAX_EVENTS - 1)), ev]),
      );
    });

  return (
    <main className="mx-auto max-w-5xl space-y-4 p-4 text-sm">
      <h1 className="text-lg font-semibold">YubinShift: lapisan Tauri (halaman uji sementara)</h1>
      {bootError && <p role="alert">get_last_out_dir: {bootError}</p>}
      {closeAsked && (
        <p role="alert">
          Jendela diminta tutup saat konversi berjalan.{" "}
          <Button variant="destructive" size="sm" onClick={() => void api.quitAfterCancel()}>
            quit_after_cancel
          </Button>{" "}
          <Button variant="outline" size="sm" onClick={() => setCloseAsked(false)}>
            Lanjutkan konversi
          </Button>
        </p>
      )}

      <section className="space-y-2">
        <h2 className="font-medium">File PST</h2>
        <div className="flex flex-wrap gap-2">
          <input
            className="min-w-80 border px-2"
            aria-label="Folder PST"
            value={dir}
            onChange={(e) => setDir(e.target.value)}
          />
          <Button variant="outline" onClick={() => void pickDirectory().then((d) => d && setDir(d))}>
            Pilih folder
          </Button>
          <Button
            onClick={() =>
              void run("find_psts", async () => {
                const found = await api.findPsts(dir);
                setPaths(found.join("\n"));
                return found;
              })
            }
          >
            find_psts
          </Button>
          <Button variant="outline" onClick={() => void pickPstFiles().then((f) => f && setPaths(f.join("\n")))}>
            Pilih file PST
          </Button>
        </div>
        <textarea
          className="h-20 w-full border px-2"
          aria-label="Path PST, satu per baris"
          value={paths}
          onChange={(e) => setPaths(e.target.value)}
        />
        <div className="flex flex-wrap gap-2">
          <Button onClick={() => void run("inspect_pst", () => api.inspectPst(first()))}>inspect_pst</Button>
          <Button
            onClick={() =>
              void run("plan_outputs", async () => {
                const s = await api.planOutputs(pathList());
                setStems(s);
                return s;
              })
            }
          >
            plan_outputs
          </Button>
        </div>
      </section>

      <section className="space-y-2">
        <h2 className="font-medium">Sesi Preview (PST pertama)</h2>
        <div className="flex flex-wrap items-center gap-2">
          <Button
            onClick={() => void run("session_open", () => api.sessionOpen(first()))}
          >
            session_open
          </Button>
          <label>
            folder id{" "}
            <input
              className="w-24 border px-1"
              type="number"
              value={folderId}
              onChange={(e) => setFolderId(Number(e.target.value))}
            />
          </label>
          <Button onClick={() => void run("session_list", () => api.sessionList(folderId, 0, 100))}>
            session_list
          </Button>
          <label>
            message id{" "}
            <input
              className="w-24 border px-1"
              type="number"
              value={messageId}
              onChange={(e) => setMessageId(Number(e.target.value))}
            />
          </label>
          <Button onClick={() => void run("session_preview", () => api.sessionPreview(messageId))}>
            session_preview
          </Button>
          <Button onClick={() => void run("session_close", () => api.sessionClose())}>session_close</Button>
        </div>
      </section>

      <section className="space-y-2">
        <h2 className="font-medium">Konversi</h2>
        <div className="flex flex-wrap items-center gap-2">
          <input
            className="min-w-80 border px-2"
            aria-label="Folder tujuan"
            value={outDir}
            onChange={(e) => setOutDir(e.target.value)}
          />
          <Button variant="outline" onClick={() => void pickDirectory().then((d) => d && setOutDir(d))}>
            Pilih folder tujuan
          </Button>
          <Button onClick={() => void run("set_last_out_dir", () => api.setLastOutDir(outDir))}>
            set_last_out_dir
          </Button>
          <Button onClick={() => void run("get_last_out_dir", () => api.getLastOutDir())}>get_last_out_dir</Button>
          <Button onClick={() => void run("check_existing", () => api.checkExisting(outDir, stems))}>
            check_existing
          </Button>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <label>
            <input type="checkbox" checked={meta} onChange={(e) => setMeta(e.target.checked)} /> .meta
          </label>
          <label>
            <input type="checkbox" checked={overwrite} onChange={(e) => setOverwrite(e.target.checked)} /> timpa
          </label>
          <Button onClick={() => void start()}>convert_start</Button>
          <Button variant="destructive" onClick={() => void run("convert_cancel", () => api.convertCancel())}>
            convert_cancel
          </Button>
          <Button variant="outline" onClick={() => void run("open_out_dir", () => api.openOutDir(outDir))}>
            open_out_dir
          </Button>
          <Button
            variant="outline"
            onClick={() => void run("open_log", () => api.openLog(outDir, stems[0] ?? ""))}
          >
            open_log (stem pertama)
          </Button>
        </div>
      </section>

      <section>
        <h2 className="font-medium">Hasil command terakhir</h2>
        <pre className="max-h-64 overflow-auto border p-2">{JSON.stringify(result, null, 2)}</pre>
      </section>
      <section>
        <h2 className="font-medium">Event konversi (maks. {MAX_EVENTS} terakhir)</h2>
        <pre className="max-h-64 overflow-auto border p-2">{events.map((e) => JSON.stringify(e)).join("\n")}</pre>
      </section>
    </main>
  );
}
