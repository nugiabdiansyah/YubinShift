# YubinShift (郵便シフト)

**YubinShift** (*Yūbin* = mail, *Shift* = migration) converts Microsoft Outlook data files (`.pst`) into `.tgz`
packages that Zimbra can import. It runs on Windows, macOS (Apple Silicon) and Linux, and needs neither MS Outlook nor
Zimbra on the computer that does the conversion. It works fully offline: no telemetry, no update checks, no uploads.

![Preview step: folder tree with item counts, message list and one message](docs/ui/screens/preview-light.png)

<table>
  <tr>
    <td><img src="docs/ui/screens/files-light.png" alt="Files step: PST files added in File Mode or Folder Mode"></td>
    <td><img src="docs/ui/screens/options-light.png" alt="Options step: date and subject filters, output folder and format"></td>
  </tr>
  <tr>
    <td><img src="docs/ui/screens/converting-dark.png" alt="Convert step: progress with a Cancel conversion button (dark theme)"></td>
    <td><img src="docs/ui/screens/results-dark.png" alt="Results step: per-file summary and Zimbra import instructions (dark theme)"></td>
  </tr>
</table>

<sub>Screenshots use synthetic data. The app follows the system light or dark theme.</sub>

---

## ✨ Features (v0.1.0)

* **No Outlook or Zimbra needed:** reads ANSI and Unicode `.pst` files (Outlook 2003 and newer), including archive
  and orphaned PST files. Password-protected PST files are read without the password.
* **File Mode and Folder Mode:** add one or more `.pst` files, or a folder whose `.pst` files are converted as a batch.
* **Preview before converting:** folder tree with item counts, the message list, and one message with From, To, CC,
  BCC, dates, subject, body and attachment list. Remote content in message bodies is blocked.
* **Selection and filters:** include or exclude folders, filter by received date range and by subject.
* **Zimbra-ready output:** one `.tgz` per PST in the folder you choose, with the original folder hierarchy, full
  headers and attachments. The default format adds Zimbra metadata (read/unread, flags, drafts, empty folders, and no
  duplicates when the same file is imported again); an email-only format is available as a fallback.
* **Job log:** a `.log` next to each `.tgz` with the item count per folder, failed items with the reason, duration and
  app version. Email content is never written to the log.
* **Large files:** messages are streamed one at a time, so memory use stays flat; progress is shown and a running job
  can be stopped.
* **Command line tool:** `yubinshift inspect | list | show | convert` for scripting and conversion without the GUI.

Not in v1: contacts, calendar, tasks and notes (these folders are shown as "Not converted"), OST files, other output
formats (EML, MBOX, MSG, PDF), and importing directly into a Zimbra server.

---

## 📦 Download and install

Installers are attached to each [GitHub Release](https://github.com/nugiabdiansyah/YubinShift/releases)
(`vMAJOR.DEVELOP.RELEASE`, starting at `v0.1.0`):

| OS | File |
|---|---|
| Windows 10/11 x64 | `.msi` or NSIS setup `.exe` |
| macOS, Apple Silicon (M1 and newer) | `.dmg` |
| Linux x64 | `.AppImage` or `.deb` |

The builds are not signed with a paid developer certificate, so each OS asks for confirmation the first time.

* **Windows:** SmartScreen shows "Windows protected your PC". Choose **More info → Run anyway**.
* **macOS (Apple Silicon):** the app is ad-hoc signed (no Apple Developer ID, no notarization). Open the `.dmg`, drag
  `YubinShift.app` to `Applications`, then remove the download quarantine once in Terminal:

  ```sh
  xattr -dr com.apple.quarantine /Applications/YubinShift.app
  ```

  After that, open YubinShift normally from Applications or Launchpad. If macOS instead says the app "cannot be opened
  because Apple cannot check it for malicious software", you can also allow it in **System Settings → Privacy &
  Security → Open Anyway**.
* **Linux:** make the AppImage executable (`chmod +x YubinShift_*.AppImage`) and run it, or install the `.deb` with
  `sudo apt install ./YubinShift_*.deb`.

---

## 🚀 How it works

1. **Files:** add `.pst` files (File Mode) or a folder of `.pst` files (Folder Mode).
2. **Preview:** browse folders and messages, and uncheck the folders you don't want.
3. **Options:** set the date range and subject filters, the output folder and the output format.
4. **Convert:** watch the progress. **Cancel conversion** stops after the current message: finished files are kept,
   the unfinished `.tgz` is removed and files that haven't started are skipped.
5. **Results:** see the per-file summary, open the log, and copy the import command for Zimbra.

Importing into Zimbra happens on the Zimbra server, as the `zimbra` user, for the target mailbox:

```sh
zmmailbox -z -m user@example.com postRestURL '//?fmt=tgz&resolve=skip' '/path/to/file.tgz'
```

Zimbra does not report skipped messages, so compare each folder's message count in Zimbra with the job log after
the import.

---

## 🛠️ Use cases

* **Platform migration:** move user mailboxes from Microsoft Outlook / Exchange to Zimbra Collaboration (Open Source
  or Network Edition).
* **Legacy archive recovery:** convert orphaned or offline `.pst` backups into Zimbra-importable `.tgz` packages.
* **Bulk onboarding:** convert many mailboxes in one batch during an organisation-wide email transition.

---

## 🧑‍💻 Development

YubinShift is a Cargo workspace: `crates/yubin-core` (PST reader, preview, filters, MIME mapping, Zimbra TGZ writer) and
`crates/yubin-cli` (the `yubinshift` command line tool). The desktop app lives in `apps/desktop` (Tauri 2 + React + Vite +
TypeScript); its `src-tauri` crate is a separate Cargo workspace (see [Desktop app](#desktop-app) below).

```sh
cargo test --workspace
cargo run -p yubin-cli -- inspect path/to/file.pst [--json]        # folder tree with item counts, ids and Zimbra paths
cargo run -p yubin-cli -- list path/to/file.pst --folder <id> [--offset N] [--limit N] [--json]
cargo run -p yubin-cli -- show path/to/file.pst <message-id> [--json]
cargo run -p yubin-cli -- convert path/to/file.pst --out ./out [--no-meta] [--overwrite] [-q]
```

`list` and `show` print message content for local reading only; never paste their output into issues or PRs.

`convert` filter flags (all optional, combined with AND):

```sh
--folder <id>            only this folder and its subfolders (repeatable; ids from `inspect --json`)
--only-folder <id>       only this exact folder, subfolders NOT included (repeatable; combines with --folder)
--exclude-folder <id>    skip this folder and its subfolders (repeatable; wins over --folder and --only-folder)
--since YYYY-MM-DD       received on or after local midnight of this date
--until YYYY-MM-DD       received before local midnight of this date (the day itself is excluded)
--subject <text>         subject contains the text, case-insensitive (repeatable; any match)
```

`--folder`, `--only-folder` and `--exclude-folder` apply to a single `.pst` file and are rejected when the input is a
directory. `--only-folder` lets a caller pick any pattern (parent yes, child no, grandchild yes); a selected folder whose
messages are all filtered out is still created in the archive through its folder `.meta`.
Items skipped by a filter are counted separately in the job log ("dilewati filter"); the log records the number of
subject keywords, never the keywords themselves.

Library API notes (`yubin-core`, used by the desktop UI):

- `Filter { folders, folders_exact, exclude_folders, since, until, subjects }`: `folders_exact` selects folders without
  their subfolders (the CLI's `--only-folder`); exclusion always wins.
- `ConvertOptions::output_stem`: optional base name for `<stem>.tgz` / `<stem>.log` instead of the PST file name
  (single-file `convert_pst` only). Rejected with `Error::InvalidRequest` on every platform: empty names, `.`/`..`,
  `/`, `\`, control characters, `< > : " | ? *`, and Windows device names (`CON`, `PRN`, `AUX`, `NUL`,
  `COM1`-`COM9`, `LPT1`-`LPT9`, superscript `COM¹`-`COM³` / `LPT¹`-`LPT³`, case-insensitive, also when followed by `.`).
- Cancelling returns `Err(Error::Cancelled(Box<JobReport>))`. The report has `status = Cancelled`, and
  `log_written` is `true` only when this job's `<stem>.log` was actually written (it is skipped when an older `.tgz`
  exists, e.g. with `--overwrite`).
- `SkippedFolder` and `Failure` carry a machine-readable `kind` (`non_mail` / `unreadable`, and `read` / `build` /
  `panic`, serialized as `snake_case`); `SkippedFolder::container_class` is set for `non_mail`. The Indonesian
  `reason` text stays for the log.
- `Error::code()` returns a stable `snake_case` code per variant (`open`, `not_pst`, `pst`, `write`, `storage_full`
  for a full disk, `output_exists`, `no_pst_found`, `unknown_folder`, `unknown_message`, `invalid_request`,
  `folder_filter_in_batch`, `item`, `session_closed`, `panicked`, `internal`, `cancelled`).

### Desktop app

`apps/desktop` is a Tauri 2 app (React, Vite, TypeScript, Tailwind, pnpm 10). `apps/desktop/src-tauri` has its own
`Cargo.toml`/`Cargo.lock` and is excluded from the root workspace, so the core gate above needs no WebKitGTK. It
depends on `yubin-core` by path with the `ts` feature, which derives [`ts-rs`](https://crates.io/crates/ts-rs) types
for everything sent to the UI. The generated TypeScript lives in `apps/desktop/src/bindings/` and is committed; never
edit it by hand.

```sh
cd apps/desktop
pnpm install --frozen-lockfile
pnpm run typecheck && pnpm test
pnpm run check:types                  # regenerate src/bindings and fail on any difference
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd .. && pnpm tauri build --no-bundle  # Linux needs libwebkit2gtk-4.1-dev, librsvg2-dev, patchelf
```

The window talks to Rust only through the commands listed in `apps/desktop/src/api.ts`; errors reach the UI as
`{ code }` (the stable `Error::code()` of the core, never free text). The app makes no network requests: the CSP in
`src-tauri/tauri.conf.json` has no external source, and the capability file grants the main window only its own
commands, `dialog:allow-open` and event listening.

The UI follows [`docs/ui/desktop-v1.md`](docs/ui/desktop-v1.md): five steps (Files, Preview, Options, Convert, Results),
English text through `i18next` (`src/i18n/en.ts`), light and dark theme from the system, and no network access. Message
bodies are shown in a sandboxed iframe after `src/lib/sanitize.ts` removes every remote resource and link target.

To work on the UI without Tauri or a PST file, run the dev server with the mock IPC (synthetic data only; it is not part of
the production bundle):

```sh
cd apps/desktop
VITE_MOCK_IPC=1 pnpm exec vite --host 0.0.0.0 --port 5173 --strictPort
# optional scenarios: ?mock=reading,nopst,unreadable,samename,slow,nodest,diskfull,cancel   and   ?theme=dark
```

### Quality gate

CI (`.github/workflows/ci.yml`) runs on every pull request and push to `main`:

1. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`
   (Ubuntu and Windows);
2. the desktop checks above and `pnpm tauri build --no-bundle` (Ubuntu, Windows and macOS).

Design decisions live in [`docs/adr`](docs/adr/0001-pst-parser.md) and
[`docs/zimbra-tgz-format.md`](docs/zimbra-tgz-format.md); the UI specification is
[`docs/ui/desktop-v1.md`](docs/ui/desktop-v1.md); contributor and agent guidelines are in [`AGENTS.md`](AGENTS.md).

### Releasing

Installers are built by `.github/workflows/release.yml`; `ci.yml` only runs the test gate.
Version scheme `vMAJOR.DEVELOP.RELEASE`, first release `v0.1.0`.

1. Bump the version to the same value in `Cargo.toml` (`[workspace.package] version`), `apps/desktop/src-tauri/Cargo.toml`
   and `apps/desktop/package.json` (`tauri.conf.json` has no `version`; Tauri takes it from `src-tauri/Cargo.toml`).
   Run `cargo check` in the root and in `apps/desktop/src-tauri` so both `Cargo.lock` files follow.
2. Merge to `main`, then the owner tags that commit: `git tag v0.1.0 && git push origin v0.1.0`.
3. The workflow first checks that the tag equals the manifest versions (it fails otherwise), builds the installers on
   Linux (AppImage, deb), Windows (NSIS, MSI) and macOS Apple Silicon (dmg, ad-hoc signed and verified with
   `codesign`), and publishes them with `SHA256SUMS.txt` to a GitHub Release for the tag.
4. Dry run without a tag: Actions → Release → **Run workflow**. It builds all installers and keeps them as workflow
   artifacts for 14 days, and publishes nothing.

---

## 📄 License

YubinShift is released under the [MIT License](LICENSE). Copyright (c) 2026 Nugi Abdiansyah.
