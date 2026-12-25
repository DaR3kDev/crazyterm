//! La parte que habla con Windows.

use std::{
    slice, thread,
    time::{Duration, Instant},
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

use super::{Service, ServiceAction, ServiceState};

pub fn list() -> Vec<Service> {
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
pub fn control(name: &str, action: ServiceAction) -> Result<(), String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_windows_services() {
        let services = list();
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
            control("crazyterm-no-existe", ServiceAction::Restart),
            Err("el servicio ya no existe".into())
        );
        // RpcSs siempre está en marcha.
        let error = control("RpcSs", ServiceAction::Start).unwrap_err();
        assert!(
            error.contains("administrador") || error.contains("ya estaba"),
            "{error}"
        );
    }
}
