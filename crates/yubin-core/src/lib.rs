//! `yubin-core`: membaca PST, memetakan properti MAPI ke MIME, dan menulis TGZ Zimbra.
//!
//! Tidak ada kode UI di crate ini. Aturan yang diikuti ada di `docs/adr/0001-pst-parser.md`
//! (parser dan pemetaan MAPI → MIME) dan `docs/zimbra-tgz-format.md` (format arsip).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod error;
pub mod layout;
pub mod meta;
pub mod mime;
pub mod model;
pub mod pst;
pub mod rtf;
pub mod tgz;

pub use error::{Error, Result};

/// Versi aplikasi yang ditulis ke log job.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
