//! La parte que habla con Windows.

use std::{
    fs::{DirEntry, Metadata},
    os::windows::{fs::MetadataExt, process::CommandExt},
    path::Path,
    process::Command,
};

use windows::{Win32::Storage::FileSystem::GetCompressedFileSizeW, core::HSTRING};

const SPARSE: u32 = 0x200;
const COMPRESSED: u32 = 0x800;
const OFFLINE: u32 = 0x1000;
/// Abrirla haría que OneDrive la descargara.
const RECALL_ON_OPEN: u32 = 0x4_0000;
const RECALL_ON_ACCESS: u32 = 0x40_0000;

pub fn belongs(_parent: &Path, folder: &Metadata) -> bool {
    folder.file_attributes() & RECALL_ON_OPEN == 0
}

/// Lo que ocupa de verdad, que puede ser menos que su tamaño.
pub fn size(entry: &DirEntry, file: &Metadata) -> u64 {
    let attributes = file.file_attributes();
    if attributes & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_ACCESS) != 0 {
        // Solo está en la nube.
        return 0;
    }
    if attributes & (SPARSE | COMPRESSED) == 0 {
        return file.len();
    }
    let mut high = 0;
    // SAFETY: `high` vive durante la llamada.
    let low = unsafe {
        GetCompressedFileSizeW(&HSTRING::from(entry.path().as_path()), Some(&raw mut high))
    };
    if low == u32::MAX {
        // Pudo fallar, y el tamaño normal es lo más parecido.
        return file.len();
    }
    u64::from(high) << 32 | u64::from(low)
}

pub fn reveal(path: &Path) -> Result<(), String> {
    // Un nombre de Windows no puede llevar comillas, así que no puede salirse de las suyas.
    Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}
