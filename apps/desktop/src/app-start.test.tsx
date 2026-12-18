// @vitest-environment jsdom
// Klik ganda "Start conversion" hanya boleh menghasilkan satu `convert_start` (review Tech Lead, PR #6).
// Selama persiapan, Back dan stepper terkunci (temuan QA APIN-506, APIN-508).
import { clearMocks } from "@tauri-apps/api/mocks";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import App from "./App";
import "./i18n";
import { installMock } from "./mock/ipc";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

type Internals = { invoke: (cmd: string, args?: unknown, opts?: unknown) => Promise<unknown> };

let host: HTMLDivElement;
let root: Root;
let calls: string[];

const wait = (ms: number) => act(async () => void (await new Promise((r) => setTimeout(r, ms))));
const button = (name: string) => {
  const b = [...host.querySelectorAll("button")].find((x) => (x.textContent ?? "").trim().startsWith(name));
  if (!b) throw new Error(`tombol ${name} tidak ada; layar: ${host.textContent?.slice(0, 200)}`);
  return b;
};

beforeEach(() => {
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  calls = [];
  installMock();
  // Hitung command dan perlambat `plan_outputs`, jendela tempat klik kedua masuk.
  const internals = (window as unknown as { __TAURI_INTERNALS__: Internals }).__TAURI_INTERNALS__;
  const original = internals.invoke;
  internals.invoke = async (cmd, args, opts) => {
    calls.push(cmd);
    if (cmd === "plan_outputs") await new Promise((r) => setTimeout(r, 50));
    return original(cmd, args, opts);
  };
});

afterEach(() => {
  act(() => root.unmount());
  host.remove();
  clearMocks();
});

const until = async (ok: () => boolean, tries = 100) => {
  for (let i = 0; i < tries && !ok(); i += 1) await wait(50);
  if (!ok()) throw new Error(`condition not met; layar: ${host.textContent?.slice(0, 300)}`);
};
const enabled = (name: string) => {
  const b = [...host.querySelectorAll("button")].find((x) => (x.textContent ?? "").trim().startsWith(name)) as HTMLButtonElement | undefined;
  return b !== undefined && !b.disabled;
};

describe("Start conversion", () => {
  it("dua klik beruntun hanya memanggil convert_start satu kali dan tombol nonaktif saat persiapan", async () => {
    await act(async () => root.render(<App />));
    await until(() => enabled("Add PST files"));
    act(() => button("Add PST files").click());
    await until(() => !host.textContent?.includes("Reading folders") && enabled("Next"));
    act(() => button("Next").click());
    await until(() => host.textContent?.includes("Folders") === true && enabled("Next"));
    act(() => button("Next").click());
    await until(() => enabled("Start conversion"));
    const start = button("Start conversion");
    calls.length = 0;
    act(() => {
      start.click();
      start.click();
    });
    expect((button("Start conversion") as HTMLButtonElement).disabled).toBe(true);
    await wait(400);
    expect(calls.filter((c) => c === "convert_start")).toHaveLength(1);
    expect(calls.filter((c) => c === "plan_outputs")).toHaveLength(1);
    // Batch mock masih menjalankan timer; tunggu sampai Results supaya tidak ada event setelah teardown.
    await until(() => enabled("Start over"), 400);
  }, 30_000);

  it("selama persiapan, Back nonaktif dan stepper tidak bisa pindah langkah", async () => {
    await act(async () => root.render(<App />));
    await until(() => enabled("Add PST files"));
    act(() => button("Add PST files").click());
    await until(() => !host.textContent?.includes("Reading folders") && enabled("Next"));
    act(() => button("Next").click());
    await until(() => host.textContent?.includes("Folders") === true && enabled("Next"));
    act(() => button("Next").click());
    await until(() => enabled("Start conversion"));
    expect(enabled("Back")).toBe(true);
    act(() => button("Start conversion").click());
    const back = button("Back") as HTMLButtonElement;
    expect(back.disabled).toBe(true);
    expect(back.getAttribute("aria-busy")).toBe("true");
    // Langkah selesai di stepper berubah dari tombol menjadi teks biasa.
    expect(host.querySelectorAll("nav button")).toHaveLength(0);
    await wait(400);
    expect(calls.filter((c) => c === "convert_start")).toHaveLength(1);
    await until(() => enabled("Start over"), 400);
  }, 30_000);
});
