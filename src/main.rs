use std::error::Error;
use catalog::config::Config;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let conf = Config::build("config/config.local.toml")?;
    catalog::run(&conf).await?;
    Ok(())
}
