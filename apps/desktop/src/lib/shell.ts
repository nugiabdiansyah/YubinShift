// Perintah import Zimbra yang bisa disalin (docs/ui/desktop-v1.md §4.6). Nama file berasal dari
// nama PST, jadi dianggap tidak tepercaya.

/** U+0000–U+001F, U+007F, kontrol C1, dan pemisah baris Unicode. */
const CONTROL = /[\u0000-\u001f\u007f-\u009f\u2028\u2029]/;

/** Argumen POSIX bertanda kutip tunggal; `'` di dalamnya menjadi `'\''`. Tanda kutip ganda tidak dipakai. */
export function posixQuote(s: string): string {
  return `'${s.replaceAll("'", `'\\''`)}'`;
}

export const FALLBACK_NAME = "file.tgz";

export function importCommand(outputName: string | null): string {
  const name = outputName && !CONTROL.test(outputName) ? outputName : FALLBACK_NAME;
  return `zmmailbox -z -m user@example.invalid postRestURL '//?fmt=tgz&resolve=skip' ${posixQuote(`/path/${name}`)}`;
}
