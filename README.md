# YubinShift (郵便シフト)

**YubinShift** (*Yūbin* = Mail/Post, *Shift* = Migration) is a fast, reliable, and standalone conversion utility designed to migrate Microsoft Outlook data files (`.pst`) into Zimbra-compatible archive packages (`.tgz`). 

Built for system administrators, IT engineers, and end-users, YubinShift eliminates the need for local MS Outlook or Zimbra installations while preserving 100% of folder hierarchies, email metadata, contacts, and attachments.

---

## ✨ Key Features

* **Completely Standalone:** Converts active, archived, or orphaned `.pst` files directly to `.tgz` without requiring MS Outlook or Zimbra Desktop/Server on the host machine.
* **Batch Migration Support:** Process single files (**File Mode**) or entire directories containing dozens of `.pst` archives (**Folder Mode**) in a single run.
* **Zero Data Loss & Structure Preservation:** Retains original folder trees along with all email properties (`To`, `CC`, `BCC`, `From`, `Subject`, timestamps), message bodies, contacts, and attachments intact.
* **Built-in Preview & Smart Filtering:** Inspect `.pst` contents before exporting. Select specific folders or filter items by delivery date and subject to migrate only what matters.
* **Broad Outlook Compatibility:** Supports both ANSI and Unicode `.pst` formats across MS Outlook 2003, 2007, 2010, 2013, 2016, 2019, and newer versions, handling large multi-gigabyte archives effortlessly.
* **Automated Conversion Logs:** Generates a detailed export log report after every job for seamless migration auditing and troubleshooting.

---

## 🚀 How It Works

1. **Import PST Files:** Launch **YubinShift** and load your source `.pst` files using **File Mode** or **Folder Mode**.
2. **Preview & Filter:** Browse the loaded items in the preview pane and deselect unnecessary folders or filter by date/subject.
3. **Choose Output Directory:** Specify the destination folder where the converted `.tgz` archives will be saved.
4. **Convert:** Click **Convert Now** to start the migration and review the generated log report upon completion.

---

## 📦 Installing a release

Installers are attached to each [GitHub Release](../../releases) (`vMAJOR.DEVELOP.RELEASE`, starting at `v0.1.0`):
Windows (`.msi`, NSIS `.exe`), Linux (`.AppImage`, `.deb`) and macOS on Apple Silicon (`.dmg`). The builds are not
code-signed by a registered developer, so each OS asks for confirmation once.

* **Windows:** SmartScreen shows "Windows protected your PC". Choose **More info → Run anyway**.
* **macOS:** the app is ad-hoc signed (no Apple Developer ID, no notarization). After dragging `YubinShift.app` to
  `/Applications`, macOS may say it "cannot be opened because Apple cannot check it for malicious software". Allow it once:
  * System Settings → Privacy & Security → scroll down to the YubinShift message → **Open Anyway**, then confirm; or
  * in Terminal: `xattr -dr com.apple.quarantine /Applications/YubinShift.app`, then open the app normally.

---

## 🛠️ Use Cases

* **Platform Migration:** Seamless user mailbox migration from Microsoft Outlook / Exchange environments to Zimbra Collaboration Suite (OSE & Network Edition).
* **Legacy Archive Recovery:** Extracting and converting orphaned or offline `.pst` backups into Zimbra-importable `.tgz` packages.
* **Enterprise Bulk Onboarding:** Automated or batch conversion of multiple user mailboxes during organization-wide email transitions.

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
cargo run -p yubin-cli -- convert path/to/file.pst --out ./out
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

### Releasing

Releases are built by `.github/workflows/release.yml`; `ci.yml` only runs the test gate (it builds with `--no-bundle`).
Version scheme `vMAJOR.DEVELOP.RELEASE`, first release `v0.1.0`.

1. Bump the version to the same value in `Cargo.toml` (`[workspace.package] version`), `apps/desktop/src-tauri/Cargo.toml`
   and `apps/desktop/package.json` (`tauri.conf.json` has no `version`; Tauri takes it from `src-tauri/Cargo.toml`).
   Run `cargo check` in the root and in `apps/desktop/src-tauri` so both `Cargo.lock` files follow.
2. Merge to `main`, then the owner tags that commit: `git tag v0.1.0 && git push origin v0.1.0`.
3. The workflow first checks that the tag equals the manifest versions (it fails otherwise), builds the installers on
   Linux, Windows and macOS, and publishes them to a GitHub Release for the tag.
4. Dry run without a tag: Actions → Release → **Run workflow**. It builds all installers and keeps them as workflow
   artifacts, and publishes nothing.

Quality gate: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and
`cargo test --workspace`. Design decisions live in [`docs/adr`](docs/adr/0001-pst-parser.md) and
[`docs/zimbra-tgz-format.md`](docs/zimbra-tgz-format.md); contributor and agent guidelines are in
[`AGENTS.md`](AGENTS.md).

---

## 📄 License

[MIT]
