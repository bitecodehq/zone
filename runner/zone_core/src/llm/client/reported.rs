use std::sync::{Arc, Mutex, PoisonError};

use abnegate_agent_cli::{AgentKind, Occupancy};

/// What a backend last reported of the turn it ran, shared by every clone of the client that ran
/// it: the context a coding agent filled, with the agent that reported it, and the name an
/// endpoint answered under.
#[derive(Debug, Clone, Default)]
pub(super) struct Reported(Arc<Mutex<Latest>>);

#[derive(Debug, Clone, Default)]
struct Latest {
    occupancy: Option<(AgentKind, Occupancy)>,
    answered: Option<String>,
}

impl Reported {
    pub(super) fn record(&self, agent: AgentKind, occupancy: Occupancy) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .occupancy = Some((agent, occupancy));
    }

    pub(super) fn latest(&self) -> Option<(AgentKind, Occupancy)> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .occupancy
    }

    /// Keep `model` as the name the endpoint answered under, unless it is
    /// blank: a server that names no model has reported nothing.
    pub(super) fn answer(&self, model: &str) {
        let model = model.trim();
        if model.is_empty() {
            return;
        }
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .answered = Some(model.to_string());
    }

    pub(super) fn answered(&self) -> Option<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .answered
            .clone()
    }
}
