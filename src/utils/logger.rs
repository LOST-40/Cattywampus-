use anyhow::Result;
use env_logger::Builder;
use log::LevelFilter;

pub fn init() -> Result<()> {
    Builder::new().filter(None, LevelFilter::Info).init();
    Ok(())
}
