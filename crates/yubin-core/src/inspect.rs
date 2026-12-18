//! `inspect`: pohon folder PST dengan jumlah item, tanpa membuka satu pun pesan.

use crate::error::{Error, Result};
use crate::pst::{FolderNode, PstReader};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct FolderReport {
    pub name: String,
    /// Jumlah item di folder ini (tanpa subfolder).
    pub items: u64,
    pub container_class: Option<String>,
    /// Folder non-email tidak dikonversi di v1.
    pub converted: bool,
    pub error: Option<String>,
    pub children: Vec<FolderReport>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InspectReport {
    pub file: String,
    pub size_bytes: u64,
    pub format: String,
    pub password_protected: bool,
    pub total_items: u64,
    pub folders: Vec<FolderReport>,
}

fn report(n: &FolderNode, parent_converted: bool) -> FolderReport {
    let converted =
        parent_converted && n.error.is_none() && crate::layout::is_mail_class(&n.container_class);
    FolderReport {
        name: n.name.clone(),
        items: n.item_count,
        container_class: n.container_class.clone(),
        converted,
        error: n.error.clone(),
        children: n.children.iter().map(|c| report(c, converted)).collect(),
    }
}

fn total(f: &FolderReport) -> u64 {
    f.items + f.children.iter().map(total).sum::<u64>()
}

pub fn inspect_pst(path: &Path) -> Result<InspectReport> {
    let size = std::fs::metadata(path)
        .map_err(|source| Error::Open {
            path: path.to_path_buf(),
            source,
        })?
        .len();
    let reader = PstReader::open(path)?;
    let tree = reader.folder_tree()?;
    let folders: Vec<FolderReport> = tree.children.iter().map(|c| report(c, true)).collect();
    let info = reader.info();
    Ok(InspectReport {
        file: path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        size_bytes: size,
        format: if info.ansi { "ansi" } else { "unicode" }.to_string(),
        password_protected: info.password_protected,
        total_items: folders.iter().map(total).sum(),
        folders,
    })
}
