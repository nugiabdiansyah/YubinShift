//! Error ke UI: hanya kode (`Error::code()`), tidak pernah teks. K5, APIN-502.

use serde::Serialize;
use ts_rs::TS;

/// Bentuk error yang diterima UI dari command. `code` `snake_case`: kode core
/// (`yubin_core::Error::code`) atau kode milik lapisan ini (`batch_running`, `open_failed`,
/// `store`). Tidak pernah memuat path, isi email, atau teks error core.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct UiError {
    pub code: String,
}

impl UiError {
    pub fn new(code: &str) -> Self {
        Self { code: code.into() }
    }
    pub fn internal() -> Self {
        Self::new("internal")
    }
    pub fn invalid_request() -> Self {
        Self::new("invalid_request")
    }
}

impl From<yubin_core::Error> for UiError {
    fn from(e: yubin_core::Error) -> Self {
        Self::new(e.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_code_is_serialized() {
        let e: UiError = yubin_core::Error::Pst("rahasia alice@example.test".into()).into();
        assert_eq!(serde_json::to_string(&e).unwrap(), r#"{"code":"pst"}"#);
    }
}
