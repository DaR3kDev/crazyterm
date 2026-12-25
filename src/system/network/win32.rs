//! La parte que habla con Windows.

use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    ptr,
    sync::Once,
    time::Instant,
};

use windows::Win32::{
    Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR},
    NetworkManagement::IpHelper::{
        GetExtendedTcpTable, GetExtendedUdpTable, GetPerTcp6ConnectionEStats,
        GetPerTcpConnectionEStats, MIB_TCP_STATE_ESTAB, MIB_TCP_STATE_LISTEN,
        MIB_TCP_STATE_SYN_SENT, MIB_TCP6ROW, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_LH,
        MIB_TCPROW_OWNER_PID, MIB_UDP6ROW_OWNER_PID, MIB_UDPROW_OWNER_PID,
        SetPerTcp6ConnectionEStats, SetPerTcpConnectionEStats, TCP_ESTATS_DATA_ROD_v0,
        TCP_TABLE_OWNER_PID_ALL, TcpConnectionEstatsData, UDP_TABLE_OWNER_PID,
    },
    Networking::WinSock::{
        AF_INET, AF_INET6, GetNameInfoW, NI_NAMEREQD, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6, WSADATA,
        WSAStartup, socklen_t,
    },
};

use super::{Connection, Connections, Protocol, Scope, scope};

/// Fila tal como la entrega Windows, que hace falta para pedir sus contadores.
enum Row {
    V4(MIB_TCPROW_OWNER_PID),
    V6(MIB_TCP6ROW_OWNER_PID),
}

struct Counter {
    at: Instant,
    down: u64,
    up: u64,
}

/// Lee las conexiones y recuerda sus contadores para calcular la velocidad.
#[derive(Default)]
pub struct Meter {
    counters: HashMap<(SocketAddr, SocketAddr), Counter>,
    /// `false` en cuanto Windows niega el permiso, para no insistir en cada lectura.
    denied: bool,
}

impl Meter {
    /// `name` da el nombre del programa que tiene ese PID.
    pub fn read(&mut self, name: impl Fn(u32) -> Option<String>) -> Connections {
        let app = |pid: u32| name(pid).unwrap_or_else(|| format!("PID {pid}"));
        let mut all = Vec::new();
        let mut counters = HashMap::new();
        for row in tcp_rows() {
            let (state, pid, local, remote) = parts(&row);
            let remote = match state {
                state if state == MIB_TCP_STATE_LISTEN.0 as u32 => None,
                state
                    if state == MIB_TCP_STATE_ESTAB.0 as u32
                        || state == MIB_TCP_STATE_SYN_SENT.0 as u32 =>
                {
                    Some(remote)
                }
                // Las demás ya se están cerrando.
                _ => continue,
            };
            let mut rates = None;
            if let Some(remote) = remote
                && state == MIB_TCP_STATE_ESTAB.0 as u32
                && scope(remote.ip()) != Scope::Own
                && !self.denied
            {
                let key = (local, remote);
                let last = self.counters.remove(&key);
                if last.is_none() && !enable(&row) {
                    self.denied = true;
                } else if let Some((down, up)) = read_counters(&row) {
                    let now = Counter {
                        at: Instant::now(),
                        down,
                        up,
                    };
                    rates = Some(last.map_or((0.0, 0.0), |last| speed(&last, &now)));
                    counters.insert(key, now);
                }
            }
            all.push(Connection {
                app: app(pid),
                protocol: Protocol::Tcp,
                local,
                remote,
                down: rates.map(|(down, _)| down),
                up: rates.map(|(_, up)| up),
            });
        }
        for (pid, local) in udp_rows() {
            all.push(Connection {
                app: app(pid),
                protocol: Protocol::Udp,
                local,
                remote: None,
                down: None,
                up: None,
            });
        }
        self.counters = counters;
        Connections {
            all,
            measured: !self.denied,
        }
    }
}

fn speed(last: &Counter, now: &Counter) -> (f64, f64) {
    let seconds = (now.at - last.at).as_secs_f64().max(0.001);
    let rate = |now: u64, last: u64| now.saturating_sub(last) as f64 / seconds;
    (rate(now.down, last.down), rate(now.up, last.up))
}

/// Pide una tabla, que empieza por su número de filas. `fetch` recibe el destino y su tamaño.
fn table<T: Copy>(fetch: impl Fn(Option<*mut core::ffi::c_void>, &mut u32) -> u32) -> Vec<T> {
    let mut size = 0;
    let mut buffer: Vec<u32> = Vec::new();
    // Entre las dos llamadas puede aparecer otra conexión y dejar corto el tamaño.
    for _ in 0..5 {
        let target = (!buffer.is_empty()).then(|| buffer.as_mut_ptr().cast());
        let result = fetch(target, &mut size);
        if result == ERROR_INSUFFICIENT_BUFFER.0 {
            size += 4096;
            buffer = vec![0; (size as usize).div_ceil(4)];
            continue;
        }
        if result != NO_ERROR.0 || buffer.is_empty() {
            return Vec::new();
        }
        let fits = (buffer.len() * 4 - 4) / size_of::<T>();
        let count = (buffer[0] as usize).min(fits);
        // SAFETY: las filas van justo detrás del número, y `count` no pasa de las que caben.
        return (0..count)
            .map(|index| unsafe {
                ptr::read_unaligned(buffer.as_ptr().add(1).cast::<T>().add(index))
            })
            .collect();
    }
    Vec::new()
}

fn tcp_table<T: Copy>(family: u16) -> Vec<T> {
    table(|target, size| {
        // SAFETY: `target` tiene `size` bytes, o es nulo para preguntar cuántos hacen falta.
        unsafe {
            GetExtendedTcpTable(
                target,
                size,
                false,
                family.into(),
                TCP_TABLE_OWNER_PID_ALL,
                0,
            )
        }
    })
}

fn tcp_rows() -> impl Iterator<Item = Row> {
    let v4 = tcp_table(AF_INET.0).into_iter().map(Row::V4);
    v4.chain(tcp_table(AF_INET6.0).into_iter().map(Row::V6))
}

fn udp_rows() -> Vec<(u32, SocketAddr)> {
    fn read<T: Copy>(family: u16) -> Vec<T> {
        table(|target, size| {
            // SAFETY: igual que en `tcp_table`.
            unsafe {
                GetExtendedUdpTable(target, size, false, family.into(), UDP_TABLE_OWNER_PID, 0)
            }
        })
    }
    let v4 = read::<MIB_UDPROW_OWNER_PID>(AF_INET.0).into_iter();
    let v4 = v4.map(|row| (row.dwOwningPid, address4(row.dwLocalAddr, row.dwLocalPort)));
    let v6 = read::<MIB_UDP6ROW_OWNER_PID>(AF_INET6.0).into_iter();
    let v6 = v6.map(|row| (row.dwOwningPid, address6(row.ucLocalAddr, row.dwLocalPort)));
    v4.chain(v6).collect()
}

/// Las direcciones y los puertos vienen en el orden de bytes de la red.
fn address4(address: u32, port: u32) -> SocketAddr {
    let address = Ipv4Addr::from(address.to_ne_bytes());
    SocketAddr::new(address.into(), u16::from_be(port as u16))
}

fn address6(address: [u8; 16], port: u32) -> SocketAddr {
    let address = IpAddr::from(Ipv6Addr::from(address)).to_canonical();
    SocketAddr::new(address, u16::from_be(port as u16))
}

fn parts(row: &Row) -> (u32, u32, SocketAddr, SocketAddr) {
    match row {
        Row::V4(row) => (
            row.dwState,
            row.dwOwningPid,
            address4(row.dwLocalAddr, row.dwLocalPort),
            address4(row.dwRemoteAddr, row.dwRemotePort),
        ),
        Row::V6(row) => (
            row.dwState,
            row.dwOwningPid,
            address6(row.ucLocalAddr, row.dwLocalPort),
            address6(row.ucRemoteAddr, row.dwRemotePort),
        ),
    }
}

fn row4(row: &MIB_TCPROW_OWNER_PID) -> MIB_TCPROW_LH {
    let mut plain = MIB_TCPROW_LH {
        dwLocalAddr: row.dwLocalAddr,
        dwLocalPort: row.dwLocalPort,
        dwRemoteAddr: row.dwRemoteAddr,
        dwRemotePort: row.dwRemotePort,
        ..Default::default()
    };
    plain.Anonymous.dwState = row.dwState;
    plain
}

fn row6(row: &MIB_TCP6ROW_OWNER_PID) -> MIB_TCP6ROW {
    let mut plain = MIB_TCP6ROW {
        dwLocalScopeId: row.dwLocalScopeId,
        dwLocalPort: row.dwLocalPort,
        dwRemoteScopeId: row.dwRemoteScopeId,
        dwRemotePort: row.dwRemotePort,
        ..Default::default()
    };
    plain.State.0 = row.dwState as i32;
    plain.LocalAddr.u.Byte = row.ucLocalAddr;
    plain.RemoteAddr.u.Byte = row.ucRemoteAddr;
    plain
}

/// Pide a Windows que cuente los datos de una conexión. Devuelve `false` si falta permiso.
fn enable(row: &Row) -> bool {
    const ACCESS_DENIED: u32 = 5;
    let on = [1];
    // SAFETY: las filas viven durante la llamada y `on` es el booleano que espera.
    let result = unsafe {
        match row {
            Row::V4(row) => {
                SetPerTcpConnectionEStats(&row4(row), TcpConnectionEstatsData, &on, 0, 0)
            }
            Row::V6(row) => {
                SetPerTcp6ConnectionEStats(&row6(row), TcpConnectionEstatsData, &on, 0, 0)
            }
        }
    };
    // Cualquier otro error es de esa conexión, que pudo cerrarse mientras tanto.
    result != ACCESS_DENIED
}

/// Bytes recibidos y enviados desde que se empezó a contar.
fn read_counters(row: &Row) -> Option<(u64, u64)> {
    let mut bytes = [0; size_of::<TCP_ESTATS_DATA_ROD_v0>()];
    let data = Some(&mut bytes[..]);
    // SAFETY: las filas viven durante la llamada y `bytes` mide lo que la estructura.
    let result = unsafe {
        match row {
            Row::V4(row) => GetPerTcpConnectionEStats(
                &row4(row),
                TcpConnectionEstatsData,
                None,
                0,
                None,
                0,
                data,
                0,
            ),
            Row::V6(row) => GetPerTcp6ConnectionEStats(
                &row6(row),
                TcpConnectionEstatsData,
                None,
                0,
                None,
                0,
                data,
                0,
            ),
        }
    };
    if result != NO_ERROR.0 {
        return None;
    }
    // SAFETY: la estructura solo tiene números, y cualquier contenido es válido.
    let data: TCP_ESTATS_DATA_ROD_v0 = unsafe { ptr::read_unaligned(bytes.as_ptr().cast()) };
    Some((data.DataBytesIn, data.DataBytesOut))
}

pub fn host_name(address: IpAddr) -> Option<String> {
    static START: Once = Once::new();
    START.call_once(|| {
        let mut data = WSADATA::default();
        // SAFETY: `data` vive durante la llamada; 0x202 es la versión 2.2.
        unsafe { WSAStartup(0x202, &raw mut data) };
    });
    let mut name = [0; 256];
    // SAFETY: cada dirección vive durante la llamada y se indica su tamaño.
    let result = unsafe {
        match address {
            IpAddr::V4(address) => {
                let mut socket = SOCKADDR_IN {
                    sin_family: AF_INET,
                    ..Default::default()
                };
                socket.sin_addr.S_un.S_addr = u32::from_ne_bytes(address.octets());
                let size = socklen_t(size_of::<SOCKADDR_IN>() as i32);
                let socket = (&raw const socket).cast::<SOCKADDR>();
                GetNameInfoW(socket, size, Some(&mut name), None, NI_NAMEREQD as i32)
            }
            IpAddr::V6(address) => {
                let mut socket = SOCKADDR_IN6 {
                    sin6_family: AF_INET6,
                    ..Default::default()
                };
                socket.sin6_addr.u.Byte = address.octets();
                let size = socklen_t(size_of::<SOCKADDR_IN6>() as i32);
                let socket = (&raw const socket).cast::<SOCKADDR>();
                GetNameInfoW(socket, size, Some(&mut name), None, NI_NAMEREQD as i32)
            }
        }
    };
    let end = name.iter().position(|unit| *unit == 0)?;
    (result == 0 && end > 0).then(|| String::from_utf16_lossy(&name[..end]))
}

#[cfg(test)]
mod tests {
    use std::net::{TcpListener, TcpStream};

    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn finds_its_own_connections() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let open = listener.local_addr().unwrap();
        let client = TcpStream::connect(open).unwrap();
        let me = std::process::id();
        let name = |pid| (pid == me).then(|| "yo".to_owned());
        let mut found = Meter::default().read(name).all;
        found.retain(|connection| connection.app == "yo");

        let waiting = found.iter().find(|c| c.local == open && c.remote.is_none());
        assert_eq!(waiting.unwrap().protocol, Protocol::Tcp);
        let connected = found.iter().find(|c| c.remote == Some(open));
        assert_eq!(connected.unwrap().local, client.local_addr().unwrap());
    }

    #[test]
    fn speed_survives_a_restarted_counter() {
        let at = Instant::now();
        let counter = |seconds, down, up| Counter {
            at: at + std::time::Duration::from_secs(seconds),
            down,
            up,
        };
        assert_eq!(speed(&counter(0, 0, 50), &counter(2, 100, 10)), (50.0, 0.0));
    }
}
