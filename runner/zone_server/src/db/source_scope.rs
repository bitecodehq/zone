//! Which sources a chat's retrieval reads.
//!
//! What the person attached comes first and is all the chat sees. Otherwise a
//! chat that belongs to a project reads that project's repository beside the
//! workspace's knowledge base, so a question about the project is answered
//! from its own code rather than from whichever repository ranks highest.
//! Anything else reads the whole workspace.

use sqlx::PgPool;
use uuid::Uuid;

use super::chat_attached_sources;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceScope {
    Attached(Vec<Uuid>),
    Project(Uuid),
    Workspace,
}

impl SourceScope {
    /// The scope of `chat`. A task run has no chat and reads the whole
    /// workspace. A project whose source cannot be read is logged and widened
    /// to the workspace, since the search that follows reads the same
    /// database anyway.
    pub async fn of(pool: &PgPool, chat: Option<Uuid>) -> Self {
        if let Some(attached) = chat_attached_sources::scope(pool, chat).await {
            return Self::Attached(attached);
        }
        let Some(chat) = chat else {
            return Self::Workspace;
        };
        let project = sqlx::query_scalar::<_, Uuid>(
            "SELECT project.source_id \
             FROM chats chat \
             JOIN projects project ON project.id = chat.project_id \
             JOIN sources source ON source.id = project.source_id AND source.is_active = TRUE \
             WHERE chat.id = $1",
        )
        .bind(chat)
        .fetch_optional(pool)
        .await;
        match project {
            Ok(Some(source)) => Self::Project(source),
            Ok(None) => Self::Workspace,
            Err(error) => {
                tracing::warn!(%error, chat_id = %chat, "The chat's project source could not be read");
                Self::Workspace
            }
        }
    }

    /// The sources a search is confined to, or none for the whole workspace.
    pub fn sources(&self) -> Option<Vec<Uuid>> {
        match self {
            Self::Attached(sources) => Some(sources.clone()),
            Self::Project(source) => Some(vec![*source]),
            Self::Workspace => None,
        }
    }

    /// Whether the workspace's knowledge base is searched too. Attaching
    /// sources is the person narrowing the chat to them, so it is not.
    pub fn reads_knowledge(&self) -> bool {
        !matches!(self, Self::Attached(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_attachment_leaves_the_knowledge_base_out() {
        let source = Uuid::new_v4();

        assert!(!SourceScope::Attached(vec![source]).reads_knowledge());
        assert!(SourceScope::Project(source).reads_knowledge());
        assert!(SourceScope::Workspace.reads_knowledge());
    }

    #[test]
    fn a_project_confines_the_search_to_its_source() {
        let source = Uuid::new_v4();

        assert_eq!(SourceScope::Project(source).sources(), Some(vec![source]));
        assert_eq!(
            SourceScope::Attached(vec![source]).sources(),
            Some(vec![source])
        );
        assert_eq!(SourceScope::Workspace.sources(), None);
    }
}
