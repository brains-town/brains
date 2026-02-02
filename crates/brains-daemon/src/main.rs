//! Brains Daemon - gRPC server for memory operations

use anyhow::Context;
use brains_plugin_sqlite::SqliteStorage;
use std::path::PathBuf;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter("brainsd=info")
        .init();

    let home = std::env::var("BRAINS_HOME")
        .map(PathBuf::from)
        .or_else(|_| {
            dirs::home_dir()
                .map(|path| path.join(".brains"))
                .ok_or_else(|| anyhow::anyhow!("home directory not found"))
        })?;

    std::fs::create_dir_all(&home)?;
    std::fs::create_dir_all(home.join("sockets"))?;

    let db_path = home.join("brains.db");
    let storage = SqliteStorage::new(&db_path)?;
    storage.init()?;

    tracing::info!("brainsd started with db at {:?}", db_path);

    // gRPC server will be added in phase-3

    Ok(())
}
