//! gRPC service implementation for Brains.

use crate::proto::{
    self,
    brains_service_server::BrainsService,
    AddNoteRequest,
    ArchiveNoteRequest,
    DeleteNoteRequest,
    GetNoteRequest,
    HealthRequest,
    PromoteNoteRequest,
    UpdateNoteRequest,
};
use brains_core::storage::{note_from_record, note_to_record};
use brains_core::{CueId, Note, NoteLocation};
use brains_plugin_sqlite::{SqliteError, SqliteStorage};
use chrono::{DateTime, Utc};
use prost_types::Timestamp;
use std::collections::HashMap;
use std::sync::Arc;
use tonic::{Request, Response, Status};

/// gRPC service implementation backed by SQLite storage.
#[derive(Clone)]
pub struct BrainsServiceImpl {
    storage: Arc<SqliteStorage>,
}

impl BrainsServiceImpl {
    /// Create a new gRPC service backed by SQLite storage.
    #[must_use]
    pub fn new(storage: Arc<SqliteStorage>) -> Self {
        Self { storage }
    }

    async fn load_note(&self, note_id: &str) -> Result<Note, Status> {
        let record = self
            .storage
            .get_note(note_id)
            .await
            .map_err(map_sqlite_error)?;
        let record = record.ok_or_else(|| Status::not_found("note not found"))?;
        let mut note = note_from_record(record).map_err(map_core_error)?;
        let cue_ids = self
            .storage
            .get_cues_for_note(note_id)
            .await
            .map_err(map_sqlite_error)?;
        note.cue_ids = cue_ids.into_iter().map(CueId::from_string).collect();
        Ok(note)
    }

    fn validate_required(value: &str, field: &str) -> Result<(), Status> {
        if value.trim().is_empty() {
            return Err(Status::invalid_argument(format!("{field} is required")));
        }
        Ok(())
    }
}

#[tonic::async_trait]
impl BrainsService for BrainsServiceImpl {
    type ExportStream = tonic::codegen::BoxStream<proto::ExportItem>;

    async fn add_note(
        &self,
        request: Request<AddNoteRequest>,
    ) -> Result<Response<proto::Note>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.content, "content")?;
        Self::validate_required(&req.context_id, "context_id")?;

        let mut note = Note::new(req.content, req.context_id);
        if let Some(summary) = req.summary {
            note.summary = Some(summary);
        }
        if !req.metadata.is_empty() {
            note.metadata = req.metadata;
        }

        self.storage
            .insert_note(&note_to_record(&note).map_err(map_core_error)?)
            .await
            .map_err(map_sqlite_error)?;

        Ok(Response::new(note_to_proto(&note)))
    }

    async fn get_note(
        &self,
        request: Request<GetNoteRequest>,
    ) -> Result<Response<proto::Note>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.id, "id")?;
        let note = self.load_note(&req.id).await?;
        Ok(Response::new(note_to_proto(&note)))
    }

    async fn update_note(
        &self,
        request: Request<UpdateNoteRequest>,
    ) -> Result<Response<proto::Note>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.id, "id")?;
        let mut note = self.load_note(&req.id).await?;

        if let Some(content) = req.content {
            note.content = content;
        }
        if let Some(summary) = req.summary {
            note.summary = Some(summary);
        }
        if !req.metadata.is_empty() {
            note.metadata = req.metadata;
        }
        note.updated_at = Utc::now();

        self.storage
            .update_note(&note_to_record(&note).map_err(map_core_error)?)
            .await
            .map_err(map_sqlite_error)?;

        Ok(Response::new(note_to_proto(&note)))
    }

    async fn archive_note(
        &self,
        request: Request<ArchiveNoteRequest>,
    ) -> Result<Response<proto::Note>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.id, "id")?;
        let mut note = self.load_note(&req.id).await?;
        note.location = NoteLocation::Archive;
        note.updated_at = Utc::now();

        self.storage
            .update_note(&note_to_record(&note).map_err(map_core_error)?)
            .await
            .map_err(map_sqlite_error)?;

        Ok(Response::new(note_to_proto(&note)))
    }

    async fn promote_note(
        &self,
        request: Request<PromoteNoteRequest>,
    ) -> Result<Response<proto::Note>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.id, "id")?;
        let mut note = self.load_note(&req.id).await?;
        note.location = NoteLocation::Vault;
        if let Some(vault_name) = req.vault_name {
            note.metadata.insert("vault".to_string(), vault_name);
        }
        note.updated_at = Utc::now();

        self.storage
            .update_note(&note_to_record(&note).map_err(map_core_error)?)
            .await
            .map_err(map_sqlite_error)?;

        Ok(Response::new(note_to_proto(&note)))
    }

    async fn delete_note(
        &self,
        request: Request<DeleteNoteRequest>,
    ) -> Result<Response<prost_types::Empty>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.id, "id")?;
        self.storage
            .delete_note(&req.id)
            .await
            .map_err(map_sqlite_error)?;
        Ok(Response::new(prost_types::Empty {}))
    }

    async fn upsert_cue(
        &self,
        _request: Request<proto::UpsertCueRequest>,
    ) -> Result<Response<proto::Cue>, Status> {
        Err(Status::unimplemented("upsert_cue is not implemented yet"))
    }

    async fn add_cue_alias(
        &self,
        _request: Request<proto::AddCueAliasRequest>,
    ) -> Result<Response<proto::Cue>, Status> {
        Err(Status::unimplemented("add_cue_alias is not implemented yet"))
    }

    async fn link_cue_note(
        &self,
        _request: Request<proto::LinkCueNoteRequest>,
    ) -> Result<Response<prost_types::Empty>, Status> {
        Err(Status::unimplemented("link_cue_note is not implemented yet"))
    }

    async fn unlink_cue_note(
        &self,
        _request: Request<proto::UnlinkCueNoteRequest>,
    ) -> Result<Response<prost_types::Empty>, Status> {
        Err(Status::unimplemented("unlink_cue_note is not implemented yet"))
    }

    async fn search_cues(
        &self,
        _request: Request<proto::SearchCuesRequest>,
    ) -> Result<Response<proto::SearchCuesResponse>, Status> {
        Err(Status::unimplemented("search_cues is not implemented yet"))
    }

    async fn search(
        &self,
        _request: Request<proto::SearchRequest>,
    ) -> Result<Response<proto::SearchResponse>, Status> {
        Err(Status::unimplemented("search is not implemented yet"))
    }

    async fn add_edge(
        &self,
        _request: Request<proto::AddEdgeRequest>,
    ) -> Result<Response<proto::Edge>, Status> {
        Err(Status::unimplemented("add_edge is not implemented yet"))
    }

    async fn neighbors(
        &self,
        _request: Request<proto::NeighborsRequest>,
    ) -> Result<Response<proto::NeighborsResponse>, Status> {
        Err(Status::unimplemented("neighbors is not implemented yet"))
    }

    async fn export(
        &self,
        _request: Request<proto::ExportRequest>,
    ) -> Result<Response<Self::ExportStream>, Status> {
        Err(Status::unimplemented("export is not implemented yet"))
    }

    async fn import(
        &self,
        _request: Request<tonic::Streaming<proto::ImportItem>>,
    ) -> Result<Response<proto::ImportSummary>, Status> {
        Err(Status::unimplemented("import is not implemented yet"))
    }

    async fn health(
        &self,
        _request: Request<HealthRequest>,
    ) -> Result<Response<proto::HealthResponse>, Status> {
        let mut components = HashMap::new();
        components.insert("storage".to_string(), true);
        Ok(Response::new(proto::HealthResponse {
            healthy: true,
            version: env!("CARGO_PKG_VERSION").to_string(),
            components,
        }))
    }
}

fn note_to_proto(note: &Note) -> proto::Note {
    proto::Note {
        id: Some(proto::NoteId { value: note.id.to_string() }),
        content: note.content.clone(),
        summary: note.summary.clone(),
        context_id: note.context_id.clone(),
        location: match note.location {
            NoteLocation::Working => proto::NoteLocation::NoteLocationWorking as i32,
            NoteLocation::Archive => proto::NoteLocation::NoteLocationArchive as i32,
            NoteLocation::Vault => proto::NoteLocation::NoteLocationVault as i32,
        },
        confidence: note.confidence,
        metadata: note.metadata.clone(),
        cue_ids: note
            .cue_ids
            .iter()
            .map(|cue_id| proto::CueId { value: cue_id.to_string() })
            .collect(),
        evidence: note.evidence.iter().map(evidence_to_proto).collect(),
        created_at: Some(timestamp_from_datetime(note.created_at)),
        updated_at: Some(timestamp_from_datetime(note.updated_at)),
        last_accessed: Some(timestamp_from_datetime(note.last_accessed)),
        access_count: note.access_count,
    }
}

fn evidence_to_proto(evidence: &brains_core::Evidence) -> proto::Evidence {
    let (kind, reference, content_hash) = match &evidence.kind {
        brains_core::EvidenceKind::GitCommit { repo, sha } => (
            proto::EvidenceKind::EvidenceKindGitCommit as i32,
            format!("{repo}@{sha}"),
            None,
        ),
        brains_core::EvidenceKind::File { path, hash } => (
            proto::EvidenceKind::EvidenceKindFile as i32,
            path.to_string(),
            hash.clone(),
        ),
        brains_core::EvidenceKind::Url { url } => (
            proto::EvidenceKind::EvidenceKindUrl as i32,
            url.to_string(),
            None,
        ),
        brains_core::EvidenceKind::Code { file, line_start, line_end } => (
            proto::EvidenceKind::EvidenceKindCode as i32,
            format!("{file}:{line_start}-{line_end}"),
            None,
        ),
        brains_core::EvidenceKind::Terminal { command, output_hash } => (
            proto::EvidenceKind::EvidenceKindTerminal as i32,
            command.to_string(),
            output_hash.clone(),
        ),
    };

    proto::Evidence {
        id: Some(proto::EvidenceId { value: evidence.id.to_string() }),
        kind,
        reference,
        content_hash,
        validated: evidence.validated,
        last_checked: evidence.last_checked.map(timestamp_from_datetime),
        validation_failures: evidence.validation_failures,
    }
}

fn timestamp_from_datetime(datetime: DateTime<Utc>) -> Timestamp {
    Timestamp {
        seconds: datetime.timestamp(),
        nanos: datetime.timestamp_subsec_nanos() as i32,
    }
}

fn map_sqlite_error(error: SqliteError) -> Status {
    match error {
        SqliteError::NotFound(message) => Status::not_found(message),
        SqliteError::AlreadyExists(message) => Status::already_exists(message),
        SqliteError::Json(message) => Status::invalid_argument(message.to_string()),
        SqliteError::Database(message) => Status::internal(message.to_string()),
        SqliteError::Migration(message) => Status::internal(message),
        SqliteError::Io(message) => Status::internal(message.to_string()),
        SqliteError::TaskJoin(message) => Status::internal(message),
    }
}

fn map_core_error(error: brains_core::Error) -> Status {
    match error {
        brains_core::Error::NotFound(message) => Status::not_found(message),
        brains_core::Error::InvalidInput(message) => Status::invalid_argument(message),
        brains_core::Error::Storage(message) | brains_core::Error::Internal(message) => {
            Status::internal(message)
        }
    }
}
