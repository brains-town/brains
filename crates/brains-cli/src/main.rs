//! Brains CLI - Command-line interface for memory operations

mod proto;

use anyhow::Result;
use clap::{Args, Parser, Subcommand};
use directories::BaseDirs;
use hyper_util::rt::TokioIo;
use proto::brains_service_client::BrainsServiceClient;
use proto::AddNoteRequest;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tokio::net::UnixStream;
use tonic::transport::{Channel, Endpoint};
use tower::service_fn;

#[derive(Debug, Parser)]
#[command(name = "brains", about = "Brains CLI - gRPC client for brainsd")]
struct Cli {
    /// Path to the unix socket
    #[arg(long, env = "BRAINS_SOCKET")]
    socket: Option<PathBuf>,

    /// HTTP host for TCP mode (e.g. http://127.0.0.1:50051)
    #[arg(long, env = "BRAINS_HOST")]
    host: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    Add(AddArgs),
    Search { query: String },
    Cue { cue: String },
    Graph { node_id: String },
}

#[derive(Debug, Args)]
struct AddArgs {
    /// Note content
    content: String,

    /// Context ID for the note (e.g. project:api)
    #[arg(long)]
    context: String,

    /// Cue text to link (repeatable)
    #[arg(long)]
    cue: Vec<String>,

    /// Optional summary
    #[arg(long)]
    summary: Option<String>,

    /// Metadata key-value pairs (repeatable, format KEY=VALUE)
    #[arg(long, value_parser = parse_key_val)]
    meta: Vec<(String, String)>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut client = connect_client(&cli).await?;

    match cli.command {
        Commands::Add(args) => handle_add(&mut client, args).await?,
        Commands::Search { .. } => {
            return Err(anyhow::anyhow!("search command not implemented yet"));
        }
        Commands::Cue { .. } => {
            return Err(anyhow::anyhow!("cue command not implemented yet"));
        }
        Commands::Graph { .. } => {
            return Err(anyhow::anyhow!("graph command not implemented yet"));
        }
    }

    Ok(())
}

async fn connect_client(cli: &Cli) -> Result<BrainsServiceClient<Channel>> {
    if let Some(host) = cli.host.as_deref() {
        return connect_host(host).await;
    }

    let socket_path = resolve_socket_path(cli.socket.clone())?;
    connect_socket(&socket_path).await
}

async fn connect_host(host: &str) -> Result<BrainsServiceClient<Channel>> {
    let endpoint = if host.starts_with("http://") || host.starts_with("https://") {
        Endpoint::try_from(host)?
    } else {
        Endpoint::try_from(format!("http://{host}"))?
    };
    let channel = endpoint.connect().await?;
    Ok(BrainsServiceClient::new(channel))
}

async fn connect_socket(socket_path: &Path) -> Result<BrainsServiceClient<Channel>> {
    let socket_path = socket_path.to_path_buf();
    let endpoint = Endpoint::try_from("http://[::]:50051")?;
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

fn resolve_socket_path(socket: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(socket) = socket {
        return Ok(socket);
    }

    let home = std::env::var("BRAINS_HOME")
        .map(PathBuf::from)
        .or_else(|_| {
            BaseDirs::new()
                .map(|dirs| dirs.home_dir().join(".brains"))
                .ok_or_else(|| anyhow::anyhow!("home directory not found"))
        })?;

    Ok(home.join("sockets").join("brainsd.sock"))
}

async fn handle_add(
    client: &mut BrainsServiceClient<Channel>,
    args: AddArgs,
) -> Result<()> {
    let metadata: HashMap<String, String> = args.meta.into_iter().collect();
    let request = AddNoteRequest {
        content: args.content,
        summary: args.summary,
        context_id: args.context,
        cue_texts: args.cue,
        metadata,
        evidence: Vec::new(),
    };

    let response = client.add_note(request).await?.into_inner();
    let note_id = response
        .id
        .as_ref()
        .map(|id| id.value.as_str())
        .unwrap_or("<missing>");

    println!("Added note {}", note_id);
    println!("Content: {}", response.content);
    println!("Context: {}", response.context_id);
    if let Some(summary) = response.summary {
        println!("Summary: {}", summary);
    }

    Ok(())
}

fn parse_key_val(value: &str) -> Result<(String, String), String> {
    let (key, value) = value
        .split_once('=')
        .ok_or_else(|| "metadata must be in KEY=VALUE format".to_string())?;
    if key.trim().is_empty() {
        return Err("metadata key cannot be empty".to_string());
    }
    Ok((key.to_string(), value.to_string()))
}
