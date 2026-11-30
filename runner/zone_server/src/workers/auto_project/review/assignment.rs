use crate::db::tasks::TaskRow;

/// What the change under review was asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Assignment<'a> {
    pub title: &'a str,
    pub description: &'a str,
    pub criteria: Option<&'a str>,
}

impl<'a> From<&'a TaskRow> for Assignment<'a> {
    fn from(task: &'a TaskRow) -> Self {
        Self {
            title: &task.title,
            description: &task.description,
            criteria: task.acceptance_criteria.as_deref(),
        }
    }
}
