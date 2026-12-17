use serde::de::DeserializeOwned;

use super::{
    auth::ApiCredentials,
    endpoints::billing::{self, DEFAULT_BASE_URL},
    error::{sanitize_text, MistralError, TransportError},
    models::billing::{BudgetResponse, Subscription},
    transport::{HttpRequest, HttpResponse, HttpTransport},
};

pub struct BillingApi<T> {
    transport: T,
    credentials: ApiCredentials,
    base_url: String,
}

impl<T: HttpTransport> BillingApi<T> {
    pub fn new(transport: T, credentials: ApiCredentials) -> Self {
        Self {
            transport,
            credentials,
            base_url: DEFAULT_BASE_URL.to_owned(),
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    pub fn get_subscription(&self) -> Result<Subscription, MistralError> {
        let secrets = self.secrets();
        let request = billing::subscription(&self.base_url, &self.credentials);
        let response = self.execute(request, &secrets)?;
        Self::decode(response, &secrets)
    }

    pub fn get_budget(&self) -> Result<BudgetResponse, MistralError> {
        let secrets = self.secrets();
        let request = billing::budget(&self.base_url, &self.credentials);
        let response = self.execute(request, &secrets)?;
        Self::decode(response, &secrets)
    }

    fn secrets(&self) -> [&str; 1] {
        [self.credentials.api_key.expose_secret()]
    }

    fn execute(
        &self,
        request: HttpRequest,
        secrets: &[&str],
    ) -> Result<HttpResponse, MistralError> {
        self.transport
            .execute(request)
            .map_err(|error| match error {
                TransportError::Timeout => MistralError::Timeout,
                TransportError::Message(message) => MistralError::Transport(
                    TransportError::Message(sanitize_text(&message, secrets)),
                ),
            })
    }

    fn decode<R: DeserializeOwned>(
        response: HttpResponse,
        secrets: &[&str],
    ) -> Result<R, MistralError> {
        if !(200..300).contains(&response.status) {
            return Err(MistralError::for_status(
                response.status,
                &response.body,
                response.retry_after,
                secrets,
            ));
        }
        serde_json::from_slice(&response.body)
            .map_err(|error| MistralError::InvalidResponse(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::VecDeque,
        sync::{Arc, Mutex},
    };

    use super::*;
    use crate::mistral::transport::HttpMethod;

    #[derive(Clone, Default)]
    struct FakeTransport {
        requests: Arc<Mutex<Vec<HttpRequest>>>,
        responses: Arc<Mutex<VecDeque<Result<HttpResponse, TransportError>>>>,
    }

    impl FakeTransport {
        fn with_responses(responses: Vec<Result<HttpResponse, TransportError>>) -> Self {
            Self {
                requests: Arc::new(Mutex::new(Vec::new())),
                responses: Arc::new(Mutex::new(responses.into())),
            }
        }
    }

    impl HttpTransport for FakeTransport {
        fn execute(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
            self.requests.lock().unwrap().push(request);
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Err(TransportError::Message("no fake response".to_owned())))
        }
    }

    fn response(status: u16, body: &str) -> Result<HttpResponse, TransportError> {
        Ok(HttpResponse {
            status,
            body: body.as_bytes().to_vec(),
            retry_after: None,
        })
    }

    fn credentials() -> ApiCredentials {
        ApiCredentials::new("api-secret")
    }

    #[test]
    fn facade_uses_billing_endpoints_and_decodes_responses() {
        let transport = FakeTransport::with_responses(vec![
            response(200, r#"{"plan_name":"TEAM","payg_enabled":"true"}"#),
            response(200, r#"{"api_budget":{"initial_budget":"10"}}"#),
        ]);
        let api = BillingApi::new(transport.clone(), credentials());
        assert_eq!(
            api.get_subscription().unwrap().plan_name.as_deref(),
            Some("TEAM")
        );
        assert!(api.get_budget().unwrap().api_budget.is_some());
        let requests = transport.requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].method, HttpMethod::Get);
        assert!(requests[0].url.ends_with("/v1/billing/subscription"));
        assert!(requests[1].url.ends_with("/v1/billing/budget"));
    }

    #[test]
    fn errors_are_mapped_without_leaking_credentials() {
        let transport = FakeTransport::with_responses(vec![response(400, "api-secret")]);
        let api = BillingApi::new(transport, credentials());
        let error = api.get_subscription().unwrap_err();
        let message = error.to_string();
        assert!(!message.contains("api-secret"));
        assert!(message.contains("[redacted]"));
    }

    #[test]
    fn rate_limit_preserves_retry_after() {
        let transport = FakeTransport::with_responses(vec![Ok(HttpResponse {
            status: 429,
            body: Vec::new(),
            retry_after: Some("17".to_owned()),
        })]);
        let api = BillingApi::new(transport, credentials());
        assert_eq!(
            api.get_budget().unwrap_err(),
            MistralError::RateLimited {
                retry_after: Some("17".to_owned())
            }
        );
    }
}
