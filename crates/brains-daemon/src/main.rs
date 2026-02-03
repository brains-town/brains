//! Brains Daemon - gRPC server for memory operations.

use brains_daemon::server::{resolve_home, run_daemon};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().with_env_filter("brainsd=info").init();
    let home = resolve_home()?;
    run_daemon(home).await
}
