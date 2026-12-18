//! `yubin-core`: membaca PST, memetakan properti MAPI ke MIME, dan menulis TGZ Zimbra.
//!
//! Tidak ada kode UI di crate ini. Aturan yang diikuti ada di `docs/adr/0001-pst-parser.md`
//! (parser dan pemetaan MAPI → MIME) dan `docs/zimbra-tgz-format.md` (format arsip).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod convert;
pub mod error;
pub mod filter;
pub mod inspect;
pub mod layout;
pub mod log;
pub mod meta;
pub mod mime;
pub mod model;
pub mod preview;
pub mod pst;
pub mod rtf;
pub mod session;
pub mod tgz;
mod timefmt;

#[cfg(test)]
#[path = "../../../tests/fixtures/synthetic.rs"]
mod synthetic;

pub use convert::{ConvertOptions, Progress, convert_folder, convert_pst, find_psts, output_stem};
pub use error::{Error, Result};
pub use filter::Filter;
pub use inspect::{FolderReport, InspectReport, inspect_pst};
pub use log::JobReport;
pub use preview::{AttachmentInfo, MessagePage, MessagePreview, MessageSummary, PreviewHeaders};
pub use session::{MAX_LIST_LIMIT, PstSession};

/// Versi aplikasi yang ditulis ke log job.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
