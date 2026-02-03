use brains_daemon::proto::{
    brains_service_client::BrainsServiceClient,
    brains_service_server::BrainsServiceServer,
    AddNoteRequest,
    GetNoteRequest,
    SearchCuesRequest,
};
use brains_daemon::server::serve_unix_socket_with_shutdown;
use brains_daemon::service::BrainsServiceImpl;
use brains_plugin_sqlite::SqliteStorage;
use hyper_util::rt::TokioIo;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use tempfile::TempDir;
use tokio::net::UnixStream;
use tokio::sync::oneshot;
use tokio::time::{sleep, Duration};
use tonic::transport::{Channel, Endpoint};
use tower::service_fn;

struct TestServer {
    client: BrainsServiceClient<Channel>,
    shutdown: oneshot::Sender<()>,
    handle: tokio::task::JoinHandle<anyhow::Result<()>>,
    _tempdir: TempDir,
}

#[tokio::test]
async fn test_add_get_note() -> Result<(), Box<dyn std::error::Error>> {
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
    let tempdir = TempDir::new()?;
    let socket_path = tempdir.path().join("brainsd.sock");
    let socket_path_server = socket_path.clone();

    let storage = Arc::new(SqliteStorage::in_memory()?);
    storage.init()?;

    let service = BrainsServiceServer::new(BrainsServiceImpl::new(storage));
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

    let handle = tokio::spawn(async move {
        let shutdown = async {
            let _ = shutdown_rx.await;
        };
        serve_unix_socket_with_shutdown(socket_path_server, service, shutdown).await
    });

    wait_for_socket(&socket_path).await?;
    let client = connect_unix(&socket_path).await?;

    Ok(TestServer {
        client,
        shutdown: shutdown_tx,
        handle,
        _tempdir: tempdir,
    })
}

async fn wait_for_socket(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    for _ in 0..50 {
        if path.exists() {
            return Ok(());
        }
        sleep(Duration::from_millis(50)).await;
    }
    Err("socket was not created in time".into())
}

async fn connect_unix(
    socket_path: &Path,
) -> Result<BrainsServiceClient<Channel>, Box<dyn std::error::Error>> {
    let endpoint = Endpoint::try_from("http://[::]:50051")?;
    let socket_path = socket_path.to_path_buf();

    let channel = endpoint
        .connect_with_connector(service_fn(move |_| {
            let socket_path = socket_path.clone();
            async move {
                let stream = UnixStream::connect(socket_path).await?;
                Ok::<_, std::io::Error>(TokioIo::new(stream))
            }
        }))
        .await?;

    Ok(BrainsServiceClient::new(channel))
}
