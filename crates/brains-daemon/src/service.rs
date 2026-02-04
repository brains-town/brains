//! gRPC service implementation for Brains.

use crate::metrics;
use crate::proto::{
    self, AddCueAliasRequest, AddEvidenceRequest, AddNoteRequest, ArchiveNoteRequest,
    DeleteNoteRequest, GetNoteRequest, HealthRequest, PromoteNoteRequest, SearchCuesRequest,
    SearchRequest, UpdateNoteRequest, UpsertCueRequest, ValidateEvidenceRequest,
    brains_service_server::BrainsService,
};
use brains_core::retrieval::{
    SearchCandidate, SearchWeights, best_cue_score, confidence_score, cue_candidates,
    graph_candidates, keyword_candidates, rank_score, recency_score,
};
use brains_core::storage::{
    cue_from_record, cue_to_record, edge_from_record, edge_to_record, evidence_from_record,
    evidence_to_record, note_from_record, note_to_record,
};
use brains_core::{
    Cue, CueId, Edge, EdgeReinforcement, EdgeType, Evidence, EvidenceKind, FileEvidenceResolver,
    GraphNode, NodeType, Note, NoteId, NoteLocation, UrlEvidenceResolver,
};
use brains_plugin_fts::FtsIndex;
use brains_plugin_git::GitEvidenceResolver;
use brains_plugin_graph::SqliteGraphIndex;
use brains_plugin_sqlite::{SqliteError, SqliteStorage};
use brains_plugin_traits::KeywordMatch as PluginKeywordMatch;
use brains_plugin_traits::{
    CueRecord, Direction, EvidenceResolver, GraphIndex, KeywordIndex, PluginError,
};
use chrono::{DateTime, Utc};
use prost_types::Timestamp;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use tonic::{Request, Response, Status};

/// gRPC service implementation backed by `SQLite` storage.
#[derive(Clone)]
pub struct BrainsServiceImpl {
    storage: Arc<SqliteStorage>,
    fts: Arc<FtsIndex>,
    graph: SqliteGraphIndex,
}

impl BrainsServiceImpl {
    /// Create a new gRPC service backed by `SQLite` storage.
    #[must_use]
    pub fn new(storage: Arc<SqliteStorage>, fts: Arc<FtsIndex>, graph: SqliteGraphIndex) -> Self {
        Self { storage, fts, graph }
    }

    async fn load_note(&self, note_id: &str) -> Result<Note, Status> {
        let record = self.storage.get_note(note_id).await.map_err(map_sqlite_error)?;
        let record = record.ok_or_else(|| Status::not_found("note not found"))?;
        let mut note = note_from_record(record).map_err(map_core_error)?;
        let cue_ids = self.storage.get_cues_for_note(note_id).await.map_err(map_sqlite_error)?;
        note.cue_ids = cue_ids.into_iter().map(CueId::from_string).collect();
        let evidence_records =
            self.storage.list_evidence_for_note(note_id).await.map_err(map_sqlite_error)?;
        let mut evidence = Vec::with_capacity(evidence_records.len());
        for record in evidence_records {
            evidence.push(evidence_from_record(record).map_err(map_core_error)?);
        }
        note.evidence = evidence;
        Ok(note)
    }

    async fn load_cue(&self, cue_id: &str) -> Result<Cue, Status> {
        let record = self.storage.get_cue(cue_id).await.map_err(map_sqlite_error)?;
        let record = record.ok_or_else(|| Status::not_found("cue not found"))?;
        self.build_cue(record).await
    }

    async fn build_cue(&self, record: CueRecord) -> Result<Cue, Status> {
        let mut cue = cue_from_record(record).map_err(map_core_error)?;
        let aliases =
            self.storage.get_cue_aliases(cue.id.as_str()).await.map_err(map_sqlite_error)?;
        let note_ids =
            self.storage.get_notes_for_cue(cue.id.as_str()).await.map_err(map_sqlite_error)?;
        cue.aliases = aliases;
        cue.note_ids = note_ids.into_iter().map(NoteId::from_string).collect();
        Ok(cue)
    }

    async fn ensure_cue(&self, text: &str) -> Result<Cue, Status> {
        if let Some(record) = self.storage.get_cue_by_text(text).await.map_err(map_sqlite_error)? {
            return self.build_cue(record).await;
        }

        if let Some(cue_id) =
            self.storage.find_cue_by_alias(text).await.map_err(map_sqlite_error)?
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

    async fn fetch_note_for_search(
        &self,
        note_id: &str,
        req: &SearchRequest,
    ) -> Result<Option<Note>, Status> {
        let mut note = match self.storage.get_note(note_id).await.map_err(map_sqlite_error)? {
            Some(record) => note_from_record(record).map_err(map_core_error)?,
            None => return Ok(None),
        };
        let cue_ids = self.storage.get_cues_for_note(note_id).await.map_err(map_sqlite_error)?;
        note.cue_ids = cue_ids.into_iter().map(CueId::from_string).collect();
        let evidence_records =
            self.storage.list_evidence_for_note(note_id).await.map_err(map_sqlite_error)?;
        let mut evidence = Vec::with_capacity(evidence_records.len());
        for record in evidence_records {
            evidence.push(evidence_from_record(record).map_err(map_core_error)?);
        }
        note.evidence = evidence;

        if !note_matches_filters(&note, req)? {
            return Ok(None);
        }

        Ok(Some(note))
    }
}

#[allow(clippy::too_many_lines)]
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
        self.fts
            .index_note(note.id.as_str(), &note.content, note.summary.as_deref())
            .await
            .map_err(map_plugin_error)?;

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

        let mut evidence_items = Vec::new();
        for input in req.evidence {
            let evidence = evidence_from_input(&note.id, &input)?;
            self.storage
                .insert_evidence(&evidence_to_record(&evidence).map_err(map_core_error)?)
                .await
                .map_err(map_sqlite_error)?;
            evidence_items.push(evidence);
        }
        note.evidence = evidence_items;

        metrics::record_note_created();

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
        self.fts
            .index_note(note.id.as_str(), &note.content, note.summary.as_deref())
            .await
            .map_err(map_plugin_error)?;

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
    ) -> Result<Response<()>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.id, "id")?;
        self.storage.delete_note(&req.id).await.map_err(map_sqlite_error)?;
        self.fts.remove_note(&req.id).await.map_err(map_plugin_error)?;
        Ok(Response::new(()))
    }

    async fn upsert_cue(
        &self,
        request: Request<UpsertCueRequest>,
    ) -> Result<Response<proto::Cue>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.text, "text")?;

        let mut cue = if let Some(record) =
            self.storage.get_cue_by_text(&req.text).await.map_err(map_sqlite_error)?
        {
            self.build_cue(record).await?
        } else {
            Cue::new(&req.text)
        };

        for alias in req.aliases {
            cue.add_alias(alias);
        }

        let record = cue_to_record(&cue).map_err(map_core_error)?;
        if self.storage.get_cue(cue.id.as_str()).await.map_err(map_sqlite_error)?.is_some() {
            self.storage.update_cue(&record).await.map_err(map_sqlite_error)?;
        } else {
            self.storage.insert_cue(&record).await.map_err(map_sqlite_error)?;
        }

        for alias in &cue.aliases {
            self.storage.add_cue_alias(cue.id.as_str(), alias).await.map_err(map_sqlite_error)?;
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
        self.storage.add_cue_alias(&req.cue_id, &req.alias).await.map_err(map_sqlite_error)?;
        let cue = self.load_cue(&req.cue_id).await?;
        Ok(Response::new(cue_to_proto(&cue)))
    }

    async fn link_cue_note(
        &self,
        request: Request<proto::LinkCueNoteRequest>,
    ) -> Result<Response<()>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.cue_id, "cue_id")?;
        Self::validate_required(&req.note_id, "note_id")?;
        self.storage.link_cue_note(&req.cue_id, &req.note_id).await.map_err(map_sqlite_error)?;
        Ok(Response::new(()))
    }

    async fn unlink_cue_note(
        &self,
        request: Request<proto::UnlinkCueNoteRequest>,
    ) -> Result<Response<()>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.cue_id, "cue_id")?;
        Self::validate_required(&req.note_id, "note_id")?;
        self.storage.unlink_cue_note(&req.cue_id, &req.note_id).await.map_err(map_sqlite_error)?;
        Ok(Response::new(()))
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

        let records = self.storage.search_cues(query, limit).await.map_err(map_sqlite_error)?;
        let mut cues = Vec::new();
        for record in records {
            let cue = self.build_cue(record).await?;
            cues.push(cue_to_proto(&cue));
        }

        Ok(Response::new(proto::SearchCuesResponse { cues }))
    }

    async fn add_evidence(
        &self,
        request: Request<AddEvidenceRequest>,
    ) -> Result<Response<proto::Evidence>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.note_id, "note_id")?;
        let evidence_input =
            req.evidence.ok_or_else(|| Status::invalid_argument("evidence is required"))?;

        let note_exists =
            self.storage.get_note(&req.note_id).await.map_err(map_sqlite_error)?.is_some();
        if !note_exists {
            return Err(Status::not_found("note not found"));
        }

        let evidence = evidence_from_input(&NoteId::from_string(req.note_id), &evidence_input)?;
        self.storage
            .insert_evidence(&evidence_to_record(&evidence).map_err(map_core_error)?)
            .await
            .map_err(map_sqlite_error)?;

        Ok(Response::new(evidence_to_proto(&evidence)))
    }

    async fn validate_evidence(
        &self,
        request: Request<ValidateEvidenceRequest>,
    ) -> Result<Response<proto::Evidence>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.evidence_id, "evidence_id")?;

        let record = self.storage.get_evidence(&req.evidence_id).await.map_err(map_sqlite_error)?;
        let record = record.ok_or_else(|| Status::not_found("evidence not found"))?;
        let mut evidence = evidence_from_record(record).map_err(map_core_error)?;

        validate_evidence_now(&mut evidence).await?;

        self.storage
            .update_evidence(&evidence_to_record(&evidence).map_err(map_core_error)?)
            .await
            .map_err(map_sqlite_error)?;

        Ok(Response::new(evidence_to_proto(&evidence)))
    }

    async fn search(
        &self,
        request: Request<SearchRequest>,
    ) -> Result<Response<proto::SearchResponse>, Status> {
        let start = Instant::now();
        let req = request.into_inner();
        let limit = if req.limit == 0 { 20 } else { req.limit as usize };
        let query = req.query.trim();
        if query.is_empty() {
            return Ok(Response::new(proto::SearchResponse { results: Vec::new() }));
        }

        let cue_limit = limit.saturating_mul(50).clamp(50, 1_000);
        let cue_records = self.storage.list_cues(cue_limit, 0).await.map_err(map_sqlite_error)?;
        let mut cues = Vec::new();
        for record in cue_records {
            cues.push(self.build_cue(record).await?);
        }

        let cue_matches = cue_candidates(query, &cues, 2);
        let keyword_matches: Vec<PluginKeywordMatch> =
            self.fts.search(query, limit).await.map_err(map_plugin_error)?;
        let keyword_candidates = keyword_candidates(keyword_matches);

        let mut candidates: HashMap<String, SearchCandidate> = HashMap::new();

        for cue_match in &cue_matches {
            for note_id in &cue_match.cue.note_ids {
                let note_id = note_id.to_string();
                let Some(note) = self.fetch_note_for_search(&note_id, &req).await? else {
                    continue;
                };
                let entry = candidates.entry(note_id.clone()).or_insert(SearchCandidate {
                    note,
                    matched_cues: Vec::new(),
                    keyword_score: None,
                    graph_score: None,
                    snippet: None,
                    score: 0.0,
                });
                if !entry.matched_cues.iter().any(|m| m.cue.id == cue_match.cue.id) {
                    entry.matched_cues.push(cue_match.clone());
                }
            }
        }

        for candidate in keyword_candidates {
            let note_id = candidate.note_id.clone();
            let Some(note) = self.fetch_note_for_search(&note_id, &req).await? else {
                continue;
            };
            let entry = candidates.entry(note_id).or_insert(SearchCandidate {
                note,
                matched_cues: Vec::new(),
                keyword_score: None,
                graph_score: None,
                snippet: None,
                score: 0.0,
            });
            entry.keyword_score = Some(candidate.score);
            entry.snippet = candidate.snippet;
        }

        let use_graph = req.use_graph || req.graph_hops > 0;
        if use_graph {
            let graph_hops = if req.graph_hops == 0 { 1 } else { req.graph_hops as usize };
            let graph_limit = limit.saturating_mul(10).clamp(20, 1_000);
            let mut seeds = Vec::new();
            let mut seen_seeds: HashSet<GraphNode> = HashSet::new();

            for cue_match in &cue_matches {
                let node = GraphNode::Cue(cue_match.cue.id.clone());
                if seen_seeds.insert(node.clone()) {
                    seeds.push(node);
                }
            }

            for candidate in candidates.values() {
                let node = GraphNode::Note(candidate.note.id.clone());
                if seen_seeds.insert(node.clone()) {
                    seeds.push(node);
                }
            }

            let graph_start = Instant::now();
            let graph_candidates =
                graph_candidates(self.graph.clone(), &seeds, graph_hops, 0.1, graph_limit)
                    .await
                    .map_err(map_core_error)?;
            metrics::record_graph_traversal(
                graph_hops,
                graph_candidates.len(),
                graph_start.elapsed(),
            );

            let reinforcement = EdgeReinforcement::default();
            for candidate in graph_candidates {
                let note_id = candidate.note_id.clone();
                let Some(note) = self.fetch_note_for_search(&note_id, &req).await? else {
                    continue;
                };
                if let Some(edge_id) = candidate.edge_ids.last() {
                    let edge_record =
                        self.storage.get_edge(edge_id).await.map_err(map_sqlite_error)?;
                    if let Some(edge_record) = edge_record {
                        let mut edge = edge_from_record(edge_record).map_err(map_core_error)?;
                        reinforcement.reinforce(&mut edge, candidate.depth);
                        self.storage
                            .update_edge(&edge_to_record(&edge).map_err(map_core_error)?)
                            .await
                            .map_err(map_sqlite_error)?;
                    }
                }
                let entry = candidates.entry(note_id).or_insert(SearchCandidate {
                    note,
                    matched_cues: Vec::new(),
                    keyword_score: None,
                    graph_score: None,
                    snippet: None,
                    score: 0.0,
                });
                let existing = entry.graph_score.unwrap_or(0.0);
                if candidate.score > existing {
                    entry.graph_score = Some(candidate.score);
                }
            }
        }

        let now = Utc::now();
        let weights = SearchWeights::default();
        let mut results: Vec<SearchCandidate> = candidates
            .into_values()
            .map(|mut candidate| {
                let cue_score = best_cue_score(&candidate.matched_cues);
                let keyword_score = candidate.keyword_score.unwrap_or(0.0);
                let graph_score = candidate.graph_score.unwrap_or(0.0);
                let recency = recency_score(&candidate.note, now);
                let confidence = confidence_score(&candidate.note);
                candidate.score =
                    rank_score(cue_score, keyword_score, graph_score, recency, confidence, weights);
                candidate
            })
            .collect();

        results.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(Ordering::Equal)
                .then_with(|| a.note.id.as_str().cmp(b.note.id.as_str()))
        });
        results.truncate(limit);

        let proto_results: Vec<proto::SearchResult> = results
            .into_iter()
            .map(|candidate| proto::SearchResult {
                note: Some(note_to_proto(&candidate.note)),
                score: candidate.score,
                matched_cues: candidate
                    .matched_cues
                    .iter()
                    .map(|matched| cue_to_proto(&matched.cue))
                    .collect(),
            })
            .collect();

        metrics::record_search(start.elapsed(), proto_results.len());
        Ok(Response::new(proto::SearchResponse { results: proto_results }))
    }

    async fn add_edge(
        &self,
        request: Request<proto::AddEdgeRequest>,
    ) -> Result<Response<proto::Edge>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.from_id, "from_id")?;
        Self::validate_required(&req.to_id, "to_id")?;

        let from_type = node_type_from_proto(req.from_type)?;
        let to_type = node_type_from_proto(req.to_type)?;
        let edge_type = edge_type_from_proto(req.edge_type)?;

        let mut edge = Edge::new(req.from_id, from_type, req.to_id, to_type, edge_type);
        if let Some(strength) = req.strength {
            edge.strength = strength.clamp(0.0, 1.0);
        }

        self.storage
            .insert_edge(&edge_to_record(&edge).map_err(map_core_error)?)
            .await
            .map_err(map_sqlite_error)?;

        Ok(Response::new(edge_to_proto(&edge)))
    }

    async fn neighbors(
        &self,
        request: Request<proto::NeighborsRequest>,
    ) -> Result<Response<proto::NeighborsResponse>, Status> {
        let req = request.into_inner();
        Self::validate_required(&req.node_id, "node_id")?;

        let node_type = node_type_from_proto(req.node_type)?;
        let limit = if req.limit == 0 { 20 } else { req.limit as usize };
        let edge_type_filter = match req.edge_type {
            Some(edge_type) => Some(edge_type_from_proto(edge_type)?),
            None => None,
        };

        let mut neighbors = self
            .graph
            .neighbors(&req.node_id, node_type.as_str(), Direction::Both, limit)
            .await
            .map_err(map_plugin_error)?;

        if let Some(edge_type) = &edge_type_filter {
            neighbors
                .retain(|neighbor| neighbor.edge_type.eq_ignore_ascii_case(edge_type.as_str()));
        }

        let mut results = Vec::new();
        for neighbor in neighbors {
            let edge_record =
                self.storage.get_edge(&neighbor.edge_id).await.map_err(map_sqlite_error)?;
            let Some(edge_record) = edge_record else {
                continue;
            };
            let edge = edge_from_record(edge_record).map_err(map_core_error)?;
            let neighbor_node_type =
                neighbor.node_type.parse::<NodeType>().map_err(map_core_error)?;

            results.push(proto::NeighborResult {
                node_id: neighbor.node_id,
                node_type: node_type_to_proto(neighbor_node_type),
                edge: Some(edge_to_proto(&edge)),
            });
        }

        Ok(Response::new(proto::NeighborsResponse { neighbors: results }))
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
        let location = proto::NoteLocation::try_from(location)
            .map_err(|_| Status::invalid_argument("invalid note location"))?;
        match location {
            proto::NoteLocation::Unspecified => {}
            proto::NoteLocation::Working => {
                if note.location != NoteLocation::Working {
                    return Ok(false);
                }
            }
            proto::NoteLocation::Archive => {
                if note.location != NoteLocation::Archive {
                    return Ok(false);
                }
            }
            proto::NoteLocation::Vault => {
                if note.location != NoteLocation::Vault {
                    return Ok(false);
                }
            }
        }
    }

    if let Some(min_confidence) = req.min_confidence
        && note.confidence < min_confidence
    {
        return Ok(false);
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
            NoteLocation::Working => proto::NoteLocation::Working as i32,
            NoteLocation::Archive => proto::NoteLocation::Archive as i32,
            NoteLocation::Vault => proto::NoteLocation::Vault as i32,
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

fn edge_to_proto(edge: &Edge) -> proto::Edge {
    proto::Edge {
        id: Some(proto::EdgeId { value: edge.id.to_string() }),
        from_id: edge.from_id.clone(),
        to_id: edge.to_id.clone(),
        from_type: node_type_to_proto(edge.from_type),
        to_type: node_type_to_proto(edge.to_type),
        edge_type: edge_type_to_proto(edge.edge_type),
        strength: edge.strength,
        created_at: Some(timestamp_from_datetime(edge.created_at)),
        last_reinforced: Some(timestamp_from_datetime(edge.last_reinforced)),
        access_count: edge.access_count,
    }
}

fn evidence_to_proto(evidence: &brains_core::Evidence) -> proto::Evidence {
    let kind = match &evidence.kind {
        brains_core::EvidenceKind::GitCommit { .. } => proto::EvidenceKind::GitCommit as i32,
        brains_core::EvidenceKind::File { .. } => proto::EvidenceKind::File as i32,
        brains_core::EvidenceKind::Url { .. } => proto::EvidenceKind::Url as i32,
        brains_core::EvidenceKind::Code { .. } => proto::EvidenceKind::Code as i32,
        brains_core::EvidenceKind::Terminal { .. } => proto::EvidenceKind::Terminal as i32,
    };

    proto::Evidence {
        id: Some(proto::EvidenceId { value: evidence.id.to_string() }),
        kind,
        reference: evidence.reference.clone(),
        content_hash: evidence.content_hash.clone(),
        validated: evidence.validated,
        last_checked: evidence.last_checked.map(timestamp_from_datetime),
        validation_failures: evidence.validation_failures,
    }
}

fn evidence_from_input(note_id: &NoteId, input: &proto::EvidenceInput) -> Result<Evidence, Status> {
    let kind = proto::EvidenceKind::try_from(input.kind)
        .map_err(|_| Status::invalid_argument("invalid evidence kind"))?;
    if kind == proto::EvidenceKind::Unspecified {
        return Err(Status::invalid_argument("evidence kind is required"));
    }

    let reference = normalize_evidence_reference(kind, input.reference.as_str())?;
    Evidence::from_reference(note_id.clone(), reference).map_err(map_core_error)
}

fn normalize_evidence_reference(
    kind: proto::EvidenceKind,
    reference: &str,
) -> Result<String, Status> {
    let reference = reference.trim();
    if reference.is_empty() {
        return Err(Status::invalid_argument("reference is required"));
    }

    let normalized = match kind {
        proto::EvidenceKind::GitCommit => prefix_reference("git", reference),
        proto::EvidenceKind::File => prefix_reference("file", reference),
        proto::EvidenceKind::Url => prefix_reference("url", reference),
        proto::EvidenceKind::Code => {
            return Err(Status::unimplemented("code evidence is not supported yet"));
        }
        proto::EvidenceKind::Terminal => {
            return Err(Status::unimplemented("terminal evidence is not supported yet"));
        }
        proto::EvidenceKind::Unspecified => {
            return Err(Status::invalid_argument("evidence kind is required"));
        }
    };

    Ok(normalized)
}

fn prefix_reference(prefix: &str, reference: &str) -> String {
    let expected = format!("{prefix}:");
    if reference.starts_with(&expected) {
        reference.to_string()
    } else {
        format!("{prefix}:{reference}")
    }
}

async fn validate_evidence_now(evidence: &mut Evidence) -> Result<(), Status> {
    let git_resolver = GitEvidenceResolver::new(default_git_repo_path());
    let file_resolver = FileEvidenceResolver;
    let url_resolver = UrlEvidenceResolver::default();

    let validation = match evidence.kind {
        EvidenceKind::GitCommit { .. } => git_resolver.validate(&evidence.reference).await,
        EvidenceKind::File { .. } => file_resolver.validate(&evidence.reference).await,
        EvidenceKind::Url { .. } => url_resolver.validate(&evidence.reference).await,
        _ => return Err(Status::unimplemented("evidence kind is not supported yet")),
    };

    match validation {
        Ok(result) => {
            metrics::record_evidence_validation(result.valid, evidence.kind.kind_str());
            if result.valid {
                evidence.mark_validated(result.content_hash);
            } else {
                evidence.content_hash = result.content_hash;
                evidence.record_failure();
            }
        }
        Err(error) => {
            metrics::record_evidence_validation(false, evidence.kind.kind_str());
            tracing::warn!("evidence validation error: {error}");
            evidence.record_failure();
        }
    }

    Ok(())
}

fn default_git_repo_path() -> Option<PathBuf> {
    std::env::var("BRAINS_GIT_REPO").ok().map(PathBuf::from)
}

fn node_type_from_proto(value: i32) -> Result<NodeType, Status> {
    let parsed = proto::NodeType::try_from(value)
        .map_err(|_| Status::invalid_argument("invalid node type"))?;
    match parsed {
        proto::NodeType::Unspecified => Err(Status::invalid_argument("node type is required")),
        proto::NodeType::Cue => Ok(NodeType::Cue),
        proto::NodeType::Note => Ok(NodeType::Note),
    }
}

fn edge_type_from_proto(value: i32) -> Result<EdgeType, Status> {
    let parsed = proto::EdgeType::try_from(value)
        .map_err(|_| Status::invalid_argument("invalid edge type"))?;
    match parsed {
        proto::EdgeType::Unspecified => Err(Status::invalid_argument("edge type is required")),
        proto::EdgeType::RelatedTo => Ok(EdgeType::RelatedTo),
        proto::EdgeType::SolvedBy => Ok(EdgeType::SolvedBy),
        proto::EdgeType::CausedBy => Ok(EdgeType::CausedBy),
        proto::EdgeType::DependsOn => Ok(EdgeType::DependsOn),
        proto::EdgeType::LeadsTo => Ok(EdgeType::LeadsTo),
        proto::EdgeType::Contradicts => Ok(EdgeType::Contradicts),
    }
}

fn node_type_to_proto(node_type: NodeType) -> i32 {
    match node_type {
        NodeType::Cue => proto::NodeType::Cue as i32,
        NodeType::Note => proto::NodeType::Note as i32,
    }
}

fn edge_type_to_proto(edge_type: EdgeType) -> i32 {
    match edge_type {
        EdgeType::RelatedTo => proto::EdgeType::RelatedTo as i32,
        EdgeType::SolvedBy => proto::EdgeType::SolvedBy as i32,
        EdgeType::CausedBy => proto::EdgeType::CausedBy as i32,
        EdgeType::DependsOn => proto::EdgeType::DependsOn as i32,
        EdgeType::LeadsTo => proto::EdgeType::LeadsTo as i32,
        EdgeType::Contradicts => proto::EdgeType::Contradicts as i32,
    }
}

fn timestamp_from_datetime(datetime: DateTime<Utc>) -> Timestamp {
    let nanos = i32::try_from(datetime.timestamp_subsec_nanos()).unwrap_or(i32::MAX);
    Timestamp { seconds: datetime.timestamp(), nanos }
}

fn map_sqlite_error(error: SqliteError) -> Status {
    match error {
        SqliteError::NotFound(message) => Status::not_found(message),
        SqliteError::AlreadyExists(message) => Status::already_exists(message),
        SqliteError::Json(message) => Status::invalid_argument(message.to_string()),
        SqliteError::Database(message) => Status::internal(message.to_string()),
        SqliteError::Migration(message) | SqliteError::TaskJoin(message) => {
            Status::internal(message)
        }
        SqliteError::Io(message) => Status::internal(message.to_string()),
    }
}

fn map_plugin_error(error: PluginError) -> Status {
    match error {
        PluginError::NotFound(message) => Status::not_found(message),
        PluginError::AlreadyExists(message) => Status::already_exists(message),
        PluginError::InvalidInput(message) => Status::invalid_argument(message),
        PluginError::Connection(message)
        | PluginError::Query(message)
        | PluginError::Internal(message) => Status::internal(message),
        PluginError::Io(message) => Status::internal(message.to_string()),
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
