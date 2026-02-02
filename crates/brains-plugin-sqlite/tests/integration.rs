use brains_plugin_sqlite::SqliteStorage;
use brains_plugin_traits::{CueRecord, EdgeRecord, NoteRecord};
use chrono::Utc;
use std::sync::Arc;

fn test_note(id: &str, content: &str) -> NoteRecord {
    let now = Utc::now().timestamp();
    NoteRecord {
        id: id.to_string(),
        content: content.to_string(),
        summary: None,
        context_id: "test".to_string(),
        location: "working".to_string(),
        confidence: 0.5,
        metadata_json: "{}".to_string(),
        created_at: now,
        updated_at: now,
        last_accessed: now,
        access_count: 0,
    }
}

fn test_cue(id: &str, text: &str) -> CueRecord {
    let now = Utc::now().timestamp();
    CueRecord {
        id: id.to_string(),
        text: text.to_string(),
        canonical: true,
        confidence: 0.5,
        created_at: now,
        last_accessed: now,
        access_count: 0,
    }
}

fn test_edge(id: &str, from_id: &str, to_id: &str) -> EdgeRecord {
    let now = Utc::now().timestamp();
    EdgeRecord {
        id: id.to_string(),
        from_id: from_id.to_string(),
        to_id: to_id.to_string(),
        from_type: "cue".to_string(),
        to_type: "note".to_string(),
        edge_type: "related_to".to_string(),
        strength: 0.5,
        created_at: now,
        last_reinforced: now,
        access_count: 0,
    }
}

#[tokio::test]
async fn note_crud_roundtrip() {
    let storage = SqliteStorage::in_memory().expect("in-memory db");
    storage.init().expect("init migrations");

    let mut note = test_note("note_1", "hello");
    storage.insert_note(&note).await.expect("insert note");

    let fetched = storage.get_note("note_1").await.expect("get note");
    assert!(fetched.is_some());
    assert_eq!(fetched.unwrap().content, "hello");

    note.content = "updated".to_string();
    storage.update_note(&note).await.expect("update note");

    let fetched = storage.get_note("note_1").await.expect("get note");
    assert_eq!(fetched.unwrap().content, "updated");

    let notes = storage.list_notes(10, 0).await.expect("list notes");
    assert_eq!(notes.len(), 1);

    storage.delete_note("note_1").await.expect("delete note");
    let fetched = storage.get_note("note_1").await.expect("get note");
    assert!(fetched.is_none());
}

#[tokio::test]
async fn cue_crud_and_aliases() {
    let storage = SqliteStorage::in_memory().expect("in-memory db");
    storage.init().expect("init migrations");

    let mut cue = test_cue("cue_1", "auth-error");
    storage.insert_cue(&cue).await.expect("insert cue");

    let fetched = storage.get_cue("cue_1").await.expect("get cue");
    assert!(fetched.is_some());
    assert_eq!(fetched.unwrap().text, "auth-error");

    cue.text = "auth-failure".to_string();
    storage.update_cue(&cue).await.expect("update cue");

    let fetched = storage.get_cue_by_text("auth-failure")
        .await
        .expect("get cue by text");
    assert!(fetched.is_some());

    storage
        .add_cue_alias("cue_1", "login-bug")
        .await
        .expect("add alias");
    let aliases = storage
        .get_cue_aliases("cue_1")
        .await
        .expect("get aliases");
    assert_eq!(aliases, vec!["login-bug".to_string()]);

    let alias_lookup = storage
        .find_cue_by_alias("login-bug")
        .await
        .expect("find by alias");
    assert_eq!(alias_lookup.as_deref(), Some("cue_1"));
}

#[tokio::test]
async fn cue_note_linking_and_cascade() {
    let storage = SqliteStorage::in_memory().expect("in-memory db");
    storage.init().expect("init migrations");

    let note = test_note("note_1", "note");
    let cue = test_cue("cue_1", "cue");

    storage.insert_note(&note).await.expect("insert note");
    storage.insert_cue(&cue).await.expect("insert cue");

    storage
        .link_cue_note("cue_1", "note_1")
        .await
        .expect("link cue note");

    let notes = storage
        .get_notes_for_cue("cue_1")
        .await
        .expect("notes for cue");
    assert_eq!(notes, vec!["note_1".to_string()]);

    let cues = storage
        .get_cues_for_note("note_1")
        .await
        .expect("cues for note");
    assert_eq!(cues, vec!["cue_1".to_string()]);

    storage.delete_cue("cue_1").await.expect("delete cue");

    let cues = storage
        .get_cues_for_note("note_1")
        .await
        .expect("cues for note after delete");
    assert!(cues.is_empty());
}

#[tokio::test]
async fn edge_crud_roundtrip() {
    let storage = SqliteStorage::in_memory().expect("in-memory db");
    storage.init().expect("init migrations");

    let mut edge = test_edge("edge_1", "cue_1", "note_1");
    storage.insert_edge(&edge).await.expect("insert edge");

    let fetched = storage.get_edge("edge_1").await.expect("get edge");
    assert!(fetched.is_some());
    assert_eq!(fetched.unwrap().edge_type, "related_to");

    edge.strength = 0.9;
    storage.update_edge(&edge).await.expect("update edge");

    let fetched = storage.get_edge("edge_1").await.expect("get edge");
    assert_eq!(fetched.unwrap().strength, 0.9);

    storage.delete_edge("edge_1").await.expect("delete edge");
    let fetched = storage.get_edge("edge_1").await.expect("get edge");
    assert!(fetched.is_none());
}

#[tokio::test]
async fn concurrent_note_inserts() {
    let storage = Arc::new(SqliteStorage::in_memory().expect("in-memory db"));
    storage.init().expect("init migrations");

    let mut handles = Vec::new();
    for i in 0..10 {
        let storage = Arc::clone(&storage);
        handles.push(tokio::spawn(async move {
            let note = test_note(&format!("note_{i}"), "content");
            storage.insert_note(&note).await
        }));
    }

    for handle in handles {
        handle.await.expect("join").expect("insert");
    }

    let notes = storage.list_notes(100, 0).await.expect("list notes");
    assert_eq!(notes.len(), 10);
}
