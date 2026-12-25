//! La parte que habla con Windows.

use std::{
    env, io,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use winreg::{
    HKCU, HKLM, RegKey, RegValue,
    enums::{KEY_QUERY_VALUE, KEY_SET_VALUE, REG_BINARY},
    types::FromRegValue,
};

use super::{Approval, StartupItem};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

const RUN_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";

const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

pub fn set_enabled(approval: &Approval, enabled: bool) -> Result<(), String> {
    let root = if approval.machine { HKLM } else { HKCU };
    let path = format!(r"{APPROVED}\{}", approval.list);
    write_approval(root, &path, &approval.value, enabled).map_err(|error| {
        if error.kind() == io::ErrorKind::PermissionDenied {
            "hace falta abrir la terminal como administrador".into()
        } else {
            error.to_string()
        }
    })
}

/// Doce bytes: el estado y, si está desactivado, desde cuándo.
fn write_approval(root: &RegKey, path: &str, name: &str, enabled: bool) -> io::Result<()> {
    let (key, _) = root.create_subkey_with_flags(path, KEY_QUERY_VALUE | KEY_SET_VALUE)?;
    let previous = key
        .get_raw_value(name)
        .ok()
        .and_then(|value| value.bytes.first().copied())
        .unwrap_or(2);
    let mut bytes = vec![0u8; 12];
    bytes[0] = (previous & !1) | u8::from(!enabled);
    if !enabled {
        // FILETIME: intervalos de 100 ns desde 1601.
        let since_1970 = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let time = (since_1970.as_secs() + 11_644_473_600) * 10_000_000
            + u64::from(since_1970.subsec_nanos() / 100);
        bytes[4..].copy_from_slice(&time.to_le_bytes());
    }
    key.set_raw_value(
        name,
        &RegValue {
            bytes: bytes.into(),
            vtype: REG_BINARY,
        },
    )
}

pub fn items() -> Vec<StartupItem> {
    let mut items = Vec::new();
    read_run_key(false, RUN, "Run", "Usuario", &mut items);
    read_run_key(true, RUN, "Run", "Equipo", &mut items);
    read_run_key(true, RUN_32, "Run32", "Equipo (32 bits)", &mut items);
    read_folder(false, "APPDATA", "Carpeta del usuario", &mut items);
    read_folder(true, "ProgramData", "Carpeta común", &mut items);
    items.sort_by_key(|item| item.name.to_lowercase());
    items
}

fn read_run_key(
    machine: bool,
    path: &str,
    list: &'static str,
    origin: &'static str,
    items: &mut Vec<StartupItem>,
) {
    let root = if machine { HKLM } else { HKCU };
    let Ok(key) = root.open_subkey(path) else {
        return;
    };
    for (name, value) in key.enum_values().flatten() {
        // El valor predeterminado de la clave no tiene nombre ni es un programa.
        if name.is_empty() {
            continue;
        }
        items.push(StartupItem {
            command: String::from_reg_value(&value).unwrap_or_default(),
            enabled: is_enabled(root, list, &name),
            origin,
            approval: Approval {
                machine,
                list,
                value: name.clone(),
            },
            name,
        });
    }
}

fn read_folder(machine: bool, variable: &str, origin: &'static str, items: &mut Vec<StartupItem>) {
    let Some(base) = env::var_os(variable) else {
        return;
    };
    let root = if machine { HKLM } else { HKCU };
    let folder = PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs\Startup");
    let Ok(entries) = folder.read_dir() else {
        return;
    };
    for entry in entries.flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        if file.eq_ignore_ascii_case("desktop.ini") {
            continue;
        }
        let path = entry.path();
        items.push(StartupItem {
            name: path
                .file_stem()
                .map_or_else(|| file.clone(), |stem| stem.to_string_lossy().into_owned()),
            command: path.display().to_string(),
            enabled: is_enabled(root, "StartupFolder", &file),
            origin,
            approval: Approval {
                machine,
                list: "StartupFolder",
                value: file,
            },
        });
    }
}

/// Windows guarda aquí lo que se desactiva desde el Administrador de tareas: el primer byte
/// es impar si está desactivado. Sin registro, el programa está activo.
fn is_enabled(root: &RegKey, approved: &str, name: &str) -> bool {
    read_approval(root, &format!(r"{APPROVED}\{approved}"), name)
}

fn read_approval(root: &RegKey, path: &str, name: &str) -> bool {
    root.open_subkey(path)
        .and_then(|key| key.get_raw_value(name))
        .ok()
        .and_then(|value| value.bytes.first().copied())
        .is_none_or(|byte| byte % 2 == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_approval_round_trips() {
        let path = format!(r"Software\crazyterm-test-{}", std::process::id());
        assert!(read_approval(HKCU, &path, "App"));
        for enabled in [false, true, false] {
            write_approval(HKCU, &path, "App", enabled).unwrap();
            assert_eq!(read_approval(HKCU, &path, "App"), enabled);
        }
        let key = HKCU.open_subkey(&path).unwrap();
        let value = key.get_raw_value("App").unwrap();
        HKCU.delete_subkey_all(&path).unwrap();
        assert_eq!((value.bytes.len(), value.bytes[0]), (12, 3));
    }

    #[test]
    fn startup_items_have_names() {
        assert!(items().iter().all(|item| !item.name.is_empty()));
    }
}
