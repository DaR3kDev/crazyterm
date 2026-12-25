//! La parte que habla con Windows.

use std::{ffi::c_void, process::Command, ptr};

use windows::{
    Win32::{
        Foundation::{ERROR_SUCCESS, HLOCAL, LocalFree},
        Graphics::Gdi::{
            DEVMODEW, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE, EnumDisplaySettingsW,
        },
        System::Power::{PowerGetActiveScheme, PowerReadFriendlyName, PowerSetActiveScheme},
    },
    core::{GUID, PCWSTR},
};
use winreg::{HKCU, enums::KEY_READ};

use super::{Plan, Settings};

const SAVER: GUID = GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a);
const BALANCED: GUID = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
const HIGH: GUID = GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c);
const GAME_BAR: &str = r"Software\Microsoft\GameBar";
const GAME_MODE: &str = "AutoGameModeEnabled";

pub fn read() -> Settings {
    Settings {
        plan: active_plan(),
        high_available: exists(&HIGH),
        refresh: refresh_rates(),
        game_mode: Some(game_mode()),
        leftovers: None,
    }
}

fn active_plan() -> Option<Plan> {
    let mut active: *mut GUID = ptr::null_mut();
    // SAFETY: Windows reserva el identificador; se copia y se libera una sola vez.
    let id = unsafe {
        if PowerGetActiveScheme(None, &raw mut active) != ERROR_SUCCESS || active.is_null() {
            return None;
        }
        let id = *active;
        LocalFree(Some(HLOCAL(active.cast::<c_void>())));
        id
    };
    Some(match id {
        SAVER => Plan::Saver,
        BALANCED => Plan::Balanced,
        HIGH => Plan::High,
        _ => Plan::Other,
    })
}

fn exists(plan: &GUID) -> bool {
    let mut size = 0;
    // SAFETY: sin destino, solo devuelve el tamaño del nombre.
    let result = unsafe {
        PowerReadFriendlyName(
            None,
            Some(&raw const *plan),
            None,
            None,
            None,
            &raw mut size,
        )
    };
    result == ERROR_SUCCESS && size > 0
}

pub fn set_plan(plan: Plan) -> Result<(), String> {
    let id = match plan {
        Plan::Saver => SAVER,
        Plan::Balanced => BALANCED,
        Plan::High => HIGH,
        Plan::Other => return Err("no se sabe cuál es ese plan".into()),
    };
    // SAFETY: `id` vive durante la llamada.
    let result = unsafe { PowerSetActiveScheme(None, Some(&raw const id)) };
    result
        .ok()
        .map_err(|error| format!("no se pudo cambiar el plan: {}", error.message()))
}

fn refresh_rates() -> Option<(u32, u32)> {
    let mode = |index| {
        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        // SAFETY: `mode` vive durante la llamada e indica su tamaño. Sin nombre se consulta la
        // pantalla principal.
        unsafe { EnumDisplaySettingsW(PCWSTR::null(), index, &raw mut mode) }
            .as_bool()
            .then_some(mode)
    };
    let current = mode(ENUM_CURRENT_SETTINGS)?;
    let best = (0..)
        .map_while(|index| mode(ENUM_DISPLAY_SETTINGS_MODE(index)))
        .filter(|mode| {
            mode.dmPelsWidth == current.dmPelsWidth && mode.dmPelsHeight == current.dmPelsHeight
        })
        .map(|mode| mode.dmDisplayFrequency)
        .max()?;
    // 0 y 1 significan "la predeterminada", no una frecuencia.
    (current.dmDisplayFrequency > 1).then_some((current.dmDisplayFrequency, best))
}

/// De fábrica está activado, y entonces Windows no escribe nada en el registro.
fn game_mode() -> bool {
    HKCU.open_subkey_with_flags(GAME_BAR, KEY_READ)
        .and_then(|key| key.get_value::<u32, _>(GAME_MODE))
        .map_or(true, |value| value != 0)
}

pub fn enable_game_mode() -> Result<(), String> {
    HKCU.create_subkey(GAME_BAR)
        .and_then(|(key, _)| key.set_value(GAME_MODE, &1_u32))
        .map_err(|error| format!("no se pudo activar: {error}"))
}

pub fn open_settings(page: &str) -> Result<(), String> {
    Command::new("explorer.exe")
        .arg(page)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("no se pudo abrir: {error}"))
}
