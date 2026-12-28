//! Notificaciones de Windows. Se envían desde un hilo propio con un icono en la bandeja, que es lo
//! que Windows pide a las aplicaciones sin instalar, y que se quita al salir.

use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle},
};

use tracing::warn;

#[derive(Debug, Clone, PartialEq)]
pub struct Alert {
    pub title: String,
    pub body: String,
}

pub struct Notifier {
    alerts: Option<Sender<Alert>>,
    thread: Option<JoinHandle<()>>,
}

impl Notifier {
    /// `lock` lo conserva la ventana que avisa: con varias abiertas, cada aviso sale una vez.
    pub fn spawn(lock: PathBuf) -> Option<Self> {
        let (alerts, received) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("alerts".into())
            .spawn(move || run(&received, &lock));
        match thread {
            Ok(thread) => Some(Self {
                alerts: Some(alerts),
                thread: Some(thread),
            }),
            Err(error) => {
                warn!("no habrá notificaciones: {error}");
                None
            }
        }
    }

    pub fn show(&self, alert: Alert) {
        if let Some(alerts) = &self.alerts {
            // Si el hilo terminó, el aviso ya se ve en la propia aplicación.
            let _ = alerts.send(alert);
        }
    }
}

impl Drop for Notifier {
    fn drop(&mut self) {
        // Sin remitente, el hilo termina y quita el icono.
        self.alerts = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(alerts: &Receiver<Alert>, path: &Path) {
    let mut lock = None;
    let mut tray = imp::Tray::default();
    for alert in alerts {
        // La otra ventana pudo cerrarse desde el último aviso.
        lock = lock.or_else(|| acquire(path));
        if lock.is_none() {
            continue;
        }
        if let Err(error) = tray.show(&alert) {
            warn!("no se pudo mostrar la notificación: {error}");
        }
    }
}

fn acquire(path: &Path) -> Option<File> {
    let file = File::create(path)
        .inspect_err(|error| warn!("no se pudo abrir {}: {error}", path.display()))
        .ok()?;
    file.try_lock().is_ok().then_some(file)
}

#[cfg(not(windows))]
mod imp {
    use super::Alert;

    #[derive(Default)]
    pub struct Tray {}

    impl Tray {
        pub fn show(&mut self, _alert: &Alert) -> Result<(), String> {
            Err("solo disponible en Windows".into())
        }
    }
}

#[cfg(windows)]
mod win32;
#[cfg(windows)]
use win32 as imp;
