use uuid::Uuid;

/// A stored file whose chunks have no embeddings yet
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unembedded {
    pub id: Uuid,
    pub uri: String,
}
