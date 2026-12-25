//! La parte que habla con Windows.

use windows::{
    Wdk::Graphics::Direct3D::*,
    Win32::{
        Foundation::{CloseHandle, HANDLE, LUID},
        System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION},
    },
};

use super::{GpuInfo, Reading, Sensors};

const RENDERS: u32 = 1;
/// Dibuja con el procesador, como "Microsoft Basic Render Driver".
const SOFTWARE: u32 = 1 << 2;

pub fn read() -> Vec<Reading> {
    // Más que suficiente: si hubiera más adaptadores, Windows devuelve un error.
    let mut adapters = [D3DKMT_ADAPTERINFO::default(); 32];
    let mut list = D3DKMT_ENUMADAPTERS2 {
        NumAdapters: adapters.len() as u32,
        pAdapters: adapters.as_mut_ptr(),
    };
    // SAFETY: `list` apunta a `adapters`, que tiene el tamaño indicado.
    if unsafe { D3DKMTEnumAdapters2(&raw mut list) }.is_err() {
        return Vec::new();
    }
    let count = (list.NumAdapters as usize).min(adapters.len());
    let mut found: Vec<Reading> = Vec::new();
    for adapter in &adapters[..count] {
        let reading = describe(adapter);
        let close = D3DKMT_CLOSEADAPTER {
            hAdapter: adapter.hAdapter,
        };
        // SAFETY: el identificador lo abrió la enumeración y se cierra una sola vez.
        let _ = unsafe { D3DKMTCloseAdapter(&raw const close) };
        found.extend(reading.filter(|new| found.iter().all(|old| old.info.id != new.info.id)));
    }
    found
}

fn describe(adapter: &D3DKMT_ADAPTERINFO) -> Option<Reading> {
    let mut flags = 0_u32;
    if !query(adapter.hAdapter, KMTQAITYPE_ADAPTERTYPE, &mut flags)
        || flags & RENDERS == 0
        || flags & SOFTWARE != 0
    {
        return None;
    }
    let mut names = D3DKMT_ADAPTERREGISTRYINFO {
        AdapterString: [0; 260],
        BiosString: [0; 260],
        DacType: [0; 260],
        ChipType: [0; 260],
    };
    if !query(adapter.hAdapter, KMTQAITYPE_ADAPTERREGISTRYINFO, &mut names) {
        return None;
    }
    let name = String::from_utf16_lossy(&names.AdapterString);
    let luid = adapter.AdapterLuid;
    let mut info = GpuInfo {
        id: u64::from(luid.HighPart as u32) << 32 | u64::from(luid.LowPart),
        name: name.split('\0').next().unwrap_or_default().trim().into(),
        ..GpuInfo::default()
    };

    let mut data = D3DKMT_ADAPTER_PERFDATA::default();
    if query(adapter.hAdapter, KMTQAITYPE_ADAPTERPERFDATA, &mut data) {
        // Llega en décimas de grado, y a 0 si la gráfica no tiene el sensor.
        let degrees = data.Temperature as f32 / 10.0;
        info.sensors = Sensors {
            temperature: (1.0..=150.0).contains(&degrees).then_some(degrees),
            fan_rpm: (1..=20_000).contains(&data.FanRPM).then_some(data.FanRPM),
        };
    }

    let mut sizes = D3DKMT_SEGMENTSIZEINFO::default();
    if query(adapter.hAdapter, KMTQAITYPE_GETSEGMENTSIZE, &mut sizes) {
        info.memory_total = sizes.DedicatedVideoMemorySize;
        info.shared_total = sizes.SharedSystemMemorySize;
    }

    let mut engines = Vec::new();
    let statistics = |luid, kind, index| statistics(luid, HANDLE::default(), kind, index);
    if let Some(result) = statistics(luid, D3DKMT_QUERYSTATISTICS_ADAPTER, 0) {
        // SAFETY: es el campo que corresponde a la consulta ADAPTER.
        let totals = unsafe { result.AdapterInformation };
        for segment in 0..totals.NbSegments {
            let Some(result) = statistics(luid, D3DKMT_QUERYSTATISTICS_SEGMENT, segment) else {
                continue;
            };
            // SAFETY: es el campo que corresponde a la consulta SEGMENT.
            let memory = unsafe { result.SegmentInformation };
            let used = if memory.Aperture == 0 {
                &mut info.memory_used
            } else {
                &mut info.shared_used
            };
            *used = used.saturating_add(memory.BytesResident);
        }
        engines = (0..totals.NodeCount)
            .map(|node| {
                statistics(luid, D3DKMT_QUERYSTATISTICS_NODE, node).map_or(0, |result| {
                    // SAFETY: es el campo que corresponde a la consulta NODE.
                    unsafe { result.NodeInformation.GlobalInformation.RunningTime }
                })
            })
            .collect();
    }
    Some(Reading { info, engines })
}

fn query<T>(adapter: u32, kind: KMTQUERYADAPTERINFOTYPE, data: &mut T) -> bool {
    let mut request = D3DKMT_QUERYADAPTERINFO {
        hAdapter: adapter,
        Type: kind,
        pPrivateDriverData: (&raw mut *data).cast(),
        PrivateDriverDataSize: size_of::<T>() as u32,
    };
    // SAFETY: `data` vive durante la llamada y es del tipo que corresponde a `kind`.
    unsafe { D3DKMTQueryAdapterInfo(&raw mut request) }.is_ok()
}

/// Tiempo que ha trabajado cada motor de cada gráfica para un proceso. Vacío si no usa ninguna o
/// Windows no deja verlo.
pub fn process_engines(pid: u32, gpus: &[(u64, usize)]) -> Vec<i64> {
    if gpus.is_empty() {
        return Vec::new();
    }
    // SAFETY: el identificador se cierra una sola vez, después del último uso.
    let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_INFORMATION, false, pid) }) else {
        return Vec::new();
    };
    let mut engines = Vec::new();
    for (id, count) in gpus {
        let luid = LUID {
            LowPart: *id as u32,
            HighPart: (id >> 32) as i32,
        };
        for node in 0..*count as u32 {
            let kind = D3DKMT_QUERYSTATISTICS_PROCESS_NODE;
            let result = statistics(luid, process, kind, node);
            engines.push(result.map_or(0, |result| {
                // SAFETY: es el campo que corresponde a la consulta PROCESS_NODE.
                unsafe { result.ProcessNodeInformation.RunningTime }
            }));
        }
    }
    // SAFETY: se abrió arriba.
    let _ = unsafe { CloseHandle(process) };
    if engines.iter().all(|time| *time == 0) {
        engines.clear();
    }
    engines
}

/// `index` es el motor o el segmento de memoria, según lo que se pregunte.
fn statistics(
    adapter: LUID,
    process: HANDLE,
    kind: D3DKMT_QUERYSTATISTICS_TYPE,
    index: u32,
) -> Option<D3DKMT_QUERYSTATISTICS_RESULT> {
    let mut request = D3DKMT_QUERYSTATISTICS {
        Type: kind,
        AdapterLuid: adapter,
        hProcess: process,
        ..Default::default()
    };
    // Motor y segmento ocupan el mismo sitio en la unión.
    request.Anonymous.QueryNode = D3DKMT_QUERYSTATISTICS_QUERY_NODE { NodeId: index };
    // SAFETY: `request` vive durante la llamada. Windows escribe en él la respuesta, así que el
    // puntero se obtiene como mutable aunque la función lo declare constante.
    let status = unsafe { D3DKMTQueryStatistics(&raw mut request) };
    status.is_ok().then_some(request.QueryResult)
}
