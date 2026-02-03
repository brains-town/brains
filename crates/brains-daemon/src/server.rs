//! Daemon server helpers (unix socket + shutdown).

use crate::proto::brains_service_server::BrainsServiceServer;
use crate::service::BrainsServiceImpl;
use anyhow::Context;
use brains_core::storage::{edge_from_record, edge_to_record};
use brains_core::EdgeDecay;
use brains_plugin_fts::FtsIndex;
use brains_plugin_graph::SqliteGraphIndex;
use brains_plugin_sqlite::SqliteStorage;
use chrono::Utc;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::net::UnixListener;
use tokio::time::{Duration, interval};
use tokio_stream::wrappers::UnixListenerStream;
use tonic::transport::Server;

/// Resolve the daemon home directory.
///
/// # Errors
/// Returns an error if the home directory cannot be determined.
pub fn resolve_home() -> anyhow::Result<PathBuf> {
    std::env::var("BRAINS_HOME").map(PathBuf::from).or_else(|_| {
        dirs::home_dir()
            .map(|path| path.join(".brains"))
            .ok_or_else(|| anyhow::anyhow!("home directory not found"))
    })
}

/// Default socket path for the daemon.
#[must_use]
pub fn socket_path(home: &Path) -> PathBuf {
    home.join("sockets").join("brainsd.sock")
}

/// Run the daemon with a sqlite-backed storage.
///
/// # Errors
/// Returns an error if storage initialization or socket serving fails.
pub async fn run_daemon(home: PathBuf) -> anyhow::Result<()> {
    std::fs::create_dir_all(&home)?;
    std::fs::create_dir_all(home.join("sockets"))?;

    let db_path = home.join("brains.db");
    let storage = Arc::new(SqliteStorage::new(&db_path)?);
    storage.init()?;
    let fts = Arc::new(FtsIndex::new(&db_path)?);
    let graph = Arc::new(SqliteGraphIndex::new(&db_path)?);
    spawn_edge_decay_task(Arc::clone(&storage));

    tracing::info!("brainsd started with db at {:?}", db_path);

    let service = BrainsServiceServer::new(BrainsServiceImpl::new(storage, fts, graph));
    let socket_path = socket_path(&home);
    serve_unix_socket(socket_path, service).await
}

fn spawn_edge_decay_task(storage: Arc<SqliteStorage>) {
    tokio::spawn(async move {
        let mut ticker = interval(Duration::from_secs(6 * 60 * 60));
        loop {
            ticker.tick().await;
            if let Err(error) = decay_edges(&storage).await {
                tracing::error!("edge decay failed: {error}");
            }
        }
    });
}

async fn decay_edges(storage: &SqliteStorage) -> anyhow::Result<()> {
    let decay = EdgeDecay::default();
    let now = Utc::now();
    let mut offset = 0usize;
    let page_size = 200usize;

    loop {
        let edges = storage.list_edges(page_size, offset).await?;
        if edges.is_empty() {
            break;
        }

        for edge_record in edges {
            let mut edge = edge_from_record(edge_record)?;
            let before = edge.strength;
            decay.apply(&mut edge, now);
            if (edge.strength - before).abs() > f64::EPSILON {
                storage.update_edge(&edge_to_record(&edge)?).await?;
            }
        }

        offset = offset.saturating_add(page_size);
    }

    Ok(())
}

/// Serve the gRPC service over a unix socket with graceful shutdown.
///
/// # Errors
/// Returns an error if the socket cannot be created or the server fails.
pub async fn serve_unix_socket(
    socket_path: impl AsRef<Path>,
    service: BrainsServiceServer<BrainsServiceImpl>,
) -> anyhow::Result<()> {
    serve_unix_socket_with_shutdown(socket_path, service, shutdown_signal()).await
}

/// Serve the gRPC service over a unix socket with a custom shutdown future.
///
/// # Errors
/// Returns an error if the socket cannot be created or the server fails.
pub async fn serve_unix_socket_with_shutdown(
    socket_path: impl AsRef<Path>,
    service: BrainsServiceServer<BrainsServiceImpl>,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    let socket_path = socket_path.as_ref();

    if socket_path.exists() {
        std::fs::remove_file(socket_path)
            .with_context(|| format!("remove existing socket at {}", socket_path.display()))?;
    }

    if let Some(parent) = socket_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("create socket directory at {}", parent.display()))?;
    }

    let listener = UnixListener::bind(socket_path)
        .with_context(|| format!("bind unix socket at {}", socket_path.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600))?;
    }

    tracing::info!("Listening on unix socket: {}", socket_path.display());

    let stream = UnixListenerStream::new(listener);
    Server::builder().add_service(service).serve_with_incoming_shutdown(stream, shutdown).await?;

    if socket_path.exists() {
        std::fs::remove_file(socket_path)?;
    }

    Ok(())
}

/// Wait for a shutdown signal (Ctrl+C or SIGTERM).
pub async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!("Failed to install Ctrl+C handler: {error}");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!("Failed to install terminate signal handler: {error}");
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }

    tracing::info!("Shutdown signal received");
}
