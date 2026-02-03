//! Daemon server helpers (unix socket + shutdown).

use crate::proto::brains_service_server::BrainsServiceServer;
use crate::service::BrainsServiceImpl;
use anyhow::Context;
use brains_core::storage::{
    edge_from_record, edge_to_record, evidence_from_record, evidence_to_record, note_from_record,
    note_to_record,
};
use brains_core::{
    ConfidenceDecay, ConfidencePolicy, EdgeDecay, EvidenceKind, FileEvidenceResolver,
    UrlEvidenceResolver, confidence_from_evidence, decay_confidence,
};
use brains_plugin_fts::FtsIndex;
use brains_plugin_git::GitEvidenceResolver;
use brains_plugin_graph::SqliteGraphIndex;
use brains_plugin_sqlite::SqliteStorage;
use brains_plugin_traits::EvidenceResolver;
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
    let graph = SqliteGraphIndex::new(&db_path)?;
    spawn_edge_decay_task(Arc::clone(&storage));
    spawn_evidence_validation_task(Arc::clone(&storage));
    spawn_confidence_decay_task(Arc::clone(&storage));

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

fn spawn_evidence_validation_task(storage: Arc<SqliteStorage>) {
    tokio::spawn(async move {
        let mut ticker = interval(Duration::from_secs(60 * 60));
        loop {
            ticker.tick().await;
            if let Err(error) = validate_evidence(&storage).await {
                tracing::error!("evidence validation failed: {error}");
            }
        }
    });
}

async fn validate_evidence(storage: &SqliteStorage) -> anyhow::Result<()> {
    let git_resolver = GitEvidenceResolver::new(default_git_repo_path());
    let file_resolver = FileEvidenceResolver;
    let url_resolver = UrlEvidenceResolver::default();

    let mut offset = 0usize;
    let page_size = 200usize;

    loop {
        let records = storage.list_evidence(page_size, offset).await?;
        if records.is_empty() {
            break;
        }

        for record in records {
            let mut evidence = evidence_from_record(record)?;
            let validation = match evidence.kind {
                EvidenceKind::GitCommit { .. } => git_resolver.validate(&evidence.reference).await,
                EvidenceKind::File { .. } => file_resolver.validate(&evidence.reference).await,
                EvidenceKind::Url { .. } => url_resolver.validate(&evidence.reference).await,
                _ => continue,
            };

            match validation {
                Ok(result) => {
                    if result.valid {
                        evidence.mark_validated(result.content_hash);
                    } else {
                        evidence.content_hash = result.content_hash;
                        evidence.record_failure();
                    }
                }
                Err(error) => {
                    tracing::warn!("evidence validation error: {error}");
                    evidence.record_failure();
                }
            }

            storage.update_evidence(&evidence_to_record(&evidence)?).await?;
        }

        offset = offset.saturating_add(page_size);
    }

    Ok(())
}

fn default_git_repo_path() -> Option<PathBuf> {
    std::env::var("BRAINS_GIT_REPO").ok().map(PathBuf::from)
}

fn spawn_confidence_decay_task(storage: Arc<SqliteStorage>) {
    tokio::spawn(async move {
        let mut ticker = interval(Duration::from_secs(12 * 60 * 60));
        loop {
            ticker.tick().await;
            if let Err(error) = decay_confidence_for_notes(&storage).await {
                tracing::error!("confidence decay failed: {error}");
            }
        }
    });
}

async fn decay_confidence_for_notes(storage: &SqliteStorage) -> anyhow::Result<()> {
    let policy = ConfidencePolicy::default();
    let decay = ConfidenceDecay::default();
    let now = Utc::now();
    let mut offset = 0usize;
    let page_size = 200usize;

    loop {
        let notes = storage.list_notes(page_size, offset).await?;
        if notes.is_empty() {
            break;
        }

        for record in notes {
            let mut note = note_from_record(record)?;
            let evidence_records = storage.list_evidence_for_note(note.id.as_str()).await?;
            let mut evidence = Vec::with_capacity(evidence_records.len());
            for record in evidence_records {
                evidence.push(evidence_from_record(record)?);
            }

            let scored = confidence_from_evidence(&note, &evidence, policy);
            let decayed = decay_confidence(scored, note.last_accessed, now, decay);
            if (decayed - note.confidence).abs() > f64::EPSILON {
                note.confidence = decayed;
                note.updated_at = now;
                storage.update_note(&note_to_record(&note)?).await?;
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
