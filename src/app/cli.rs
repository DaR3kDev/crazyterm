use clap::Parser;

use crate::settings::config::{get_config_dir, get_data_dir};

#[derive(Parser, Debug)]
#[command(author, version = version(), about)]
pub struct Cli {
    /// Tick rate, i.e. number of ticks per second
    #[arg(short, long, value_name = "FLOAT", default_value_t = 10.0)]
    pub tick_rate: f64,

    /// Frame rate, i.e. number of frames per second
    #[arg(short, long, value_name = "FLOAT", default_value_t = 20.0)]
    pub frame_rate: f64,

    /// Milliseconds between two readings of the system
    #[arg(short, long, value_name = "MS", default_value_t = 1000,
        value_parser = clap::value_parser!(u64).range(250..=60_000))]
    pub refresh_ms: u64,

    /// Do not capture the mouse, so the terminal selects text as usual
    #[arg(long)]
    pub no_mouse: bool,

    /// Show the tick and frame rates
    #[arg(long)]
    pub fps: bool,
}

const VERSION_MESSAGE: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    "-",
    env!("VERGEN_GIT_DESCRIBE"),
    " (",
    env!("VERGEN_BUILD_DATE"),
    ")"
);

pub fn version() -> String {
    let author = clap::crate_authors!();

    // let current_exe_path = PathBuf::from(clap::crate_name!()).display().to_string();
    let config_dir_path = get_config_dir().display().to_string();
    let data_dir_path = get_data_dir().display().to_string();

    format!(
        "\
{VERSION_MESSAGE}

Authors: {author}

Config directory: {config_dir_path}
Data directory: {data_dir_path}"
    )
}
