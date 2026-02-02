# brains-sdk

Rust SDK for building Brains plugins.

## Installation

```bash
cargo add brains-sdk --git https://github.com/brains-town/brains
```

## Plugin Types

- **Storage**: Persistence backends (SQLite, Postgres, etc.)
- **KeywordIndex**: Full-text search
- **GraphIndex**: Edge traversal
- **VectorIndex**: Semantic similarity (optional)
- **EvidenceResolver**: Validate evidence references

## Example

```rust
use brains_sdk::prelude::*;

pub struct MyStorage {
    // your storage implementation
}

#[async_trait]
impl Storage for MyStorage {
    async fn insert_note(&self, note: &NoteRecord) -> Result<()> {
        // implement
        Ok(())
    }
    // ... implement other methods
}
```

## Testing

Use the testing utilities for plugin development:

```rust
use brains_sdk::testing::{test_note, test_cue};

#[tokio::test]
async fn test_my_storage() {
    let storage = MyStorage::new();
    let note = test_note("note_1", "test content");
    storage.insert_note(&note).await.unwrap();
}
```

## License

MIT OR Apache-2.0
