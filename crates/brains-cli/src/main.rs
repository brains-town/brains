//! Brains CLI - Command-line interface for memory operations

mod proto;

use anyhow::Result;
use clap::{Args, Parser, Subcommand, ValueEnum};
use directories::BaseDirs;
use hyper_util::rt::TokioIo;
use proto::brains_service_client::BrainsServiceClient;
use proto::{
    AddCueAliasRequest, AddEdgeRequest, AddEvidenceRequest, AddNoteRequest, EvidenceInput,
    LinkCueNoteRequest, NeighborsRequest, SearchRequest, UnlinkCueNoteRequest, UpsertCueRequest,
    ValidateEvidenceRequest,
};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tokio::net::UnixStream;
use tonic::transport::{Channel, Endpoint};
use tower::service_fn;

const CLI_AFTER_HELP: &str = r#"Examples:
  brains add "Fix login bug" --context project:web --cue bugfix
  brains search "login" --context project:web --limit 5
  brains cue add "cors-error" --alias CORS
  brains cue link <cue_id> <note_id>
  brains graph edge <from_id> --from-type note <to_id> --to-type cue --edge-type related-to
  brains graph neighbors <node_id> --node-type note --limit 10
  brains evidence add <note_id> --kind git --reference "git:abc123"
  brains evidence validate <evidence_id>
  brains add "Deploy checklist" --context ops --json

Environment:
  BRAINS_SOCKET=PATH   Override unix socket path
  BRAINS_HOST=URL      Use TCP mode (e.g. http://127.0.0.1:50051)
"#;

#[derive(Debug, Parser)]
#[command(
    name = "brains",
    about = "Brains CLI - gRPC client for brainsd",
    after_help = CLI_AFTER_HELP
)]
struct Cli {
    /// Output JSON instead of human-readable text
    #[arg(long, global = true)]
    json: bool,

    /// Path to the unix socket
    #[arg(long, env = "BRAINS_SOCKET")]
    socket: Option<PathBuf>,

    /// HTTP host for TCP mode (e.g. <http://127.0.0.1:50051>)
    #[arg(long, env = "BRAINS_HOST")]
    host: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Add a note
    Add(AddArgs),
    /// Search notes
    Search(SearchArgs),
    /// Manage cues
    #[command(subcommand)]
    Cue(CueCommand),
    /// Query graph relationships
    #[command(subcommand)]
    Graph(GraphCommand),
    /// Manage evidence
    #[command(subcommand)]
    Evidence(EvidenceCommand),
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

#[derive(Debug, Args)]
struct SearchArgs {
    /// Search query
    query: String,

    /// Context filters (repeatable)
    #[arg(long)]
    context: Vec<String>,

    /// Limit results
    #[arg(long, default_value_t = 20)]
    limit: u32,

    /// Minimum confidence
    #[arg(long)]
    min_confidence: Option<f64>,

    /// Location filter
    #[arg(long, value_enum)]
    location: Option<LocationArg>,

    /// Expand results using graph neighbors
    #[arg(long)]
    graph: bool,

    /// Max graph hops when --graph is enabled
    #[arg(long, default_value_t = 2)]
    graph_hops: u32,
}

#[derive(Debug, Subcommand)]
enum CueCommand {
    /// Create or update a cue
    Add(CueAddArgs),
    /// Add an alias to a cue
    Alias(CueAliasArgs),
    /// Link a cue to a note
    Link(CueLinkArgs),
    /// Unlink a cue from a note
    Unlink(CueLinkArgs),
}

#[derive(Debug, Args)]
struct CueAddArgs {
    /// Cue text
    text: String,

    /// Alias to attach (repeatable)
    #[arg(long)]
    alias: Vec<String>,
}

#[derive(Debug, Args)]
struct CueAliasArgs {
    /// Cue ID
    cue_id: String,

    /// Alias value
    alias: String,
}

#[derive(Debug, Args)]
struct CueLinkArgs {
    /// Cue ID
    cue_id: String,

    /// Note ID
    note_id: String,
}

#[derive(Debug, Subcommand)]
enum GraphCommand {
    /// Create an edge between nodes
    Edge(GraphEdgeArgs),
    /// List neighbors for a node
    Neighbors(GraphNeighborsArgs),
}

#[derive(Debug, Subcommand)]
enum EvidenceCommand {
    /// Add evidence to a note
    Add(EvidenceAddArgs),
    /// Validate evidence by ID
    Validate(EvidenceValidateArgs),
}

#[derive(Debug, Args)]
struct EvidenceAddArgs {
    /// Note ID to attach evidence to
    note_id: String,

    /// Evidence reference (e.g. git:sha, <file:/path#hash>, url:https://)
    reference: String,

    /// Evidence kind (optional; inferred from reference prefix if omitted)
    #[arg(long, value_enum)]
    kind: Option<EvidenceKindArg>,
}

#[derive(Debug, Args)]
struct EvidenceValidateArgs {
    /// Evidence ID
    evidence_id: String,
}

#[derive(Debug, Args)]
struct GraphEdgeArgs {
    /// From node ID
    from_id: String,

    /// From node type
    #[arg(long, value_enum)]
    from_type: NodeTypeArg,

    /// To node ID
    to_id: String,

    /// To node type
    #[arg(long, value_enum)]
    to_type: NodeTypeArg,

    /// Edge type
    #[arg(long, value_enum)]
    edge_type: EdgeTypeArg,

    /// Optional strength (0.0 - 1.0)
    #[arg(long)]
    strength: Option<f64>,
}

#[derive(Debug, Args)]
struct GraphNeighborsArgs {
    /// Node ID
    node_id: String,

    /// Node type
    #[arg(long, value_enum)]
    node_type: NodeTypeArg,

    /// Optional edge type filter
    #[arg(long, value_enum)]
    edge_type: Option<EdgeTypeArg>,

    /// Limit results
    #[arg(long, default_value_t = 20)]
    limit: u32,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum NodeTypeArg {
    Cue,
    Note,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum EdgeTypeArg {
    RelatedTo,
    SolvedBy,
    CausedBy,
    DependsOn,
    LeadsTo,
    Contradicts,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum EvidenceKindArg {
    Git,
    File,
    Url,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum LocationArg {
    Working,
    Archive,
    Vault,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut client = connect_client(&cli).await?;

    match cli.command {
        Commands::Add(args) => handle_add(&mut client, args, cli.json).await?,
        Commands::Search(args) => handle_search(&mut client, args, cli.json).await?,
        Commands::Cue(command) => handle_cue(&mut client, command, cli.json).await?,
        Commands::Graph(command) => handle_graph(&mut client, command, cli.json).await?,
        Commands::Evidence(command) => handle_evidence(&mut client, command, cli.json).await?,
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
        Endpoint::try_from(host.to_string())?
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

    let home = std::env::var("BRAINS_HOME").map(PathBuf::from).or_else(|_| {
        BaseDirs::new()
            .map(|dirs| dirs.home_dir().join(".brains"))
            .ok_or_else(|| anyhow::anyhow!("home directory not found"))
    })?;

    Ok(home.join("sockets").join("brainsd.sock"))
}

async fn handle_add(
    client: &mut BrainsServiceClient<Channel>,
    args: AddArgs,
    json: bool,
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
    if json {
        emit_json(&note_output(&response))?;
    } else {
        let note_id = response.id.as_ref().map_or("<missing>", |id| id.value.as_str());
        println!("Added note {note_id}");
        println!("Content: {}", response.content);
        println!("Context: {}", response.context_id);
        if let Some(summary) = response.summary {
            println!("Summary: {summary}");
        }
    }

    Ok(())
}

async fn handle_search(
    client: &mut BrainsServiceClient<Channel>,
    args: SearchArgs,
    json: bool,
) -> Result<()> {
    let location = args.location.map(|loc| match loc {
        LocationArg::Working => proto::NoteLocation::Working as i32,
        LocationArg::Archive => proto::NoteLocation::Archive as i32,
        LocationArg::Vault => proto::NoteLocation::Vault as i32,
    });

    let use_graph = args.graph;
    let graph_hops = if use_graph { args.graph_hops } else { 0 };
    let request = SearchRequest {
        query: args.query,
        context_ids: args.context,
        location,
        metadata_filters: HashMap::new(),
        min_confidence: args.min_confidence,
        limit: args.limit,
        use_vector: false,
        use_graph,
        graph_hops,
    };

    let response = client.search(request).await?.into_inner();
    if json {
        let results: Vec<SearchResultOutput> = response
            .results
            .into_iter()
            .filter_map(|result| {
                let note = result.note?;
                Some(SearchResultOutput {
                    note: note_output(&note),
                    score: result.score,
                    matched_cues: result.matched_cues.iter().map(cue_output).collect(),
                })
            })
            .collect();
        emit_json(&results)?;
        return Ok(());
    }

    if response.results.is_empty() {
        println!("No results.");
        return Ok(());
    }

    for result in response.results {
        let Some(note) = result.note else {
            continue;
        };
        let note_id = note.id.as_ref().map_or("<missing>", |id| id.value.as_str());
        println!("- {} [{:.2}] {}", note_id, result.score, note.content);
    }

    Ok(())
}

async fn handle_cue(
    client: &mut BrainsServiceClient<Channel>,
    command: CueCommand,
    json: bool,
) -> Result<()> {
    match command {
        CueCommand::Add(args) => {
            let request = UpsertCueRequest { text: args.text, aliases: args.alias };
            let response = client.upsert_cue(request).await?.into_inner();
            if json {
                emit_json(&cue_output(&response))?;
            } else {
                let cue_id = response.id.as_ref().map_or("<missing>", |id| id.value.as_str());
                println!("Cue {cue_id}");
                println!("Text: {}", response.text);
                if !response.aliases.is_empty() {
                    println!("Aliases: {}", response.aliases.join(", "));
                }
            }
        }
        CueCommand::Alias(args) => {
            let request = AddCueAliasRequest { cue_id: args.cue_id, alias: args.alias };
            let response = client.add_cue_alias(request).await?.into_inner();
            if json {
                emit_json(&cue_output(&response))?;
            } else {
                let cue_id = response.id.as_ref().map_or("<missing>", |id| id.value.as_str());
                println!("Cue {cue_id}");
                println!("Text: {}", response.text);
                if !response.aliases.is_empty() {
                    println!("Aliases: {}", response.aliases.join(", "));
                }
            }
        }
        CueCommand::Link(args) => {
            let request = LinkCueNoteRequest { cue_id: args.cue_id, note_id: args.note_id };
            client.link_cue_note(request).await?;
            if json {
                emit_json(&StatusOutput { status: "linked" })?;
            } else {
                println!("Linked cue to note.");
            }
        }
        CueCommand::Unlink(args) => {
            let request = UnlinkCueNoteRequest { cue_id: args.cue_id, note_id: args.note_id };
            client.unlink_cue_note(request).await?;
            if json {
                emit_json(&StatusOutput { status: "unlinked" })?;
            } else {
                println!("Unlinked cue from note.");
            }
        }
    }

    Ok(())
}

async fn handle_graph(
    client: &mut BrainsServiceClient<Channel>,
    command: GraphCommand,
    json: bool,
) -> Result<()> {
    match command {
        GraphCommand::Edge(args) => {
            let request = AddEdgeRequest {
                from_id: args.from_id,
                from_type: node_type_to_proto(args.from_type),
                to_id: args.to_id,
                to_type: node_type_to_proto(args.to_type),
                edge_type: edge_type_to_proto(args.edge_type),
                strength: args.strength,
            };
            let response = client.add_edge(request).await?.into_inner();
            if json {
                emit_json(&edge_output(&response))?;
            } else {
                let edge_id = response.id.as_ref().map_or("<missing>", |id| id.value.as_str());
                println!("Edge {edge_id}");
            }
        }
        GraphCommand::Neighbors(args) => {
            let request = NeighborsRequest {
                node_id: args.node_id,
                node_type: node_type_to_proto(args.node_type),
                edge_type: args.edge_type.map(edge_type_to_proto),
                limit: args.limit,
            };
            let response = client.neighbors(request).await?.into_inner();
            if json {
                let neighbors: Vec<NeighborOutput> = response
                    .neighbors
                    .into_iter()
                    .map(|neighbor| {
                        let proto::NeighborResult { node_id, node_type, edge } = neighbor;
                        let edge = edge.as_ref().map(edge_output);
                        NeighborOutput { node_id, node_type: node_type_name(node_type), edge }
                    })
                    .collect();
                emit_json(&neighbors)?;
            } else if response.neighbors.is_empty() {
                println!("No neighbors found.");
            } else {
                for neighbor in response.neighbors {
                    println!(
                        "- {} {:?}",
                        neighbor.node_id,
                        neighbor.edge.as_ref().map(|edge| edge.edge_type)
                    );
                }
            }
        }
    }

    Ok(())
}

async fn handle_evidence(
    client: &mut BrainsServiceClient<Channel>,
    command: EvidenceCommand,
    json: bool,
) -> Result<()> {
    match command {
        EvidenceCommand::Add(args) => {
            let kind = args
                .kind
                .or_else(|| infer_evidence_kind(&args.reference))
                .ok_or_else(|| anyhow::anyhow!("unable to infer evidence kind"))?;
            let request = AddEvidenceRequest {
                note_id: args.note_id,
                evidence: Some(EvidenceInput {
                    kind: evidence_kind_to_proto(kind),
                    reference: args.reference,
                }),
            };
            let response = client.add_evidence(request).await?.into_inner();
            if json {
                emit_json(&evidence_output(&response))?;
            } else {
                let id = response.id.as_ref().map_or("<missing>", |id| id.value.as_str());
                println!("Evidence {id} ({})", evidence_kind_name(response.kind));
                println!("Reference: {}", response.reference);
                println!("Validated: {}", response.validated);
            }
        }
        EvidenceCommand::Validate(args) => {
            let request = ValidateEvidenceRequest { evidence_id: args.evidence_id };
            let response = client.validate_evidence(request).await?.into_inner();
            if json {
                emit_json(&evidence_output(&response))?;
            } else {
                let id = response.id.as_ref().map_or("<missing>", |id| id.value.as_str());
                println!("Evidence {id} ({})", evidence_kind_name(response.kind));
                println!("Reference: {}", response.reference);
                println!("Validated: {}", response.validated);
                if let Some(hash) = response.content_hash.as_deref() {
                    println!("Content hash: {hash}");
                }
                println!("Failures: {}", response.validation_failures);
            }
        }
    }

    Ok(())
}

fn node_type_to_proto(node_type: NodeTypeArg) -> i32 {
    match node_type {
        NodeTypeArg::Cue => proto::NodeType::Cue as i32,
        NodeTypeArg::Note => proto::NodeType::Note as i32,
    }
}

fn edge_type_to_proto(edge_type: EdgeTypeArg) -> i32 {
    match edge_type {
        EdgeTypeArg::RelatedTo => proto::EdgeType::RelatedTo as i32,
        EdgeTypeArg::SolvedBy => proto::EdgeType::SolvedBy as i32,
        EdgeTypeArg::CausedBy => proto::EdgeType::CausedBy as i32,
        EdgeTypeArg::DependsOn => proto::EdgeType::DependsOn as i32,
        EdgeTypeArg::LeadsTo => proto::EdgeType::LeadsTo as i32,
        EdgeTypeArg::Contradicts => proto::EdgeType::Contradicts as i32,
    }
}

fn evidence_kind_to_proto(kind: EvidenceKindArg) -> i32 {
    match kind {
        EvidenceKindArg::Git => proto::EvidenceKind::GitCommit as i32,
        EvidenceKindArg::File => proto::EvidenceKind::File as i32,
        EvidenceKindArg::Url => proto::EvidenceKind::Url as i32,
    }
}

fn infer_evidence_kind(reference: &str) -> Option<EvidenceKindArg> {
    let reference = reference.trim();
    if reference.starts_with("http://") || reference.starts_with("https://") {
        return Some(EvidenceKindArg::Url);
    }

    let (prefix, _) = reference.split_once(':')?;
    match prefix {
        "git" => Some(EvidenceKindArg::Git),
        "file" => Some(EvidenceKindArg::File),
        "url" | "http" | "https" => Some(EvidenceKindArg::Url),
        _ => None,
    }
}

#[derive(Debug, Serialize)]
struct StatusOutput {
    status: &'static str,
}

#[derive(Debug, Serialize)]
struct NoteOutput {
    id: String,
    content: String,
    summary: Option<String>,
    context_id: String,
    location: String,
    confidence: f64,
    cue_ids: Vec<String>,
}

#[derive(Debug, Serialize)]
struct CueOutput {
    id: String,
    text: String,
    aliases: Vec<String>,
    confidence: f64,
}

#[derive(Debug, Serialize)]
struct EdgeOutput {
    id: String,
    from_id: String,
    to_id: String,
    edge_type: String,
    strength: f64,
}

#[derive(Debug, Serialize)]
struct EvidenceOutput {
    id: String,
    kind: String,
    reference: String,
    validated: bool,
    content_hash: Option<String>,
    last_checked: Option<i64>,
    validation_failures: u32,
}

#[derive(Debug, Serialize)]
struct NeighborOutput {
    node_id: String,
    node_type: String,
    edge: Option<EdgeOutput>,
}

#[derive(Debug, Serialize)]
struct SearchResultOutput {
    note: NoteOutput,
    score: f64,
    matched_cues: Vec<CueOutput>,
}

fn note_output(note: &proto::Note) -> NoteOutput {
    let location = proto::NoteLocation::try_from(note.location)
        .map_or_else(|_| "Unknown".to_string(), |loc| format!("{loc:?}"));
    NoteOutput {
        id: note.id.as_ref().map(|id| id.value.clone()).unwrap_or_default(),
        content: note.content.clone(),
        summary: note.summary.clone(),
        context_id: note.context_id.clone(),
        location,
        confidence: note.confidence,
        cue_ids: note.cue_ids.iter().map(|cue_id| cue_id.value.clone()).collect(),
    }
}

fn cue_output(cue: &proto::Cue) -> CueOutput {
    CueOutput {
        id: cue.id.as_ref().map(|id| id.value.clone()).unwrap_or_default(),
        text: cue.text.clone(),
        aliases: cue.aliases.clone(),
        confidence: cue.confidence,
    }
}

fn edge_output(edge: &proto::Edge) -> EdgeOutput {
    let edge_type = proto::EdgeType::try_from(edge.edge_type)
        .map_or_else(|_| "Unknown".to_string(), |edge_type| format!("{edge_type:?}"));
    EdgeOutput {
        id: edge.id.as_ref().map(|id| id.value.clone()).unwrap_or_default(),
        from_id: edge.from_id.clone(),
        to_id: edge.to_id.clone(),
        edge_type,
        strength: edge.strength,
    }
}

fn evidence_output(evidence: &proto::Evidence) -> EvidenceOutput {
    EvidenceOutput {
        id: evidence.id.as_ref().map(|id| id.value.clone()).unwrap_or_default(),
        kind: evidence_kind_name(evidence.kind),
        reference: evidence.reference.clone(),
        validated: evidence.validated,
        content_hash: evidence.content_hash.clone(),
        last_checked: evidence.last_checked.as_ref().map(|ts| ts.seconds),
        validation_failures: evidence.validation_failures,
    }
}

fn node_type_name(node_type: i32) -> String {
    proto::NodeType::try_from(node_type)
        .map_or_else(|_| "Unknown".to_string(), |node_type| format!("{node_type:?}"))
}

fn evidence_kind_name(kind: i32) -> String {
    proto::EvidenceKind::try_from(kind)
        .map_or_else(|_| "Unknown".to_string(), |kind| format!("{kind:?}"))
}

fn emit_json<T: Serialize>(value: &T) -> Result<()> {
    let json = serde_json::to_string_pretty(value)?;
    println!("{json}");
    Ok(())
}

fn parse_key_val(value: &str) -> Result<(String, String), String> {
    let (key, value) =
        value.split_once('=').ok_or_else(|| "metadata must be in KEY=VALUE format".to_string())?;
    if key.trim().is_empty() {
        return Err("metadata key cannot be empty".to_string());
    }
    Ok((key.to_string(), value.to_string()))
}
