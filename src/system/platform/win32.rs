//! La parte que habla con Windows.

use std::{
    env, io,
    path::PathBuf,
    slice, thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use windows::{
    Win32::System::Services::{
        CloseServiceHandle, ControlService, ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW,
        OpenSCManagerW, OpenServiceW, QueryServiceStatus, SC_ENUM_PROCESS_INFO, SC_HANDLE,
        SC_MANAGER_CONNECT, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_CONTROL_STOP, SERVICE_PAUSED,
        SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START, SERVICE_STATE_ALL, SERVICE_STATUS,
        SERVICE_STATUS_CURRENT_STATE, SERVICE_STOP, SERVICE_STOPPED, SERVICE_WIN32, StartServiceW,
    },
    core::{HSTRING, PCWSTR},
};
use winreg::{
    HKCU, HKLM, RegKey, RegValue,
    enums::{KEY_QUERY_VALUE, KEY_SET_VALUE, REG_BINARY},
    types::FromRegValue,
};

use super::{Approval, Service, ServiceAction, ServiceState, StartupItem};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

pub fn services() -> Vec<Service> {
    let mut services = Vec::new();
    // SAFETY: el identificador se cierra una sola vez, después del último uso.
    unsafe {
        let Ok(manager) =
            OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_ENUMERATE_SERVICE)
        else {
            return services;
        };
        // 256 KB es el máximo que admite la llamada; `u64` garantiza la alineación.
        let mut buffer = vec![0u64; 32 * 1024];
        let mut resume = 0u32;
        loop {
            let (mut needed, mut count) = (0u32, 0u32);
            let bytes =
                slice::from_raw_parts_mut(buffer.as_mut_ptr().cast::<u8>(), buffer.len() * 8);
            let result = EnumServicesStatusExW(
                manager,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                Some(bytes),
                &mut needed,
                &mut count,
                Some(&mut resume),
                PCWSTR::null(),
            );
            // SAFETY: Windows escribió `count` registros al principio del búfer, y sus
            // cadenas apuntan dentro de él; se copian antes de la siguiente vuelta.
            let entries = slice::from_raw_parts(
                buffer.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
                count as usize,
            );
            services.extend(entries.iter().map(|entry| {
                let status = &entry.ServiceStatusProcess;
                Service {
                    name: entry.lpServiceName.to_string().unwrap_or_default(),
                    description: entry.lpDisplayName.to_string().unwrap_or_default(),
                    state: match status.dwCurrentState {
                        SERVICE_RUNNING => ServiceState::Running,
                        SERVICE_STOPPED => ServiceState::Stopped,
                        SERVICE_PAUSED => ServiceState::Paused,
                        _ => ServiceState::Changing,
                    },
                    pid: (status.dwProcessId != 0).then_some(status.dwProcessId),
                }
            }));
            // Falla con "hay más datos" mientras queden servicios por leer.
            if result.is_ok() || count == 0 || resume == 0 {
                break;
            }
        }
        let _ = CloseServiceHandle(manager);
    }
    services.sort_by_key(|service| service.name.to_lowercase());
    services
}

/// Cierra el identificador al salir, también si hay un error por el camino.
struct Handle(SC_HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: es el único dueño del identificador.
        let _ = unsafe { CloseServiceHandle(self.0) };
    }
}

/// Espera a que el servicio termine de cambiar, así que puede tardar varios segundos.
pub fn control_service(name: &str, action: ServiceAction) -> Result<(), String> {
    let access = SERVICE_QUERY_STATUS
        | match action {
            ServiceAction::Start => SERVICE_START,
            ServiceAction::Stop => SERVICE_STOP,
            ServiceAction::Restart => SERVICE_START | SERVICE_STOP,
        };
    // SAFETY: los identificadores siguen abiertos mientras vivan `manager` y `service`.
    let service = unsafe {
        let manager = Handle(
            OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT).map_err(explain)?,
        );
        Handle(OpenServiceW(manager.0, &HSTRING::from(name), access).map_err(explain)?)
    };
    if action != ServiceAction::Start {
        let mut status = SERVICE_STATUS::default();
        // SAFETY: `status` es válido durante toda la llamada.
        unsafe { ControlService(service.0, SERVICE_CONTROL_STOP, &mut status) }.map_err(explain)?;
        wait_for(&service, SERVICE_STOPPED)?;
    }
    if action != ServiceAction::Stop {
        // SAFETY: el servicio se abrió con permiso para arrancarlo.
        unsafe { StartServiceW(service.0, None) }.map_err(explain)?;
        wait_for(&service, SERVICE_RUNNING)?;
    }
    Ok(())
}

fn wait_for(service: &Handle, wanted: SERVICE_STATUS_CURRENT_STATE) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        let mut status = SERVICE_STATUS::default();
        // SAFETY: `status` es válido durante toda la llamada.
        unsafe { QueryServiceStatus(service.0, &mut status) }.map_err(explain)?;
        if status.dwCurrentState == wanted {
            return Ok(());
        }
        if status.dwCurrentState == SERVICE_STOPPED {
            return Err("el servicio se detuvo al arrancar".into());
        }
        thread::sleep(Duration::from_millis(200));
    }
    Err("el servicio no respondió en 30 segundos".into())
}

fn explain(error: windows::core::Error) -> String {
    // Los errores de Win32 llevan su código en los 16 bits bajos.
    match error.code().0 & 0xffff {
        5 => "hace falta abrir la terminal como administrador".into(),
        1051 => "otros servicios en ejecución dependen de él".into(),
        1052 => "Windows no permite detenerlo".into(),
        1056 => "ya estaba en ejecución".into(),
        1058 => "está deshabilitado".into(),
        1060 => "el servicio ya no existe".into(),
        1062 => "ya estaba detenido".into(),
        _ => error.message(),
    }
}

pub fn set_startup(approval: &Approval, enabled: bool) -> Result<(), String> {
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

pub fn startup_items() -> Vec<StartupItem> {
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
    fn lists_windows_services() {
        let services = services();
        let rpc = services
            .iter()
            .find(|service| service.name.eq_ignore_ascii_case("RpcSs"))
            .unwrap();
        assert_eq!(rpc.state, ServiceState::Running);
        assert!(rpc.pid.is_some());
        let mut names: Vec<_> = services.iter().map(|service| &service.name).collect();
        names.dedup();
        assert_eq!(names.len(), services.len());
    }

    /// Ninguna de estas órdenes puede cambiar nada, ni siquiera como administrador.
    #[test]
    fn service_errors_are_explained() {
        assert_eq!(
            control_service("crazyterm-no-existe", ServiceAction::Restart),
            Err("el servicio ya no existe".into())
        );
        // RpcSs siempre está en marcha.
        let error = control_service("RpcSs", ServiceAction::Start).unwrap_err();
        assert!(
            error.contains("administrador") || error.contains("ya estaba"),
            "{error}"
        );
    }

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
        assert!(startup_items().iter().all(|item| !item.name.is_empty()));
    }
}
