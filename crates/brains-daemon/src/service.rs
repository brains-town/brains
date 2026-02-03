//! gRPC service implementation for Brains.

use crate::proto::{
    self,
    brains_service_server::BrainsService,
    AddCueAliasRequest,
    AddNoteRequest,
    ArchiveNoteRequest,
    DeleteNoteRequest,
    GetNoteRequest,
    HealthRequest,
    PromoteNoteRequest,
    SearchCuesRequest,
    SearchRequest,
    UpdateNoteRequest,
    UpsertCueRequest,
};
use brains_core::storage::{cue_from_record, cue_to_record, note_from_record, note_to_record};
use brains_core::{Cue, CueId, Note, NoteId, NoteLocation};
use brains_plugin_sqlite::{SqliteError, SqliteStorage};
use brains_plugin_traits::CueRecord;
use chrono::{DateTime, Utc};
use prost_types::Timestamp;
use std::collections::{HashMap, HashSet};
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

    async fn load_cue(&self, cue_id: &str) -> Result<Cue, Status> {
        let record = self
            .storage
            .get_cue(cue_id)
            .await
            .map_err(map_sqlite_error)?;
        let record = record.ok_or_else(|| Status::not_found("cue not found"))?;
        self.build_cue(record).await
    }

    async fn build_cue(&self, record: CueRecord) -> Result<Cue, Status> {
        let mut cue = cue_from_record(record).map_err(map_core_error)?;
        let aliases = self
            .storage
            .get_cue_aliases(cue.id.as_str())
            .await
            .map_err(map_sqlite_error)?;
        let note_ids = self
            .storage
            .get_notes_for_cue(cue.id.as_str())
            .await
            .map_err(map_sqlite_error)?;
        cue.aliases = aliases;
        cue.note_ids = note_ids.into_iter().map(NoteId::from_string).collect();
        Ok(cue)
    }

    async fn ensure_cue(&self, text: &str) -> Result<Cue, Status> {
        if let Some(record) = self
            .storage
            .get_cue_by_text(text)
            .await
            .map_err(map_sqlite_error)?
        {
            return self.build_cue(record).await;
        }

        if let Some(cue_id) = self
            .storage
            .find_cue_by_alias(text)
            .await
            .map_err(map_sqlite_error)?
        {
            return self.load_cue(&cue_id).await;
        }

        let cue = Cue::new(text);
        self.storage
            .insert_cue(&cue_to_record(&cue).map_err(map_core_error)?)
            .await
            .map_err(map_sqlite_error)?;

        Ok(cue)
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

        let mut cue_ids = Vec::new();
        let mut seen = HashSet::new();
        for cue_text in req.cue_texts {
            if cue_text.trim().is_empty() {
                continue;
            }
            if !seen.insert(cue_text.clone()) {
                continue;
            }
            let cue = self.ensure_cue(&cue_text).await?;
            self.storage
                .link_cue_note(cue.id.as_str(), note.id.as_str())
                .await
                .map_err(map_sqlite_error)?;
            cue_ids.push(cue.id);
        }
        note.cue_ids = cue_ids;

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
        request: Request<UpsertCueRequest>,
    ) -> Result<Response<proto::Cue>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.text, "text")?;

        let mut cue = if let Some(record) = self
            .storage
            .get_cue_by_text(&req.text)
            .await
            .map_err(map_sqlite_error)?
        {
            self.build_cue(record).await?
        } else {
            Cue::new(&req.text)
        };

        for alias in req.aliases {
            cue.add_alias(alias);
        }

        let record = cue_to_record(&cue).map_err(map_core_error)?;
        if self
            .storage
            .get_cue(cue.id.as_str())
            .await
            .map_err(map_sqlite_error)?
            .is_some()
        {
            self.storage
                .update_cue(&record)
                .await
                .map_err(map_sqlite_error)?;
        } else {
            self.storage
                .insert_cue(&record)
                .await
                .map_err(map_sqlite_error)?;
        }

        for alias in &cue.aliases {
            self.storage
                .add_cue_alias(cue.id.as_str(), alias)
                .await
                .map_err(map_sqlite_error)?;
        }

        let cue = self.load_cue(cue.id.as_str()).await?;
        Ok(Response::new(cue_to_proto(&cue)))
    }

    async fn add_cue_alias(
        &self,
        request: Request<AddCueAliasRequest>,
    ) -> Result<Response<proto::Cue>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.cue_id, "cue_id")?;
        Self::validate_required(&req.alias, "alias")?;
        let _cue = self.load_cue(&req.cue_id).await?;
        self.storage
            .add_cue_alias(&req.cue_id, &req.alias)
            .await
            .map_err(map_sqlite_error)?;
        let cue = self.load_cue(&req.cue_id).await?;
        Ok(Response::new(cue_to_proto(&cue)))
    }

    async fn link_cue_note(
        &self,
        request: Request<proto::LinkCueNoteRequest>,
    ) -> Result<Response<prost_types::Empty>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.cue_id, "cue_id")?;
        Self::validate_required(&req.note_id, "note_id")?;
        self.storage
            .link_cue_note(&req.cue_id, &req.note_id)
            .await
            .map_err(map_sqlite_error)?;
        Ok(Response::new(prost_types::Empty {}))
    }

    async fn unlink_cue_note(
        &self,
        request: Request<proto::UnlinkCueNoteRequest>,
    ) -> Result<Response<prost_types::Empty>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.cue_id, "cue_id")?;
        Self::validate_required(&req.note_id, "note_id")?;
        self.storage
            .unlink_cue_note(&req.cue_id, &req.note_id)
            .await
            .map_err(map_sqlite_error)?;
        Ok(Response::new(prost_types::Empty {}))
    }

    async fn search_cues(
        &self,
        request: Request<SearchCuesRequest>,
    ) -> Result<Response<proto::SearchCuesResponse>, Status> {
        let req = request.into_inner();
        let limit = if req.limit == 0 { 20 } else { req.limit as usize };
        let query = req.query.trim();
        if query.is_empty() {
            return Ok(Response::new(proto::SearchCuesResponse { cues: Vec::new() }));
        }

        let records = self
            .storage
            .search_cues(query, limit)
            .await
            .map_err(map_sqlite_error)?;
        let mut cues = Vec::new();
        for record in records {
            let cue = self.build_cue(record).await?;
            cues.push(cue_to_proto(&cue));
        }

        Ok(Response::new(proto::SearchCuesResponse { cues }))
    }

    async fn search(
        &self,
        request: Request<SearchRequest>,
    ) -> Result<Response<proto::SearchResponse>, Status> {
        let req = request.into_inner();
        let limit = if req.limit == 0 { 20 } else { req.limit as usize };
        let query = req.query.trim();
        if query.is_empty() {
            return Ok(Response::new(proto::SearchResponse { results: Vec::new() }));
        }

        let records = self
            .storage
            .search_cues(query, limit)
            .await
            .map_err(map_sqlite_error)?;

        let mut results: HashMap<String, proto::SearchResult> = HashMap::new();
        for record in records {
            if results.len() >= limit {
                break;
            }
            let cue = self.build_cue(record).await?;
            let cue_proto = cue_to_proto(&cue);
            for note_id in self
                .storage
                .get_notes_for_cue(cue.id.as_str())
                .await
                .map_err(map_sqlite_error)?
            {
                if results.len() >= limit {
                    break;
                }
                let mut note =
                    match self.storage.get_note(&note_id).await.map_err(map_sqlite_error)? {
                        Some(record) => note_from_record(record).map_err(map_core_error)?,
                        None => continue,
                    };
                let cue_ids = self
                    .storage
                    .get_cues_for_note(&note_id)
                    .await
                    .map_err(map_sqlite_error)?;
                note.cue_ids = cue_ids.into_iter().map(CueId::from_string).collect();

                if !note_matches_filters(&note, &req)? {
                    continue;
                }

                let entry = results.entry(note_id.clone()).or_insert_with(|| {
                    proto::SearchResult {
                        note: Some(note_to_proto(&note)),
                        score: 1.0,
                        matched_cues: Vec::new(),
                    }
                });
                entry.matched_cues.push(cue_proto.clone());
            }
        }

        Ok(Response::new(proto::SearchResponse {
            results: results.into_values().collect(),
        }))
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

fn note_matches_filters(note: &Note, req: &SearchRequest) -> Result<bool, Status> {
    if !req.context_ids.is_empty() && !req.context_ids.contains(&note.context_id) {
        return Ok(false);
    }

    if let Some(location) = req.location {
        let location = proto::NoteLocation::from_i32(location)
            .ok_or_else(|| Status::invalid_argument("invalid note location"))?;
        match location {
            proto::NoteLocation::NoteLocationUnspecified => {}
            proto::NoteLocation::NoteLocationWorking => {
                if note.location != NoteLocation::Working {
                    return Ok(false);
                }
            }
            proto::NoteLocation::NoteLocationArchive => {
                if note.location != NoteLocation::Archive {
                    return Ok(false);
                }
            }
            proto::NoteLocation::NoteLocationVault => {
                if note.location != NoteLocation::Vault {
                    return Ok(false);
                }
            }
        }
    }

    if let Some(min_confidence) = req.min_confidence {
        if note.confidence < min_confidence {
            return Ok(false);
        }
    }

    if !req.metadata_filters.is_empty() {
        for (key, value) in &req.metadata_filters {
            match note.metadata.get(key) {
                Some(existing) if existing == value => {}
                _ => return Ok(false),
            }
        }
    }

    Ok(true)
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

fn cue_to_proto(cue: &Cue) -> proto::Cue {
    proto::Cue {
        id: Some(proto::CueId { value: cue.id.to_string() }),
        text: cue.text.clone(),
        canonical: cue.canonical,
        aliases: cue.aliases.clone(),
        note_ids: cue
            .note_ids
            .iter()
            .map(|note_id| proto::NoteId { value: note_id.to_string() })
            .collect(),
        confidence: cue.confidence,
        created_at: Some(timestamp_from_datetime(cue.created_at)),
        last_accessed: Some(timestamp_from_datetime(cue.last_accessed)),
        access_count: cue.access_count,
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
