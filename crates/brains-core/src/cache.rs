//! Cache helpers for frequently accessed cues.

use crate::{Cue, CueFilter, CueId, Edge, Evidence, Note, NoteFilter, NoteId, Result, Storage};
use async_trait::async_trait;
use moka::future::Cache;
use std::sync::Arc;
use std::time::Duration;

/// Cache statistics snapshot.
#[derive(Debug, Clone)]
pub struct CacheStats {
    pub cue_entries: u64,
    pub cue_note_entries: u64,
}

/// Cache for hot cue lookups.
#[derive(Debug, Clone)]
pub struct CueCache {
    cues: Cache<String, Arc<Cue>>,
    cue_notes: Cache<String, Arc<Vec<NoteId>>>,
}

impl CueCache {
    #[must_use]
    pub fn new(max_capacity: u64) -> Self {
        Self {
            cues: Cache::builder()
                .max_capacity(max_capacity)
                .time_to_live(Duration::from_secs(300))
                .build(),
            cue_notes: Cache::builder()
                .max_capacity(max_capacity.saturating_mul(2))
                .time_to_live(Duration::from_secs(60))
                .build(),
        }
    }

    pub async fn get_cue(&self, key: &str) -> Option<Arc<Cue>> {
        self.cues.get(key).await
    }

    pub async fn put_cue(&self, key: &str, cue: Cue) {
        let arc = Arc::new(cue);
        self.cues.insert(key.to_string(), Arc::clone(&arc)).await;
        if arc.text != key {
            self.cues.insert(arc.text.clone(), arc).await;
        }
    }

    pub async fn invalidate_cue(&self, key: &str) {
        self.cues.invalidate(key).await;
    }

    pub async fn get_notes_for_cue(&self, cue_id: &str) -> Option<Arc<Vec<NoteId>>> {
        self.cue_notes.get(cue_id).await
    }

    pub async fn put_notes_for_cue(&self, cue_id: &str, notes: Vec<NoteId>) {
        self.cue_notes.insert(cue_id.to_string(), Arc::new(notes)).await;
    }

    pub async fn invalidate_cue_notes(&self, cue_id: &str) {
        self.cue_notes.invalidate(cue_id).await;
    }

    #[must_use]
    pub fn stats(&self) -> CacheStats {
        CacheStats {
            cue_entries: self.cues.entry_count(),
            cue_note_entries: self.cue_notes.entry_count(),
        }
    }
}

/// Storage wrapper that caches hot cue lookups.
pub struct CachedStorage<S> {
    inner: S,
    cache: CueCache,
}

impl<S> CachedStorage<S> {
    #[must_use]
    pub fn new(inner: S, cache_size: u64) -> Self {
        Self { inner, cache: CueCache::new(cache_size) }
    }

    #[must_use]
    pub fn cache(&self) -> &CueCache {
        &self.cache
    }
}

#[async_trait]
impl<S: Storage> Storage for CachedStorage<S> {
    async fn insert_note(&self, note: &Note) -> Result<()> {
        self.inner.insert_note(note).await
    }

    async fn get_note(&self, id: &str) -> Result<Option<Note>> {
        self.inner.get_note(id).await
    }

    async fn update_note(&self, note: &Note) -> Result<()> {
        self.inner.update_note(note).await
    }

    async fn delete_note(&self, id: &str) -> Result<()> {
        self.inner.delete_note(id).await
    }

    async fn list_notes(&self, filter: &NoteFilter) -> Result<Vec<Note>> {
        self.inner.list_notes(filter).await
    }

    async fn insert_cue(&self, cue: &Cue) -> Result<()> {
        self.inner.insert_cue(cue).await?;
        self.cache.put_cue(&cue.text, cue.clone()).await;
        Ok(())
    }

    async fn get_cue(&self, id: &str) -> Result<Option<Cue>> {
        self.inner.get_cue(id).await
    }

    async fn get_cue_by_text(&self, text: &str) -> Result<Option<Cue>> {
        if let Some(cached) = self.cache.get_cue(text).await {
            return Ok(Some((*cached).clone()));
        }

        let cue = self.inner.get_cue_by_text(text).await?;
        if let Some(ref cue) = cue {
            self.cache.put_cue(text, cue.clone()).await;
        }
        Ok(cue)
    }

    async fn update_cue(&self, cue: &Cue) -> Result<()> {
        self.inner.update_cue(cue).await?;
        self.cache.invalidate_cue(&cue.text).await;
        self.cache.invalidate_cue_notes(cue.id.as_str()).await;
        Ok(())
    }

    async fn delete_cue(&self, id: &str) -> Result<()> {
        let existing = self.inner.get_cue(id).await?;
        self.inner.delete_cue(id).await?;
        if let Some(cue) = existing {
            self.cache.invalidate_cue(&cue.text).await;
            self.cache.invalidate_cue_notes(cue.id.as_str()).await;
        }
        Ok(())
    }

    async fn list_cues(&self, filter: &CueFilter) -> Result<Vec<Cue>> {
        self.inner.list_cues(filter).await
    }

    async fn add_cue_alias(&self, cue_id: &str, alias: &str) -> Result<()> {
        self.inner.add_cue_alias(cue_id, alias).await?;
        if let Some(cue) = self.inner.get_cue(cue_id).await? {
            self.cache.invalidate_cue(&cue.text).await;
        }
        Ok(())
    }

    async fn get_cue_aliases(&self, cue_id: &str) -> Result<Vec<String>> {
        self.inner.get_cue_aliases(cue_id).await
    }

    async fn get_notes_for_cue(&self, cue_id: &str) -> Result<Vec<NoteId>> {
        if let Some(cached) = self.cache.get_notes_for_cue(cue_id).await {
            return Ok((*cached).clone());
        }

        let notes = self.inner.get_notes_for_cue(cue_id).await?;
        self.cache.put_notes_for_cue(cue_id, notes.clone()).await;
        Ok(notes)
    }

    async fn get_cues_for_note(&self, note_id: &str) -> Result<Vec<CueId>> {
        self.inner.get_cues_for_note(note_id).await
    }

    async fn link_cue_note(&self, cue_id: &str, note_id: &str) -> Result<()> {
        self.inner.link_cue_note(cue_id, note_id).await?;
        self.cache.invalidate_cue_notes(cue_id).await;
        Ok(())
    }

    async fn insert_edge(&self, edge: &Edge) -> Result<()> {
        self.inner.insert_edge(edge).await
    }

    async fn get_edge(&self, id: &str) -> Result<Option<Edge>> {
        self.inner.get_edge(id).await
    }

    async fn update_edge(&self, edge: &Edge) -> Result<()> {
        self.inner.update_edge(edge).await
    }

    async fn delete_edge(&self, id: &str) -> Result<()> {
        self.inner.delete_edge(id).await
    }

    async fn list_edges(&self, limit: usize, offset: usize) -> Result<Vec<Edge>> {
        self.inner.list_edges(limit, offset).await
    }

    async fn insert_evidence(&self, evidence: &Evidence) -> Result<()> {
        self.inner.insert_evidence(evidence).await
    }

    async fn get_evidence(&self, id: &str) -> Result<Option<Evidence>> {
        self.inner.get_evidence(id).await
    }

    async fn update_evidence(&self, evidence: &Evidence) -> Result<()> {
        self.inner.update_evidence(evidence).await
    }

    async fn delete_evidence(&self, id: &str) -> Result<()> {
        self.inner.delete_evidence(id).await
    }

    async fn list_evidence_for_note(&self, note_id: &str) -> Result<Vec<Evidence>> {
        self.inner.list_evidence_for_note(note_id).await
    }

    async fn list_evidence(&self, limit: usize, offset: usize) -> Result<Vec<Evidence>> {
        self.inner.list_evidence(limit, offset).await
    }

    async fn init(&self) -> Result<()> {
        self.inner.init().await
    }

    async fn close(&self) -> Result<()> {
        self.inner.close().await
    }
}
