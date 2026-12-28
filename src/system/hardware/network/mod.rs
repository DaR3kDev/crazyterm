//! Qué programas usan la red: sus conexiones, los puertos que abren y, con permiso de
//! administrador, cuánto envían y reciben.

use std::net::{IpAddr, SocketAddr};

#[cfg(windows)]
pub use win32::Meter;

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Protocol {
    Tcp,
    Udp,
}

impl Protocol {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tcp => "TCP",
            Self::Udp => "UDP",
        }
    }
}

/// Una conexión con otro equipo o, sin `remote`, un puerto que espera que alguien se conecte.
#[derive(Debug, Clone, PartialEq)]
pub struct Connection {
    pub app: String,
    pub protocol: Protocol,
    pub local: SocketAddr,
    pub remote: Option<SocketAddr>,
    /// Bytes por segundo. `None` si Windows no lo mide.
    pub down: Option<f64>,
    pub up: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Connections {
    pub all: Vec<Connection>,
    /// Si Windows deja medir el tráfico: hace falta ser administrador.
    pub measured: bool,
}

/// Con quién se habla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// El propio equipo.
    Own,
    /// La red de casa o de la oficina.
    Local,
    Internet,
}

pub fn scope(address: IpAddr) -> Scope {
    let local = match address {
        _ if address.is_loopback() => return Scope::Own,
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            // 100.64/10 la usan las operadoras y las VPN.
            v4.is_private() || v4.is_link_local() || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(v6) => v6.is_unique_local() || v6.is_unicast_link_local(),
    };
    if local { Scope::Local } else { Scope::Internet }
}

/// Para qué se suele usar un puerto conocido.
pub fn service(port: u16) -> Option<&'static str> {
    Some(match port {
        22 => "SSH",
        25 | 465 | 587 => "envío de correo",
        53 => "nombres (DNS)",
        67 | 68 | 546 => "dirección automática (DHCP)",
        80 => "web sin cifrar",
        123 => "hora",
        135 => "servicios de Windows (RPC)",
        137..=139 | 445 => "archivos compartidos",
        443 => "web",
        500 | 4500 => "VPN",
        993 | 995 => "correo",
        1433 => "SQL Server",
        1900 | 3702 | 5355 => "buscar dispositivos",
        3306 => "MySQL",
        3389 => "Escritorio remoto",
        5040 => "servicio de Windows",
        5228 => "notificaciones de Google",
        5353 => "buscar dispositivos",
        5432 => "PostgreSQL",
        6379 => "Redis",
        7680 => "compartir actualizaciones",
        27017 => "MongoDB",
        _ => return None,
    })
}

#[cfg(not(windows))]
#[derive(Default)]
pub struct Meter {}

#[cfg(not(windows))]
impl Meter {
    pub fn read(&mut self, _name: impl Fn(u32) -> Option<String>) -> Connections {
        Connections::default()
    }
}

/// Pregunta al servidor DNS cómo se llama esa dirección. Puede tardar varios segundos.
#[cfg(not(windows))]
pub fn host_name(_address: IpAddr) -> Option<String> {
    None
}

#[cfg(windows)]
pub use win32::host_name;

#[cfg(windows)]
mod win32;

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn tells_home_from_internet() {
        for (address, expected) in [
            ("127.0.0.1", Scope::Own),
            ("::1", Scope::Own),
            ("192.168.1.20", Scope::Local),
            ("172.31.0.1", Scope::Local),
            ("100.100.1.1", Scope::Local),
            ("fe80::1", Scope::Local),
            ("fd00::1", Scope::Local),
            ("172.32.0.1", Scope::Internet),
            ("8.8.8.8", Scope::Internet),
            ("2606:4700::1111", Scope::Internet),
        ] {
            assert_eq!(scope(address.parse().unwrap()), expected, "{address}");
        }
    }
}
