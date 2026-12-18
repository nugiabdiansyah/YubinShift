//! Pemetaan pohon folder PST ke path folder Zimbra (`docs/zimbra-tgz-format.md` §4).

use crate::pst::FolderNode;
use std::collections::HashMap;

/// Folder sistem Zimbra yang dipetakan dari nama folder Outlook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Special {
    Inbox,
    Sent,
    Drafts,
    Trash,
    Junk,
    /// Folder biasa di Zimbra, tetapi `.meta` folder tidak ditulis walau kosong.
    Outbox,
}

impl Special {
    pub fn zimbra_name(self) -> &'static str {
        match self {
            Special::Inbox => "Inbox",
            Special::Sent => "Sent",
            Special::Drafts => "Drafts",
            Special::Trash => "Trash",
            Special::Junk => "Junk",
            Special::Outbox => "Outbox",
        }
    }
}

fn special_by_name(name: &str) -> Option<Special> {
    match name.trim().to_lowercase().as_str() {
        "inbox" => Some(Special::Inbox),
        "sent items" | "sent" => Some(Special::Sent),
        "deleted items" | "trash" => Some(Special::Trash),
        "drafts" => Some(Special::Drafts),
        "junk e-mail" | "junk email" | "junk" => Some(Special::Junk),
        "outbox" => Some(Special::Outbox),
        _ => None,
    }
}

/// Satu folder yang akan ditulis ke arsip.
#[derive(Debug, Clone)]
pub struct PlannedFolder {
    pub nid: u32,
    /// Nama asli di PST (untuk log).
    pub source_name: String,
    /// Path Zimbra tanpa `/` di depan, misalnya `Sent/Proyek`.
    pub path: String,
    /// Nama segmen terakhir setelah sanitasi.
    pub name: String,
    pub special: Option<Special>,
    /// Folder sistem di level atas yang menaungi folder ini (dirinya sendiri bila level atas).
    pub in_special: Option<Special>,
    pub depth: usize,
    pub item_count: u64,
    /// Ada bila folder dilewati (bukan email) atau tidak bisa dibuka.
    pub skip: Option<SkipReason>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    /// `PR_CONTAINER_CLASS` bukan folder email (nilai kelasnya).
    NonMail(String),
    Unreadable(String),
}

const MAX_SEGMENT: usize = 128;

/// Sanitasi satu segmen nama: `/ \ : "` dan karakter kontrol jadi `_`, trim spasi, buang titik
/// di akhir, batasi 128 karakter. Segmen kosong menjadi `_`. `\` ikut diganti supaya hasilnya
/// sama di semua OS (crate `tar` di Windows memperlakukan `\` sebagai pemisah path).
pub fn sanitize_segment(name: &str) -> String {
    let replaced: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '"' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = replaced.trim();
    let trimmed = trimmed.trim_end_matches('.').trim_end();
    let limited: String = trimmed.chars().take(MAX_SEGMENT).collect();
    let limited = limited.trim_end().trim_end_matches('.').to_string();
    if limited.is_empty() {
        "_".into()
    } else {
        limited
    }
}

/// Folder email: tanpa kelas, `IPF.Note*`, `IPF.Imap`, atau kelas yang bukan `IPF.*`.
pub fn is_mail_class(class: &Option<String>) -> bool {
    let up = class.as_deref().unwrap_or("").trim().to_ascii_uppercase();
    !up.starts_with("IPF.") || up == "IPF.NOTE" || up.starts_with("IPF.NOTE.") || up == "IPF.IMAP"
}

/// Memetakan pohon di bawah akar IPM subtree ke daftar folder berurutan (pre-order).
/// `wastebasket_nid` memetakan Deleted Items lewat entry ID store, bukan nama.
pub fn plan(root: &FolderNode, wastebasket_nid: Option<u32>) -> Vec<PlannedFolder> {
    let mut out = Vec::new();
    walk_children(root, "", 0, true, wastebasket_nid, None, &mut out);
    out
}

fn walk_children(
    parent: &FolderNode,
    parent_path: &str,
    depth: usize,
    top: bool,
    wastebasket: Option<u32>,
    inherited: Option<Special>,
    out: &mut Vec<PlannedFolder>,
) {
    // Kunci nama (huruf kecil) → jumlah pemakaian, untuk tabrakan setelah sanitasi.
    let mut used: HashMap<String, u32> = HashMap::new();
    for child in &parent.children {
        let special = if top {
            if Some(child.nid) == wastebasket {
                Some(Special::Trash)
            } else {
                special_by_name(&child.name)
            }
        } else {
            None
        };
        let mut name = match special {
            Some(s) => s.zimbra_name().to_string(),
            None => sanitize_segment(&child.name),
        };
        // Folder level atas bernama persis seperti folder sistem digabung (perilaku Zimbra).
        let is_system_name = top && special_by_name(&name).is_some();
        let key = name.to_lowercase();
        let n = used.entry(key.clone()).or_insert(0);
        *n += 1;
        if *n > 1 && !is_system_name && special.is_none() {
            // Tabrakan: ` (2)`, ` (3)`, dan seterusnya.
            name = format!("{name} ({n})");
            used.insert(name.to_lowercase(), 1);
        }
        let path = if parent_path.is_empty() {
            name.clone()
        } else {
            format!("{parent_path}/{name}")
        };
        let skip = if let Some(e) = &child.error {
            Some(SkipReason::Unreadable(e.clone()))
        } else if !is_mail_class(&child.container_class) {
            Some(SkipReason::NonMail(
                child.container_class.clone().unwrap_or_default(),
            ))
        } else {
            None
        };
        out.push(PlannedFolder {
            nid: child.nid,
            source_name: child.name.clone(),
            path: path.clone(),
            name,
            special,
            in_special: special.or(inherited),
            depth,
            item_count: child.item_count,
            skip: skip.clone(),
        });
        // Folder non-email (kalender, kontak, ...) beserta turunannya tidak ditulis di v1.
        if skip.is_none() {
            walk_children(
                child,
                &path,
                depth + 1,
                false,
                wastebasket,
                special.or(inherited),
                out,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(nid: u32, name: &str, children: Vec<FolderNode>) -> FolderNode {
        FolderNode {
            nid,
            name: name.into(),
            container_class: Some("IPF.Note".into()),
            item_count: 1,
            children,
            error: None,
        }
    }

    #[test]
    fn sanitizes_segments() {
        assert_eq!(sanitize_segment("A/B"), "A_B");
        assert_eq!(sanitize_segment("a:b\"c\\d"), "a_b_c_d");
        assert_eq!(sanitize_segment("x\u{7}y\u{7f}"), "x_y_");
        assert_eq!(sanitize_segment("  Akhir.. "), "Akhir");
        assert_eq!(sanitize_segment(".."), "_");
        assert_eq!(sanitize_segment(""), "_");
        assert_eq!(sanitize_segment("日本語 ☕ café"), "日本語 ☕ café");
        assert_eq!(sanitize_segment(&"k".repeat(200)).chars().count(), 128);
    }

    #[test]
    fn maps_special_folders_and_nested() {
        let root = node(
            0,
            "root",
            vec![
                node(1, "Inbox", vec![node(2, "Proyek", vec![])]),
                node(3, "Sent Items", vec![node(4, "Arsip", vec![])]),
                node(5, "Deleted Items", vec![]),
                node(6, "Junk E-mail", vec![]),
                node(7, "Drafts", vec![]),
                node(8, "Outbox", vec![]),
                node(9, "Lain", vec![]),
            ],
        );
        let p: Vec<String> = plan(&root, None).into_iter().map(|f| f.path).collect();
        assert_eq!(
            p,
            [
                "Inbox",
                "Inbox/Proyek",
                "Sent",
                "Sent/Arsip",
                "Trash",
                "Junk",
                "Drafts",
                "Outbox",
                "Lain"
            ]
        );
    }

    #[test]
    fn wastebasket_nid_wins_over_name() {
        let root = node(0, "root", vec![node(5, "Elementos eliminados", vec![])]);
        let p = plan(&root, Some(5));
        assert_eq!(p[0].path, "Trash");
        assert_eq!(p[0].special, Some(Special::Trash));
    }

    #[test]
    fn resolves_collisions_but_merges_system_names() {
        let root = node(
            0,
            "root",
            vec![
                node(1, "A/B", vec![]),
                node(2, "A_B", vec![]),
                node(3, "a_b", vec![]),
                node(4, "Sent Items", vec![]),
                node(5, "Sent", vec![]),
            ],
        );
        let p: Vec<String> = plan(&root, None).into_iter().map(|f| f.path).collect();
        assert_eq!(p, ["A_B", "A_B (2)", "a_b (3)", "Sent", "Sent"]);
    }

    #[test]
    fn skips_non_mail_folders_with_subtree() {
        let mut cal = node(1, "Calendar", vec![node(2, "Sub", vec![])]);
        cal.container_class = Some("IPF.Appointment".into());
        let root = node(0, "root", vec![cal, node(3, "Inbox", vec![])]);
        let p = plan(&root, None);
        assert_eq!(p.len(), 2);
        assert!(matches!(p[0].skip, Some(SkipReason::NonMail(_))));
        assert_eq!(p[1].path, "Inbox");
    }
}
