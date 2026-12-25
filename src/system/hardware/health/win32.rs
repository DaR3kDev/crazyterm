//! La parte que habla con Windows.

use std::{
    env,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
};

use windows::{
    Win32::{
        Foundation::CloseHandle,
        Storage::FileSystem::{
            CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
            OPEN_EXISTING,
        },
        System::{
            IO::DeviceIoControl,
            Ioctl::{
                IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_PROPERTY_QUERY,
                STORAGE_TEMPERATURE_DATA_DESCRIPTOR, StorageDeviceTemperatureProperty,
            },
        },
    },
    core::HSTRING,
};

use super::Report;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SCRIPT: &str = include_str!("health.ps1");

/// Ejecuta un programa de la carpeta de Windows y devuelve lo que escribe.
pub fn run_windows_program(program: &str, arguments: &[&str]) -> Result<Vec<u8>, String> {
    let windows = env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let output = Command::new(PathBuf::from(windows).join("System32").join(program))
        .args(arguments)
        // PowerShell 7 deja aquí módulos que Windows PowerShell no puede cargar.
        .env_remove("PSModulePath")
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| format!("No se pudo leer la salud: {error}"))?;
    Ok(output.stdout)
}

pub fn read() -> Result<Report, String> {
    let powershell = r"WindowsPowerShell\v1.0\powershell.exe";
    let json = run_windows_program(
        powershell,
        &["-NoProfile", "-NonInteractive", "-Command", SCRIPT],
    )?;
    serde_json::from_slice(&json).map_err(|error| format!("No se pudo leer la salud: {error}"))
}

/// Temperatura que publica el propio disco. No requiere permisos de administrador.
pub fn disk_temperature(number: u32) -> Option<i16> {
    let path = HSTRING::from(format!(r"\\.\PhysicalDrive{number}"));
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceTemperatureProperty,
        ..Default::default()
    };
    let mut data = STORAGE_TEMPERATURE_DATA_DESCRIPTOR::default();
    let mut read = 0;
    let size = size_of_val(&data) as u32;
    // SAFETY: `path`, `query` y `data` viven durante las llamadas, los tamaños son los suyos y
    // el identificador se cierra una sola vez.
    unsafe {
        // Sin pedir lectura ni escritura (0) solo se pueden consultar propiedades.
        let disk = CreateFileW(
            &path,
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .ok()?;
        let result = DeviceIoControl(
            disk,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some((&raw const query).cast()),
            size_of_val(&query) as u32,
            Some((&raw mut data).cast()),
            size,
            Some(&raw mut read),
            None,
        );
        let _ = CloseHandle(disk);
        result.ok()?;
    }
    let degrees = data.TemperatureInfo[0].Temperature;
    // Algunos discos responden 0 o valores imposibles cuando no tienen sensor.
    (read >= size && data.InfoCount > 0 && (1..=120).contains(&degrees)).then_some(degrees)
}
