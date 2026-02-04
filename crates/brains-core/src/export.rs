//! Export/import utilities for Brains data.

use crate::{Cue, CueFilter, Edge, Evidence, Note, NoteFilter, Result, Storage};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, BufWriter};

const EXPORT_VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
struct ExportHeader {
    version: u32,
    exported_at: String,
    note_count: usize,
    cue_count: usize,
    edge_count: usize,
    evidence_count: usize,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
enum ExportRecord {
    Note(Note),
    Cue(Cue),
    Edge(Edge),
    Evidence(Evidence),
}

/// Export statistics.
#[derive(Debug, Default)]
pub struct ExportStats {
    pub notes: usize,
    pub cues: usize,
    pub edges: usize,
    pub evidence: usize,
}

/// Import statistics.
#[derive(Debug, Default)]
pub struct ImportStats {
    pub notes: usize,
    pub cues: usize,
    pub edges: usize,
    pub evidence: usize,
    pub skipped: usize,
    pub merged: usize,
    pub replaced: usize,
    pub linked: usize,
}

/// Conflict handling strategy during import.
#[derive(Debug, Clone, Copy)]
pub enum ConflictStrategy {
    Skip,
    Replace,
    Merge,
}

/// Exporter for JSONL format.
pub struct Exporter<S> {
    storage: S,
    page_size: usize,
}

impl<S: Storage> Exporter<S> {
    #[must_use]
    pub fn new(storage: S) -> Self {
        Self { storage, page_size: 500 }
    }

    #[must_use]
    pub fn with_page_size(mut self, page_size: usize) -> Self {
        self.page_size = page_size.max(1);
        self
    }

    /// Export all data to a JSONL file.
    ///
    /// # Errors
    /// Returns an error if storage or file IO fails.
    pub async fn export(&self, path: impl AsRef<Path>) -> Result<ExportStats> {
        let counts = self.count_records().await?;

        let file = tokio::fs::File::create(path.as_ref())
            .await
            .map_err(|error| crate::Error::Internal(error.to_string()))?;
        let mut writer = BufWriter::new(file);

        let header = ExportHeader {
            version: EXPORT_VERSION,
            exported_at: Utc::now().to_rfc3339(),
            note_count: counts.notes,
            cue_count: counts.cues,
            edge_count: counts.edges,
            evidence_count: counts.evidence,
        };

        let header_line = serde_json::to_string(&header)
            .map_err(|error| crate::Error::Internal(error.to_string()))?;
        writer
            .write_all(header_line.as_bytes())
            .await
            .map_err(|error| crate::Error::Internal(error.to_string()))?;
        writer.write_all(b"\n").await.map_err(|error| crate::Error::Internal(error.to_string()))?;

        let mut stats = ExportStats::default();
        self.export_cues(&mut writer, &mut stats).await?;
        self.export_notes(&mut writer, &mut stats).await?;
        self.export_edges(&mut writer, &mut stats).await?;
        self.export_evidence(&mut writer, &mut stats).await?;

        writer.flush().await.map_err(|error| crate::Error::Internal(error.to_string()))?;

        Ok(stats)
    }

    async fn export_notes(
        &self,
        writer: &mut BufWriter<tokio::fs::File>,
        stats: &mut ExportStats,
    ) -> Result<()> {
        let mut offset = 0;
        loop {
            let mut filter = NoteFilter::new();
            filter.limit = self.page_size;
            filter.offset = offset;

            let mut batch = self.storage.list_notes(&filter).await?;
            if batch.is_empty() {
                break;
            }

            for note in &mut batch {
                note.cue_ids = self.storage.get_cues_for_note(note.id.as_str()).await?;
                note.evidence.clear();
            }

            for note in batch {
                self.write_record(writer, ExportRecord::Note(note)).await?;
                stats.notes += 1;
            }

            offset += self.page_size;
        }

        Ok(())
    }

    async fn export_cues(
        &self,
        writer: &mut BufWriter<tokio::fs::File>,
        stats: &mut ExportStats,
    ) -> Result<()> {
        let mut offset = 0;
        loop {
            let mut filter = CueFilter::new();
            filter.limit = self.page_size;
            filter.offset = offset;

            let mut batch = self.storage.list_cues(&filter).await?;
            if batch.is_empty() {
                break;
            }

            for cue in &mut batch {
                cue.aliases = self.storage.get_cue_aliases(cue.id.as_str()).await?;
                cue.note_ids = self.storage.get_notes_for_cue(cue.id.as_str()).await?;
            }

            for cue in batch {
                self.write_record(writer, ExportRecord::Cue(cue)).await?;
                stats.cues += 1;
            }

            offset += self.page_size;
        }

        Ok(())
    }

    async fn export_edges(
        &self,
        writer: &mut BufWriter<tokio::fs::File>,
        stats: &mut ExportStats,
    ) -> Result<()> {
        let mut offset = 0;
        loop {
            let batch = self.storage.list_edges(self.page_size, offset).await?;
            if batch.is_empty() {
                break;
            }

            for edge in batch {
                self.write_record(writer, ExportRecord::Edge(edge)).await?;
                stats.edges += 1;
            }

            offset += self.page_size;
        }

        Ok(())
    }

    async fn export_evidence(
        &self,
        writer: &mut BufWriter<tokio::fs::File>,
        stats: &mut ExportStats,
    ) -> Result<()> {
        let mut offset = 0;
        loop {
            let batch = self.storage.list_evidence(self.page_size, offset).await?;
            if batch.is_empty() {
                break;
            }

            for evidence in batch {
                self.write_record(writer, ExportRecord::Evidence(evidence)).await?;
                stats.evidence += 1;
            }

            offset += self.page_size;
        }

        Ok(())
    }

    async fn write_record(
        &self,
        writer: &mut BufWriter<tokio::fs::File>,
        record: ExportRecord,
    ) -> Result<()> {
        let line = serde_json::to_string(&record)
            .map_err(|error| crate::Error::Internal(error.to_string()))?;
        writer
            .write_all(line.as_bytes())
            .await
            .map_err(|error| crate::Error::Internal(error.to_string()))?;
        writer.write_all(b"\n").await.map_err(|error| crate::Error::Internal(error.to_string()))?;
        Ok(())
    }

    async fn count_records(&self) -> Result<ExportStats> {
        Ok(ExportStats {
            notes: self.count_notes().await?,
            cues: self.count_cues().await?,
            edges: self.count_edges().await?,
            evidence: self.count_evidence().await?,
        })
    }

    async fn count_notes(&self) -> Result<usize> {
        let mut total = 0;
        let mut offset = 0;
        loop {
            let mut filter = NoteFilter::new();
            filter.limit = self.page_size;
            filter.offset = offset;
            let batch = self.storage.list_notes(&filter).await?;
            if batch.is_empty() {
                break;
            }
            total += batch.len();
            offset += self.page_size;
        }
        Ok(total)
    }

    async fn count_cues(&self) -> Result<usize> {
        let mut total = 0;
        let mut offset = 0;
        loop {
            let mut filter = CueFilter::new();
            filter.limit = self.page_size;
            filter.offset = offset;
            let batch = self.storage.list_cues(&filter).await?;
            if batch.is_empty() {
                break;
            }
            total += batch.len();
            offset += self.page_size;
        }
        Ok(total)
    }

    async fn count_edges(&self) -> Result<usize> {
        let mut total = 0;
        let mut offset = 0;
        loop {
            let batch = self.storage.list_edges(self.page_size, offset).await?;
            if batch.is_empty() {
                break;
            }
            total += batch.len();
            offset += self.page_size;
        }
        Ok(total)
    }

    async fn count_evidence(&self) -> Result<usize> {
        let mut total = 0;
        let mut offset = 0;
        loop {
            let batch = self.storage.list_evidence(self.page_size, offset).await?;
            if batch.is_empty() {
                break;
            }
            total += batch.len();
            offset += self.page_size;
        }
        Ok(total)
    }
}

/// Importer for JSONL format.
pub struct Importer<S> {
    storage: S,
    strategy: ConflictStrategy,
}

impl<S: Storage> Importer<S> {
    #[must_use]
    pub fn new(storage: S, strategy: ConflictStrategy) -> Self {
        Self { storage, strategy }
    }

    /// Import data from a JSONL export.
    ///
    /// # Errors
    /// Returns an error if the file is invalid or storage operations fail.
    pub async fn import(&self, path: impl AsRef<Path>) -> Result<ImportStats> {
        let file = tokio::fs::File::open(path.as_ref())
            .await
            .map_err(|error| crate::Error::Internal(error.to_string()))?;
        let mut lines = BufReader::new(file).lines();

        let header_line = lines
            .next_line()
            .await
            .map_err(|error| crate::Error::Internal(error.to_string()))?
            .ok_or_else(|| crate::Error::InvalidInput("export file is empty".to_string()))?;
        let header: ExportHeader = serde_json::from_str(&header_line)
            .map_err(|error| crate::Error::InvalidInput(error.to_string()))?;
        if header.version > EXPORT_VERSION {
            return Err(crate::Error::InvalidInput(format!(
                "unsupported export version {}",
                header.version
            )));
        }

        let mut stats = ImportStats::default();
        let mut pending_links: Vec<(String, String)> = Vec::new();
        let mut pending_edges: Vec<Edge> = Vec::new();
        let mut pending_evidence: Vec<Evidence> = Vec::new();

        while let Some(line) =
            lines.next_line().await.map_err(|error| crate::Error::Internal(error.to_string()))?
        {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }

            let record: ExportRecord = serde_json::from_str(line)
                .map_err(|error| crate::Error::InvalidInput(error.to_string()))?;
            match record {
                ExportRecord::Note(mut note) => {
                    let cue_ids = std::mem::take(&mut note.cue_ids);
                    note.evidence.clear();
                    let note_id = note.id.to_string();
                    self.upsert_note(note, &mut stats).await?;
                    for cue_id in cue_ids {
                        pending_links.push((cue_id.to_string(), note_id.clone()));
                    }
                    stats.notes += 1;
                }
                ExportRecord::Cue(mut cue) => {
                    let aliases = std::mem::take(&mut cue.aliases);
                    let note_ids = std::mem::take(&mut cue.note_ids);
                    let cue_id = cue.id.to_string();
                    self.upsert_cue(cue, &mut stats).await?;
                    for alias in aliases {
                        self.storage.add_cue_alias(&cue_id, &alias).await?;
                    }
                    for note_id in note_ids {
                        pending_links.push((cue_id.clone(), note_id.to_string()));
                    }
                    stats.cues += 1;
                }
                ExportRecord::Edge(edge) => {
                    pending_edges.push(edge);
                }
                ExportRecord::Evidence(evidence) => {
                    pending_evidence.push(evidence);
                }
            }
        }

        for edge in pending_edges {
            self.upsert_edge(edge, &mut stats).await?;
        }

        for evidence in pending_evidence {
            self.upsert_evidence(evidence, &mut stats).await?;
        }

        for (cue_id, note_id) in pending_links {
            if self.storage.link_cue_note(&cue_id, &note_id).await.is_ok() {
                stats.linked += 1;
            }
        }

        Ok(stats)
    }

    async fn upsert_note(&self, note: Note, stats: &mut ImportStats) -> Result<()> {
        let existing = self.storage.get_note(note.id.as_str()).await?;
        match (existing, self.strategy) {
            (Some(current), ConflictStrategy::Skip) => {
                let _ = current;
                stats.skipped += 1;
            }
            (Some(current), ConflictStrategy::Replace) => {
                let _ = current;
                self.storage.update_note(&note).await?;
                stats.replaced += 1;
            }
            (Some(current), ConflictStrategy::Merge) => {
                let merged = merge_note(current, note);
                self.storage.update_note(&merged).await?;
                stats.merged += 1;
            }
            (None, _) => {
                self.storage.insert_note(&note).await?;
            }
        }
        Ok(())
    }

    async fn upsert_cue(&self, cue: Cue, stats: &mut ImportStats) -> Result<()> {
        let existing = self.storage.get_cue(cue.id.as_str()).await?;
        match (existing, self.strategy) {
            (Some(current), ConflictStrategy::Skip) => {
                let _ = current;
                stats.skipped += 1;
            }
            (Some(current), ConflictStrategy::Replace) => {
                let _ = current;
                self.storage.update_cue(&cue).await?;
                stats.replaced += 1;
            }
            (Some(current), ConflictStrategy::Merge) => {
                let merged = merge_cue(current, cue);
                self.storage.update_cue(&merged).await?;
                stats.merged += 1;
            }
            (None, _) => {
                self.storage.insert_cue(&cue).await?;
            }
        }
        Ok(())
    }

    async fn upsert_edge(&self, edge: Edge, stats: &mut ImportStats) -> Result<()> {
        let existing = self.storage.get_edge(edge.id.as_str()).await?;
        match (existing, self.strategy) {
            (Some(current), ConflictStrategy::Skip) => {
                let _ = current;
                stats.skipped += 1;
            }
            (Some(current), ConflictStrategy::Replace) => {
                let _ = current;
                self.storage.update_edge(&edge).await?;
                stats.replaced += 1;
            }
            (Some(current), ConflictStrategy::Merge) => {
                let merged = merge_edge(current, &edge);
                self.storage.update_edge(&merged).await?;
                stats.merged += 1;
            }
            (None, _) => {
                self.storage.insert_edge(&edge).await?;
            }
        }
        stats.edges += 1;
        Ok(())
    }

    async fn upsert_evidence(&self, evidence: Evidence, stats: &mut ImportStats) -> Result<()> {
        let existing = self.storage.get_evidence(evidence.id.as_str()).await?;
        match (existing, self.strategy) {
            (Some(current), ConflictStrategy::Skip) => {
                let _ = current;
                stats.skipped += 1;
            }
            (Some(current), ConflictStrategy::Replace) => {
                let _ = current;
                self.storage.update_evidence(&evidence).await?;
                stats.replaced += 1;
            }
            (Some(current), ConflictStrategy::Merge) => {
                let merged = merge_evidence(current, evidence);
                self.storage.update_evidence(&merged).await?;
                stats.merged += 1;
            }
            (None, _) => {
                self.storage.insert_evidence(&evidence).await?;
            }
        }
        stats.evidence += 1;
        Ok(())
    }
}

fn merge_note(mut current: Note, incoming: Note) -> Note {
    if incoming.updated_at > current.updated_at {
        current.content = incoming.content;
        current.summary = incoming.summary.or(current.summary);
        current.context_id = incoming.context_id;
        current.location = incoming.location;
        current.updated_at = incoming.updated_at;
    }

    if incoming.created_at < current.created_at {
        current.created_at = incoming.created_at;
    }

    current.confidence = current.confidence.max(incoming.confidence);
    current.access_count = current.access_count.max(incoming.access_count);
    current.last_accessed = current.last_accessed.max(incoming.last_accessed);

    for (key, value) in incoming.metadata {
        current.metadata.insert(key, value);
    }

    current
}

fn merge_cue(mut current: Cue, incoming: Cue) -> Cue {
    if incoming.last_accessed > current.last_accessed {
        current.text = incoming.text;
        current.last_accessed = incoming.last_accessed;
    }
    current.confidence = current.confidence.max(incoming.confidence);
    current.access_count = current.access_count.max(incoming.access_count);
    current
}

fn merge_edge(mut current: Edge, incoming: &Edge) -> Edge {
    current.strength = current.strength.max(incoming.strength);
    current.last_reinforced = current.last_reinforced.max(incoming.last_reinforced);
    current.access_count = current.access_count.max(incoming.access_count);
    current
}

fn merge_evidence(mut current: Evidence, incoming: Evidence) -> Evidence {
    current.validated |= incoming.validated;
    current.validation_failures = current.validation_failures.max(incoming.validation_failures);
    if incoming.last_checked > current.last_checked {
        current.last_checked = incoming.last_checked;
    }
    if current.content_hash.is_none() {
        current.content_hash = incoming.content_hash;
    }
    current
}
