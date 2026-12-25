//! En qué se va el espacio de un disco: recorre sus carpetas y suma lo que ocupa cada una.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};

/// Se recorren varias carpetas a la vez. Más hilos no ayudan a un disco duro.
const WORKERS: usize = 4;
/// Los archivos menores solo se cuentan: guardar sus nombres llenaría la memoria.
const BIG_FILE: u64 = 1024 * 1024;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Folder {
    pub name: String,
    pub parent: usize,
    /// Con todo lo que cuelga de ella.
    pub size: u64,
    pub files: u64,
    pub children: Vec<usize>,
    pub big: Vec<(String, u64)>,
    /// Suma y número de los archivos pequeños que contiene directamente.
    pub small: (u64, u64),
}

/// Carpetas de un disco. La primera es la raíz, y cada una va detrás de la que la contiene.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Tree {
    pub root: PathBuf,
    pub folders: Vec<Folder>,
    /// Carpetas que Windows no dejó leer.
    pub denied: u64,
}

impl Tree {
    pub fn path(&self, mut folder: usize) -> PathBuf {
        let mut names = Vec::new();
        while folder != 0 {
            names.push(&self.folders[folder].name);
            folder = self.folders[folder].parent;
        }
        let mut path = self.root.clone();
        path.extend(names.into_iter().rev());
        path
    }

    /// Los archivos más grandes dentro de una carpeta, a cualquier profundidad.
    pub fn biggest(&self, folder: usize, count: usize) -> Vec<(usize, &str, u64)> {
        let mut found = Vec::new();
        let mut pending = vec![folder];
        while let Some(index) = pending.pop() {
            let folder = &self.folders[index];
            let big = folder.big.iter();
            found.extend(big.map(|(name, size)| (index, name.as_str(), *size)));
            pending.extend(&folder.children);
        }
        found.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(b.1)));
        found.truncate(count);
        found
    }

    /// Suma cada carpeta a la que la contiene.
    fn add_up(&mut self) {
        for index in (0..self.folders.len()).rev() {
            let folder = &mut self.folders[index];
            folder.size += folder.small.0 + folder.big.iter().map(|(_, size)| size).sum::<u64>();
            folder.files += folder.small.1 + folder.big.len() as u64;
            let (size, files, parent) = (folder.size, folder.files, folder.parent);
            if index != 0 {
                let parent = &mut self.folders[parent];
                parent.size += size;
                parent.files += files;
                parent.children.push(index);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum Scan {
    Running { files: u64, bytes: u64 },
    Done(Arc<Tree>),
    Failed(String),
}

#[derive(Default)]
struct Queue {
    pending: Vec<(usize, PathBuf)>,
    /// Hilos que están leyendo una carpeta y pueden añadir más.
    busy: usize,
}

struct Shared<'a> {
    queue: Mutex<Queue>,
    ready: Condvar,
    folders: Mutex<Vec<Folder>>,
    files: AtomicU64,
    bytes: AtomicU64,
    denied: AtomicU64,
    cancel: &'a AtomicBool,
}

/// Recorre un disco sin cambiar nada en él. `None` si se canceló.
pub fn scan(
    root: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<Option<Tree>, String> {
    // Si no se puede ni abrir, no hay nada que contar.
    fs::read_dir(root).map_err(|error| error.to_string())?;
    let shared = Shared {
        queue: Mutex::new(Queue {
            pending: vec![(0, root.to_owned())],
            busy: 0,
        }),
        ready: Condvar::new(),
        folders: Mutex::new(vec![Folder::default()]),
        files: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
        denied: AtomicU64::new(0),
        cancel,
    };
    thread::scope(|scope| {
        let workers: Vec<_> = (0..WORKERS)
            .map(|_| scope.spawn(|| work(&shared)))
            .collect();
        while workers.iter().any(|worker| !worker.is_finished()) {
            thread::sleep(Duration::from_millis(100));
            progress(shared.files.load(Relaxed), shared.bytes.load(Relaxed));
        }
    });
    if cancel.load(Relaxed) {
        return Ok(None);
    }
    let mut tree = Tree {
        root: root.to_owned(),
        folders: shared.folders.into_inner().unwrap_or_default(),
        denied: shared.denied.into_inner(),
    };
    tree.add_up();
    Ok(Some(tree))
}

fn work(shared: &Shared) {
    loop {
        let (index, path) = {
            let Ok(mut queue) = shared.queue.lock() else {
                return;
            };
            loop {
                if shared.cancel.load(Relaxed) {
                    queue.pending.clear();
                    shared.ready.notify_all();
                    return;
                }
                if let Some(next) = queue.pending.pop() {
                    queue.busy += 1;
                    break next;
                }
                if queue.busy == 0 {
                    shared.ready.notify_all();
                    return;
                }
                queue = match shared.ready.wait(queue) {
                    Ok(queue) => queue,
                    Err(_) => return,
                };
            }
        };
        let (folder, names) = read(shared, &path);
        let first = {
            let Ok(mut folders) = shared.folders.lock() else {
                return;
            };
            folders[index].big = folder.big;
            folders[index].small = folder.small;
            let first = folders.len();
            folders.extend(names.iter().map(|name| Folder {
                name: name.to_string_lossy().into_owned(),
                parent: index,
                ..Folder::default()
            }));
            first
        };
        let Ok(mut queue) = shared.queue.lock() else {
            return;
        };
        let children = names.iter().enumerate();
        queue
            .pending
            .extend(children.map(|(offset, name)| (first + offset, path.join(name))));
        queue.busy -= 1;
        shared.ready.notify_all();
    }
}

/// Archivos de una carpeta, y los nombres de las que contiene.
fn read(shared: &Shared, path: &Path) -> (Folder, Vec<std::ffi::OsString>) {
    let mut folder = Folder::default();
    let mut names = Vec::new();
    let Ok(entries) = fs::read_dir(path) else {
        shared.denied.fetch_add(1, Relaxed);
        return (folder, names);
    };
    let (mut files, mut bytes) = (0, 0);
    for entry in entries.flatten() {
        // En Windows, estos datos ya vienen con la lista: no hay que abrir cada archivo.
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        // Los enlaces llevan a otro sitio, que ya se cuenta por su lado.
        if metadata.is_symlink() {
            continue;
        }
        if metadata.is_dir() {
            if imp::belongs(path, &metadata) {
                names.push(entry.file_name());
            }
            continue;
        }
        let size = imp::size(&entry, &metadata);
        files += 1;
        bytes += size;
        if size >= BIG_FILE {
            let name = entry.file_name().to_string_lossy().into_owned();
            folder.big.push((name, size));
        } else {
            folder.small.0 += size;
            folder.small.1 += 1;
        }
    }
    shared.files.fetch_add(files, Relaxed);
    shared.bytes.fetch_add(bytes, Relaxed);
    (folder, names)
}

/// Qué es algo que suele ocupar mucho, y qué se puede hacer con ello.
pub fn explain(name: &str) -> Option<&'static str> {
    Some(match name.to_lowercase().as_str() {
        "windows" => "Windows. No borres nada a mano: usa Mantenimiento.",
        "winsxs" => {
            "Copias que Windows usa para repararse. Comparte archivos con el resto de Windows: ocupa menos de lo que parece."
        }
        "installer" => {
            "Lo necesitan los programas para actualizarse o desinstalarse: no lo borres."
        }
        "$recycle.bin" => "La papelera de cada usuario. Se vacía desde el Escritorio.",
        "system volume information" => "Puntos de restauración e índices de Windows.",
        "pagefile.sys" | "swapfile.sys" => "Memoria virtual de Windows: no la borres.",
        "hiberfil.sys" => {
            "Guarda la memoria al hibernar y en el inicio rápido. Lo gestiona Windows."
        }
        "windows.old" => "Tu Windows anterior. Se quita en Configuración, Sistema, Almacenamiento.",
        "softwaredistribution" => "Descargas de Windows Update.",
        "temp" | "tmp" => "Archivos temporales. Mantenimiento borra los antiguos.",
        "program files" | "program files (x86)" => {
            "Programas instalados. Se quitan en Configuración, Aplicaciones."
        }
        "users" => "Los archivos y los datos de los programas de cada usuario.",
        "appdata" | "programdata" => {
            "Datos de tus programas: borrarlos puede hacer que pierdan su configuración."
        }
        "node_modules" => {
            "Dependencias de un proyecto de JavaScript. Se recuperan con npm install."
        }
        "target" => "Si es de un proyecto de Rust, es lo compilado: cargo clean lo borra.",
        ".cargo" | ".rustup" => "Rust y las librerías que has descargado.",
        "steamapps" => "Juegos de Steam. Se desinstalan desde Steam.",
        "epic games" => "Juegos de Epic. Se desinstalan desde su programa.",
        "ext4.vhdx" | "docker_data.vhdx" => {
            "Disco de Linux (WSL) o de Docker. Crece y no encoge solo."
        }
        _ => return None,
    })
}

/// Abre el Explorador con ese archivo o carpeta marcado.
#[cfg(windows)]
pub fn reveal(path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    // Un nombre de Windows no puede llevar comillas, así que no puede salirse de las suyas.
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(not(windows))]
pub fn reveal(_path: &Path) -> Result<(), String> {
    Err("solo disponible en Windows".into())
}

#[cfg(windows)]
mod imp {
    use std::{
        fs::{DirEntry, Metadata},
        os::windows::fs::MetadataExt,
        path::Path,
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
}

#[cfg(unix)]
mod imp {
    use std::{
        fs::{DirEntry, Metadata},
        os::unix::fs::MetadataExt,
        path::Path,
    };

    /// Las carpetas donde se monta otro disco se cuentan con él.
    pub fn belongs(parent: &Path, folder: &Metadata) -> bool {
        parent
            .metadata()
            .is_ok_and(|parent| parent.dev() == folder.dev())
    }

    pub fn size(_entry: &DirEntry, file: &Metadata) -> u64 {
        file.blocks() * 512
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn adds_up_every_folder() {
        let root = std::env::temp_dir().join(format!("crazyterm-scan-{}", std::process::id()));
        let deep = root.join("a").join("b");
        fs::create_dir_all(&deep).unwrap();
        fs::create_dir(root.join("vacía")).unwrap();
        let big = vec![7; 2 * BIG_FILE as usize];
        fs::write(deep.join("grande.bin"), &big).unwrap();
        fs::write(root.join("a").join("chico.txt"), [7; 4096]).unwrap();

        let go = AtomicBool::new(false);
        let tree = scan(&root, &go, |_, _| {}).unwrap().unwrap();
        let stop = AtomicBool::new(true);
        let cancelled = scan(&root, &stop, |_, _| {});
        fs::remove_dir_all(&root).unwrap();

        assert_eq!(cancelled, Ok(None));
        assert_eq!((tree.folders.len(), tree.denied), (4, 0));
        assert_eq!(
            (tree.folders[0].size, tree.folders[0].files),
            (2 * BIG_FILE + 4096, 2)
        );
        assert_eq!(tree.folders[0].children.len(), 2);
        let biggest = tree.biggest(0, 10);
        assert_eq!(biggest.len(), 1);
        assert_eq!(tree.path(biggest[0].0), deep);
        assert!(scan(&root, &go, |_, _| {}).is_err());
    }
}
