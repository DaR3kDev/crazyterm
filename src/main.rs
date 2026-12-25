use clap::Parser;

use crate::app::{App, cli::Cli};

mod activity;
mod app;
mod format;
mod settings;
mod system;
mod ui;

#[tokio::main]
async fn main() -> color_eyre::Result<()> {
    crate::app::errors::init()?;
    crate::app::logging::init()?;

    let args = Cli::parse();
    let mut app = App::new(&args)?;
    app.run().await?;
    Ok(())
}
