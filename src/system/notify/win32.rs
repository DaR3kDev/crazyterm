//! La parte que habla con Windows.

use windows::{
    Win32::{
        Foundation::HWND,
        UI::{
            Shell::{
                NIF_ICON, NIF_INFO, NIF_TIP, NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY,
                NOTIFY_ICON_MESSAGE, NOTIFYICONDATAW, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, HWND_MESSAGE, IDI_WARNING, LoadIconW,
                WINDOW_EX_STYLE, WINDOW_STYLE,
            },
        },
    },
    core::w,
};

use super::Alert;

/// Icono de la bandeja. No sale hasta el primer aviso.
#[derive(Default)]
pub struct Tray {
    window: Option<HWND>,
}

impl Tray {
    pub fn show(&mut self, alert: &Alert) -> Result<(), String> {
        let window = match self.window {
            Some(window) => window,
            None => create_window()?,
        };
        self.window = Some(window);
        let mut data = icon(window);
        // SAFETY: carga un icono del propio sistema, que no hay que liberar.
        data.hIcon = unsafe { LoadIconW(None, IDI_WARNING) }.map_err(|e| e.message())?;
        data.uFlags = NIF_ICON | NIF_TIP | NIF_INFO;
        data.dwInfoFlags = NIIF_WARNING;
        write(&mut data.szTip, "crazyterm");
        write(&mut data.szInfoTitle, &alert.title);
        write(&mut data.szInfo, &alert.body);
        // Si el Explorador se reinició, el icono ya no existe y hay que ponerlo otra vez.
        if send(NIM_MODIFY, &data) || send(NIM_ADD, &data) {
            Ok(())
        } else {
            Err("Windows rechazó el aviso".into())
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        if let Some(window) = self.window {
            send(NIM_DELETE, &icon(window));
            // SAFETY: la ventana la creó este mismo hilo.
            let _ = unsafe { DestroyWindow(window) };
        }
    }
}

/// Ventana invisible: el icono tiene que pertenecer a alguna.
fn create_window() -> Result<HWND, String> {
    // SAFETY: usa una clase del sistema y textos constantes.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("crazyterm"),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )
    };
    window.map_err(|error| error.message())
}

fn icon(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        ..Default::default()
    }
}

fn send(message: NOTIFY_ICON_MESSAGE, data: &NOTIFYICONDATAW) -> bool {
    // SAFETY: `data` indica su tamaño y vive durante la llamada.
    unsafe { Shell_NotifyIconW(message, &raw const *data) }.as_bool()
}

/// Copia el texto dejando el cero final. Si no cabe, se corta entre letras.
fn write(target: &mut [u16], text: &str) {
    let room = target.len() - 1;
    let fits = text.encode_utf16().count() <= room;
    let limit = if fits { room } else { room - 1 };
    let mut used = 0;
    let mut buffer = [0; 2];
    for letter in text.chars() {
        let units = letter.encode_utf16(&mut buffer);
        if used + units.len() > limit {
            break;
        }
        target[used..used + units.len()].copy_from_slice(units);
        used += units.len();
    }
    if !fits {
        target[used] = u16::from(b'.');
        used += 1;
    }
    target[used..].fill(0);
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn long_texts_are_cut_between_letters() {
        let written = |text: &str| {
            let mut target = [7; 6];
            write(&mut target, text);
            let end = target.iter().position(|unit| *unit == 0).unwrap();
            String::from_utf16(&target[..end]).unwrap()
        };
        assert_eq!(written("ñandú"), "ñandú");
        assert_eq!(written("memoria"), "memo.");
        // Un emoji ocupa dos y no puede quedar partido.
        assert_eq!(written("abc🔥de"), "abc.");
    }
}
