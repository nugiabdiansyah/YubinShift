//! `inspect`: pohon folder PST dengan jumlah item, tanpa membuka satu pun pesan.

use crate::error::{Error, Result};
use crate::layout::{self, PlannedFolder};
use crate::pst::{FolderNode, PstReader};
use serde::Serialize;
use std::{collections::HashMap, path::Path};

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FolderReport {
    /// NID folder: pengenal stabil untuk seleksi (`--folder`, filter) dan `list_messages`.
    pub id: u32,
    /// Path tujuan di Zimbra setelah pemetaan dan sanitasi, atau `None` bila folder tidak
    /// dikonversi.
    pub zimbra_path: Option<String>,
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
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InspectReport {
    pub file: String,
    pub size_bytes: u64,
    pub format: String,
    pub password_protected: bool,
    pub total_items: u64,
    pub folders: Vec<FolderReport>,
}

fn report(
    n: &FolderNode,
    parent_converted: bool,
    paths: &HashMap<u32, &PlannedFolder>,
) -> FolderReport {
    let converted =
        parent_converted && n.error.is_none() && crate::layout::is_mail_class(&n.container_class);
    FolderReport {
        id: n.nid,
        zimbra_path: paths
            .get(&n.nid)
            .filter(|f| f.skip.is_none())
            .map(|f| f.path.clone()),
        name: n.name.clone(),
        items: n.item_count,
        container_class: n.container_class.clone(),
        converted,
        error: n.error.clone(),
        children: n
            .children
            .iter()
            .map(|c| report(c, converted, paths))
            .collect(),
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
    let plan = layout::plan(&tree, reader.info().wastebasket_nid);
    Ok(build_report(path, size, &reader, &tree, &plan))
}

/// Menyusun laporan dari pohon dan rencana yang sudah dibaca (dipakai juga oleh `PstSession`).
pub(crate) fn build_report(
    path: &Path,
    size: u64,
    reader: &PstReader,
    tree: &FolderNode,
    plan: &[PlannedFolder],
) -> InspectReport {
    let paths: HashMap<u32, &PlannedFolder> = plan.iter().map(|f| (f.nid, f)).collect();
    let folders: Vec<FolderReport> = tree
        .children
        .iter()
        .map(|c| report(c, true, &paths))
        .collect();
    let info = reader.info();
    InspectReport {
        file: path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        size_bytes: size,
        format: if info.ansi { "ansi" } else { "unicode" }.to_string(),
        password_protected: info.password_protected,
        total_items: folders.iter().map(total).sum(),
        folders,
    }
}
