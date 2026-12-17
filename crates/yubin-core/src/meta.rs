//! `.meta` minimum Zimbra (`docs/zimbra-tgz-format.md` §3). Satu `.meta` yang salah
//! menghentikan sisa import tanpa error, jadi semua nilai dihitung dari byte yang benar-benar
//! ditulis dan tidak ada field yang dikarang: `id` selalu 0.

use base64::Engine;
use serde::Serialize;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ZFlags {
    /// `s`, dari saya (bit 1).
    pub sent: bool,
    /// `a`, punya lampiran (bit 2).
    pub attachment: bool,
    /// `r`, sudah dibalas (bit 4).
    pub replied: bool,
    /// `w`, sudah diteruskan (bit 8).
    pub forwarded: bool,
    /// `f`, flag follow-up (bit 32).
    pub flagged: bool,
    /// `d`, draf (bit 64).
    pub draft: bool,
    pub unread: bool,
}

impl ZFlags {
    /// Bitmask `flags`. Draf dan dari-saya hanya berlaku lewat bit ini, bukan `FlagStr`.
    pub fn bits(self) -> u32 {
        u32::from(self.sent)
            | u32::from(self.attachment) << 1
            | u32::from(self.replied) << 2
            | u32::from(self.forwarded) << 3
            | u32::from(self.flagged) << 5
            | u32::from(self.draft) << 6
    }

    /// `FlagStr`, konsisten dengan `bits()`; `u` berarti belum dibaca.
    pub fn flag_str(self) -> String {
        let mut s = String::new();
        for (on, c) in [
            (self.sent, 's'),
            (self.attachment, 'a'),
            (self.replied, 'r'),
            (self.forwarded, 'w'),
            (self.flagged, 'f'),
            (self.draft, 'd'),
            (self.unread, 'u'),
        ] {
            if on {
                s.push(c);
            }
        }
        s
    }
}

/// `base64(sha256(eml))` dengan `/` diganti `,` (format `blob_digest` Zimbra).
pub fn blob_digest(eml: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD
        .encode(Sha256::digest(eml))
        .replace('/', ",")
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct MessageMeta {
    #[serde(rename = "Ver")]
    pub ver: u32,
    #[serde(rename = "type")]
    pub kind: u32,
    pub id: u32,
    pub parent_id: i32,
    pub folder_id: u32,
    pub imap_id: i32,
    pub date: i64,
    pub size: u64,
    pub blob_digest: String,
    pub unread: u32,
    pub flags: u32,
    #[serde(rename = "FlagStr")]
    pub flag_str: String,
    #[serde(rename = "TagNames")]
    pub tag_names: String,
    pub mod_metadata: u32,
    pub mod_content: u32,
    pub change_date: u32,
    #[serde(rename = "Path")]
    pub path: String,
}

impl MessageMeta {
    /// `folder_path` tanpa `/` di depan (path tar), `date` dalam detik epoch.
    pub fn new(folder_path: &str, date: i64, eml: &[u8], flags: ZFlags) -> Self {
        Self {
            ver: 10,
            kind: 5,
            id: 0,
            parent_id: -1,
            folder_id: 0,
            imap_id: -1,
            date,
            size: eml.len() as u64,
            blob_digest: blob_digest(eml),
            unread: u32::from(flags.unread),
            flags: flags.bits(),
            flag_str: flags.flag_str(),
            tag_names: String::new(),
            mod_metadata: 0,
            mod_content: 0,
            change_date: 0,
            path: format!("/{folder_path}/"),
        }
    }

    pub fn to_json(&self) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec(self)
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct FolderMeta {
    #[serde(rename = "Ver")]
    pub ver: u32,
    #[serde(rename = "type")]
    pub kind: u32,
    pub id: u32,
    pub parent_id: u32,
    pub folder_id: u32,
    pub imap_id: i32,
    pub date: i64,
    pub size: u64,
    pub unread: u32,
    pub flags: u32,
    pub mod_metadata: u32,
    pub mod_content: u32,
    pub change_date: u32,
    #[serde(rename = "FlagStr")]
    pub flag_str: String,
    #[serde(rename = "TagNames")]
    pub tag_names: String,
    pub name: String,
    #[serde(rename = "Path")]
    pub path: String,
    pub metadata: String,
}

impl FolderMeta {
    /// Folder kosong. `path` tanpa `/` di depan; `name` segmen terakhir.
    pub fn new(path: &str, name: &str) -> Self {
        Self {
            ver: 10,
            kind: 1,
            id: 0,
            parent_id: 1,
            folder_id: 1,
            imap_id: -1,
            date: 0,
            size: 0,
            unread: 0,
            flags: 0,
            mod_metadata: 0,
            mod_content: 0,
            change_date: 0,
            flag_str: String::new(),
            tag_names: String::new(),
            name: name.to_string(),
            path: format!("/{path}"),
            // view=message
            metadata: "d1:vi10e2:vti5ee".to_string(),
        }
    }

    pub fn to_json(&self) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_are_consistent_with_reference_archive() {
        // Contoh dari ref-with-meta.tgz (APIN-455).
        let f = |s, a, r, w, fl, d, u| ZFlags {
            sent: s,
            attachment: a,
            replied: r,
            forwarded: w,
            flagged: fl,
            draft: d,
            unread: u,
        };
        assert_eq!(f(false, false, true, false, false, false, false).bits(), 4);
        assert_eq!(
            f(false, false, true, false, false, false, false).flag_str(),
            "r"
        );
        assert_eq!(f(false, true, false, false, false, false, true).bits(), 2);
        assert_eq!(
            f(false, true, false, false, false, false, true).flag_str(),
            "au"
        );
        assert_eq!(f(true, false, false, false, false, true, false).bits(), 65);
        assert_eq!(
            f(true, false, false, false, false, true, false).flag_str(),
            "sd"
        );
        assert_eq!(f(false, false, false, false, true, false, false).bits(), 32);
        assert_eq!(f(false, false, false, true, false, false, false).bits(), 8);
    }

    #[test]
    fn digest_matches_reference_format() {
        // sha256("") = e3b0c442... → base64 47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=
        assert_eq!(
            blob_digest(b""),
            "47DEQpj8HBSa+,TImW+5JCeuQeRkm5NMpJWZG3hSuFU="
        );
    }

    #[test]
    fn message_meta_has_all_required_fields_and_id_zero() {
        let m = MessageMeta::new("Inbox/Proyek", 1_700_000_000, b"abc", ZFlags::default());
        let v: serde_json::Value =
            serde_json::from_slice(&m.to_json().expect("json")).expect("json");
        for k in [
            "Ver",
            "type",
            "id",
            "parent_id",
            "folder_id",
            "imap_id",
            "date",
            "size",
            "unread",
            "flags",
            "mod_metadata",
            "mod_content",
            "change_date",
        ] {
            assert!(v.get(k).is_some(), "field {k} hilang");
        }
        assert_eq!(v["id"], 0);
        assert_eq!(v["size"], 3);
        assert_eq!(v["Path"], "/Inbox/Proyek/");
        assert_eq!(v["blob_digest"], blob_digest(b"abc"));
    }
}
