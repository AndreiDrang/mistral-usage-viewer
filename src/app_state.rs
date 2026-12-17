use chrono::{DateTime, Utc};

use crate::{
    billing_sync::{BillingSyncOutcome, EndpointResult},
    local_usage::LocalUsageState,
    mistral::{
        models::billing::{BudgetResponse, Subscription},
        ApiCredentials, MistralError,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapabilityStatus {
    NotConfigured,
    Checking,
    Available,
    Unauthorized,
    Forbidden,
    Unsupported,
    Failed,
}

impl CapabilityStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::NotConfigured => "Not configured",
            Self::Checking => "Checking",
            Self::Available => "Available",
            Self::Unauthorized => "Unauthorized",
            Self::Forbidden => "Forbidden",
            Self::Unsupported => "Unsupported",
            Self::Failed => "Failed",
        }
    }

    fn from_error(error: &MistralError) -> Self {
        match error {
            MistralError::Unauthorized => Self::Unauthorized,
            MistralError::Forbidden => Self::Forbidden,
            MistralError::UnsupportedEndpoint => Self::Unsupported,
            _ => Self::Failed,
        }
    }
}

#[derive(Debug, Clone)]
pub struct EndpointState<T> {
    pub status: CapabilityStatus,
    pub data: Option<T>,
    pub fetched_at: Option<DateTime<Utc>>,
    pub error: Option<String>,
    pub stale: bool,
}

impl<T> Default for EndpointState<T> {
    fn default() -> Self {
        Self {
            status: CapabilityStatus::NotConfigured,
            data: None,
            fetched_at: None,
            error: None,
            stale: false,
        }
    }
}

#[derive(Default)]
pub struct BillingState {
    pub subscription: EndpointState<Subscription>,
    pub budget: EndpointState<BudgetResponse>,
    pub generation_id: u64,
    pub running_generation: Option<u64>,
}

impl BillingState {
    pub fn begin_refresh(&mut self) -> Option<u64> {
        if self.running_generation.is_some() {
            return None;
        }
        self.generation_id = self.generation_id.wrapping_add(1);
        let generation_id = self.generation_id;
        self.running_generation = Some(generation_id);
        begin_endpoint(&mut self.subscription);
        begin_endpoint(&mut self.budget);
        Some(generation_id)
    }

    pub fn apply_outcome(&mut self, outcome: BillingSyncOutcome) -> bool {
        if self.running_generation != Some(outcome.generation_id) {
            return false;
        }
        self.running_generation = None;
        if self.generation_id != outcome.generation_id {
            return false;
        }
        apply_endpoint(&mut self.subscription, outcome.subscription);
        apply_endpoint(&mut self.budget, outcome.budget);
        true
    }

    pub fn invalidate(&mut self) {
        self.generation_id = self.generation_id.wrapping_add(1);
        self.subscription = EndpointState::default();
        self.budget = EndpointState::default();
    }

    pub fn is_refreshing(&self) -> bool {
        self.running_generation.is_some()
    }
}

fn begin_endpoint<T>(state: &mut EndpointState<T>) {
    state.status = CapabilityStatus::Checking;
    state.error = None;
    state.stale = state.data.is_some();
}

fn apply_endpoint<T>(state: &mut EndpointState<T>, result: EndpointResult<T>) {
    match result.result {
        Ok(data) => {
            state.data = Some(data);
            state.fetched_at = result.fetched_at;
            state.status = CapabilityStatus::Available;
            state.error = None;
            state.stale = false;
        }
        Err(error) => {
            state.status = CapabilityStatus::from_error(&error);
            state.error = Some(error.to_string());
            state.stale = state.data.is_some();
        }
    }
}

#[derive(Default)]
pub struct UiState {
    pub billing_notice: Option<String>,
    pub import_in_progress: bool,
    pub import_notice: Option<String>,
    pub pricing_notice: Option<String>,
}

#[derive(Default)]
pub struct AppState {
    pub api_credentials: Option<ApiCredentials>,
    pub billing: BillingState,
    pub local_usage: LocalUsageState,
    pub ui: UiState,
}

impl AppState {
    pub fn set_api_credentials(&mut self, credentials: Option<ApiCredentials>) -> bool {
        if self.api_credentials == credentials {
            return false;
        }
        self.api_credentials = credentials;
        self.billing.invalidate();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mistral::models::billing::{BudgetResponse, Subscription};

    fn subscription(plan: &str) -> Subscription {
        Subscription {
            enterprise: None,
            plan_name: Some(plan.to_owned()),
            payg_enabled: None,
            vibe_payg_enabled: None,
        }
    }

    fn outcome(generation_id: u64, plan: &str, budget_error: bool) -> BillingSyncOutcome {
        BillingSyncOutcome {
            generation_id,
            subscription: EndpointResult::success(subscription(plan)),
            budget: if budget_error {
                EndpointResult::failure(MistralError::Forbidden)
            } else {
                EndpointResult::success(BudgetResponse {
                    api_budget: None,
                    vibe_budget: None,
                })
            },
        }
    }

    #[test]
    fn partial_results_and_stale_data_are_preserved() {
        let mut state = BillingState::default();
        let generation = state.begin_refresh().unwrap();
        assert!(state.apply_outcome(outcome(generation, "TEAM", false)));
        assert_eq!(
            state
                .subscription
                .data
                .as_ref()
                .unwrap()
                .plan_name
                .as_deref(),
            Some("TEAM")
        );

        let generation = state.begin_refresh().unwrap();
        assert!(state.apply_outcome(outcome(generation, "NEW", true)));
        assert_eq!(state.budget.status, CapabilityStatus::Forbidden);
        assert_eq!(
            state
                .subscription
                .data
                .as_ref()
                .unwrap()
                .plan_name
                .as_deref(),
            Some("NEW")
        );

        let generation = state.begin_refresh().unwrap();
        let mut failed = outcome(generation, "IGNORED", true);
        failed.subscription = EndpointResult::failure(MistralError::Timeout);
        assert!(state.apply_outcome(failed));
        assert!(state.subscription.stale);
        assert_eq!(
            state
                .subscription
                .data
                .as_ref()
                .unwrap()
                .plan_name
                .as_deref(),
            Some("NEW")
        );
    }

    #[test]
    fn old_generation_cannot_overwrite_a_new_refresh() {
        let mut state = BillingState::default();
        let old_generation = state.begin_refresh().unwrap();
        state.invalidate();
        assert!(state.begin_refresh().is_none());
        assert!(!state.apply_outcome(outcome(old_generation, "OLD", false)));
        let new_generation = state.begin_refresh().unwrap();
        assert!(state.apply_outcome(outcome(new_generation, "NEW", false)));
        assert_eq!(
            state
                .subscription
                .data
                .as_ref()
                .unwrap()
                .plan_name
                .as_deref(),
            Some("NEW")
        );
    }

    #[test]
    fn credential_change_invalidates_only_billing() {
        let mut state = AppState::default();
        state
            .local_usage
            .import_json(r#"{"id":"one","usage":{"total_tokens":1}}"#, Utc::now())
            .unwrap();
        state.set_api_credentials(Some(ApiCredentials::new("first-key")));
        state.billing.subscription.data = Some(subscription("TEAM"));
        state.set_api_credentials(Some(ApiCredentials::new("second-key")));
        assert!(state.billing.subscription.data.is_none());
        assert_eq!(state.local_usage.events.len(), 1);
    }
}
