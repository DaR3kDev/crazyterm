//! Cantidades en texto: tamaños, velocidades, porcentajes y duraciones.

pub fn percent(part: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (part as f64 / total as f64 * 100.0) as f32
    }
}

pub fn format_bytes(bytes: f64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    let mut value = bytes / 1024.0;
    let mut unit = 0;
    // 1023.95 se redondearía a "1024.0".
    while value >= 1023.95 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

pub fn format_rate(bytes_per_second: f64) -> String {
    if bytes_per_second < 1.0 {
        "0".into()
    } else {
        format!("{}/s", format_bytes(bytes_per_second))
    }
}

pub fn format_duration(seconds: u64) -> String {
    let (days, hours) = (seconds / 86_400, seconds / 3600 % 24);
    let (minutes, seconds) = (seconds / 60 % 60, seconds % 60);
    if days > 0 {
        format!("{days}d {hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn formats_values() {
        assert_eq!(format_bytes(0.0), "0.0 KB");
        assert_eq!(format_bytes(1024.0 * 1024.0 - 1.0), "1.0 MB");
        assert_eq!(format_bytes(1.5 * 1024f64.powi(3)), "1.5 GB");
        assert_eq!(format_rate(0.0), "0");
        assert_eq!(format_duration(90_061), "1d 01:01:01");
        assert_eq!(format_duration(59), "00:00:59");
    }
}
