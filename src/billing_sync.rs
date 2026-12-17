use std::{sync::mpsc::Sender, thread};

use chrono::{DateTime, Utc};

use crate::mistral::{
    endpoints::billing::DEFAULT_TIMEOUT,
    models::billing::{BudgetResponse, Subscription},
    transport::HttpTransport,
    ApiCredentials, BillingApi, MistralError, ReqwestTransport,
};

#[derive(Debug, Clone)]
pub struct EndpointResult<T> {
    pub result: Result<T, MistralError>,
    pub fetched_at: Option<DateTime<Utc>>,
}

impl<T> EndpointResult<T> {
    pub fn success(value: T) -> Self {
        Self {
            result: Ok(value),
            fetched_at: Some(Utc::now()),
        }
    }

    pub fn failure(error: MistralError) -> Self {
        Self {
            result: Err(error),
            fetched_at: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BillingSyncOutcome {
    pub generation_id: u64,
    pub subscription: EndpointResult<Subscription>,
    pub budget: EndpointResult<BudgetResponse>,
}

impl BillingSyncOutcome {
    fn from_error(generation_id: u64, error: MistralError) -> Self {
        Self {
            generation_id,
            subscription: EndpointResult::failure(error.clone()),
            budget: EndpointResult::failure(error),
        }
    }
}

pub fn refresh_with_api<T: HttpTransport>(
    api: &BillingApi<T>,
    generation_id: u64,
) -> BillingSyncOutcome {
    let subscription = match api.get_subscription() {
        Ok(value) => EndpointResult::success(value),
        Err(error) => EndpointResult::failure(error),
    };
    let budget = match api.get_budget() {
        Ok(value) => EndpointResult::success(value),
        Err(error) => EndpointResult::failure(error),
    };
    BillingSyncOutcome {
        generation_id,
        subscription,
        budget,
    }
}

pub fn spawn_refresh(
    credentials: ApiCredentials,
    generation_id: u64,
    sender: Sender<BillingSyncOutcome>,
) {
    thread::spawn(move || {
        let outcome = match ReqwestTransport::new(DEFAULT_TIMEOUT) {
            Ok(transport) => {
                let api = BillingApi::new(transport, credentials);
                refresh_with_api(&api, generation_id)
            }
            Err(error) => BillingSyncOutcome::from_error(generation_id, error.into()),
        };
        let _ = sender.send(outcome);
    });
}

#[cfg(test)]
mod tests {
    use std::{
        collections::VecDeque,
        sync::{Arc, Mutex},
    };

    use super::*;
    use crate::mistral::{
        error::TransportError,
        transport::{HttpRequest, HttpResponse},
        ApiCredentials,
    };

    #[derive(Clone, Default)]
    struct FakeTransport {
        responses: Arc<Mutex<VecDeque<Result<HttpResponse, TransportError>>>>,
    }

    impl HttpTransport for FakeTransport {
        fn execute(&self, _request: HttpRequest) -> Result<HttpResponse, TransportError> {
            self.responses.lock().unwrap().pop_front().unwrap()
        }
    }

    fn response(status: u16, body: &str) -> Result<HttpResponse, TransportError> {
        Ok(HttpResponse {
            status,
            body: body.as_bytes().to_vec(),
            retry_after: None,
        })
    }

    #[test]
    fn one_endpoint_failure_does_not_cancel_the_other() {
        let transport = FakeTransport {
            responses: Arc::new(Mutex::new(VecDeque::from(vec![
                response(200, r#"{"plan_name":"TEAM"}"#),
                response(403, "forbidden"),
            ]))),
        };
        let api = BillingApi::new(transport, ApiCredentials::new("api-secret"));
        let outcome = refresh_with_api(&api, 7);
        assert_eq!(outcome.generation_id, 7);
        assert_eq!(
            outcome.subscription.result.unwrap().plan_name.as_deref(),
            Some("TEAM")
        );
        assert_eq!(outcome.budget.result.unwrap_err(), MistralError::Forbidden);
    }
}
