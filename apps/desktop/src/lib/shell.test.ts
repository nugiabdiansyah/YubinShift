import { describe, expect, it } from "vitest";

import { importCommand, posixQuote } from "./shell";

const PREFIX = "zmmailbox -z -m user@example.invalid postRestURL '//?fmt=tgz&resolve=skip' ";

describe("quoting perintah import (§4.6)", () => {
  it("nama biasa", () => {
    expect(importCommand("Arsip-2023.tgz")).toBe(`${PREFIX}'/path/Arsip-2023.tgz'`);
  });

  it("nama dengan $(), backtick, dan tanda kutip tunggal", () => {
    expect(importCommand("Arsip $(id) `uname` O'Brien.tgz")).toBe(
      `${PREFIX}'/path/Arsip $(id) \`uname\` O'\\''Brien.tgz'`,
    );
  });

  it("tidak memakai tanda kutip ganda di argumen path", () => {
    expect(importCommand('a"b.tgz').slice(PREFIX.length)).toBe(`'/path/a"b.tgz'`);
    expect(importCommand("x.tgz").slice(PREFIX.length)).not.toContain('"');
  });

  it("karakter kontrol tidak disisipkan: dipakai file.tgz", () => {
    for (const name of ["a\nb.tgz", "a\rb.tgz", "a\u0000b.tgz", "a\u001bb.tgz", "a\u007fb.tgz", "a\u2028b.tgz"]) {
      expect(importCommand(name)).toBe(`${PREFIX}'/path/file.tgz'`);
    }
  });

  it("tanpa nama → file.tgz", () => {
    expect(importCommand(null)).toBe(`${PREFIX}'/path/file.tgz'`);
  });

  it("posixQuote melipat setiap tanda kutip tunggal", () => {
    expect(posixQuote("a'b'c")).toBe(`'a'\\''b'\\''c'`);
  });
});
