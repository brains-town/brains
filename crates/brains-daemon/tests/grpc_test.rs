use brains_daemon::proto::{
    brains_service_client::BrainsServiceClient,
    brains_service_server::BrainsServiceServer,
    AddNoteRequest,
    GetNoteRequest,
    SearchCuesRequest,
};
use brains_daemon::service::BrainsServiceImpl;
use brains_plugin_sqlite::SqliteStorage;
use std::collections::HashMap;
use std::sync::Arc;
use tempfile::TempDir;
use tokio::sync::oneshot;
use tokio::net::TcpListener;
use tokio::time::{sleep, Duration};
use tonic::transport::{Channel, Endpoint};
use tokio_stream::wrappers::TcpListenerStream;

struct TestServer {
    client: BrainsServiceClient<Channel>,
    shutdown: oneshot::Sender<()>,
    handle: tokio::task::JoinHandle<anyhow::Result<()>>,
    _tempdir: TempDir,
}

#[tokio::test]
async fn test_add_get_note() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var("BRAINS_RUN_GRPC_TESTS").is_err() {
        eprintln!("skipping grpc test (set BRAINS_RUN_GRPC_TESTS=1 to enable)");
        return Ok(());
    }

    let mut server = start_test_server().await?;

    let response = server
        .client
        .add_note(AddNoteRequest {
            content: "Test content".to_string(),
            summary: None,
            context_id: "test".to_string(),
            cue_texts: vec!["auth".to_string()],
            metadata: HashMap::new(),
            evidence: Vec::new(),
        })
        .await?;

    let note = response.into_inner();
    let note_id = note
        .id
        .as_ref()
        .expect("note id should be set")
        .value
        .clone();

    let fetched = server
        .client
        .get_note(GetNoteRequest { id: note_id.clone() })
        .await?
        .into_inner();

    assert_eq!(fetched.content, "Test content");

    let cues = server
        .client
        .search_cues(SearchCuesRequest {
            query: "au".to_string(),
            limit: 10,
        })
        .await?
        .into_inner()
        .cues;

    assert!(cues.iter().any(|cue| cue.text == "auth"));

    let _ = server.shutdown.send(());
    let _ = server.handle.await;

    Ok(())
}

async fn start_test_server() -> Result<TestServer, Box<dyn std::error::Error>> {
    let tempdir = tempfile::Builder::new()
        .prefix("brainsd-")
        .tempdir_in(std::env::current_dir()?)?;

    let storage = Arc::new(SqliteStorage::in_memory()?);
    storage.init()?;

    let service = BrainsServiceServer::new(BrainsServiceImpl::new(storage));
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;

    let handle = tokio::spawn(async move {
        let shutdown = async {
            let _ = shutdown_rx.await;
        };
        tonic::transport::Server::builder()
            .add_service(service)
            .serve_with_incoming_shutdown(TcpListenerStream::new(listener), shutdown)
            .await
            .map_err(|error| anyhow::anyhow!(error))
    });

    let (client, handle) = connect_http(addr, handle).await?;

    Ok(TestServer {
        client,
        shutdown: shutdown_tx,
        handle,
        _tempdir: tempdir,
    })
}

async fn connect_http(
    addr: std::net::SocketAddr,
    handle: tokio::task::JoinHandle<anyhow::Result<()>>,
) -> Result<
    (
        BrainsServiceClient<Channel>,
        tokio::task::JoinHandle<anyhow::Result<()>>,
    ),
    Box<dyn std::error::Error>,
> {
    let endpoint = Endpoint::try_from(format!("http://{addr}"))?;
    for _ in 0..100 {
        if addr.port() == 0 {
            return Err("server address missing port".into());
        }
        if let Ok(channel) = endpoint.connect().await {
            return Ok((BrainsServiceClient::new(channel), handle));
        }
        if handle.is_finished() {
            let result = handle.await?;
            return Err(format!("server exited early: {result:?}").into());
        }
        sleep(Duration::from_millis(50)).await;
    }

    Err("server did not accept connections in time".into())
}
