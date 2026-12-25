//! La parte que habla con Windows.

use std::{env, path::PathBuf};

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_CANCELLED},
        System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
        UI::{
            Shell::{
                SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
            },
            WindowsAndMessaging::SW_HIDE,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use super::Job;
use crate::system::hardware::health::run_windows_program;

const POWERSHELL: &str = r"WindowsPowerShell\v1.0\powershell.exe";
const SCAN: &str = include_str!("care.ps1");
const UPDATES: &str = "$ErrorActionPreference = 'Stop'; \
    $search = (New-Object -ComObject Microsoft.Update.Session).CreateUpdateSearcher(); \
    $search.Search('IsInstalled=0 and IsHidden=0').Updates.Count";

pub fn pending_updates() -> Result<usize, String> {
    let arguments = ["-NoProfile", "-NonInteractive", "-Command", UPDATES];
    let output =
        run_windows_program(POWERSHELL, &arguments).map_err(|_| "No se pudo abrir PowerShell")?;
    let count = String::from_utf8_lossy(&output).trim().parse();
    count.map_err(|_| "Windows Update no respondió".into())
}

/// El programa va entero en la orden: un archivo que se ejecuta como administrador podría
/// cambiarlo antes cualquier otro programa.
pub(super) fn arguments(jobs: &[Job]) -> String {
    let names: Vec<_> = jobs
        .iter()
        .map(|job| match job {
            Job::Disks => "'disks'",
            Job::Repair => "'repair'",
            _ => "'windows'",
        })
        .collect();
    let code = SCAN.lines().filter(|line| !line.starts_with('#'));
    let code: Vec<_> = code.map(str::trim).collect();
    format!(
        "-NoProfile -NonInteractive -Command \"$jobs = @({}); {}\"",
        names.join(","),
        code.join("\n")
    )
}

/// Windows pide permiso al usuario; si acepta, espera a que termine la revisión.
pub fn scan(jobs: &[Job]) -> Result<u32, String> {
    let windows = env::var_os("SystemRoot").ok_or("No se encuentra la carpeta de Windows")?;
    let program = PathBuf::from(windows).join("System32").join(POWERSHELL);
    let program = HSTRING::from(program.as_path());
    let arguments = HSTRING::from(arguments(jobs));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(program.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    let mut code = 0;
    // SAFETY: los textos viven durante la llamada, y el proceso se cierra una sola vez.
    unsafe {
        ShellExecuteExW(&raw mut info).map_err(|error| {
            if error.code() == ERROR_CANCELLED.to_hresult() {
                "No se dio permiso de administrador".to_owned()
            } else {
                format!("No se pudo empezar: {}", error.message())
            }
        })?;
        WaitForSingleObject(info.hProcess, INFINITE);
        let result = GetExitCodeProcess(info.hProcess, &raw mut code);
        let _ = CloseHandle(info.hProcess);
        result.map_err(|error| error.message())?;
    }
    Ok(code)
}
