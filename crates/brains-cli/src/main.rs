//! Brains CLI - Command-line interface for memory operations

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "brains", about = "Brains CLI - gRPC client for brainsd")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    Add { content: String },
    Search { query: String },
    Cue { cue: String },
    Graph { node_id: String },
}

fn main() {
    let _cli = Cli::parse();
}
