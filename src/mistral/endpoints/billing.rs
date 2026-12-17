use std::time::Duration;

use super::super::auth::ApiCredentials;
use super::super::transport::{HttpMethod, HttpRequest};

pub const DEFAULT_BASE_URL: &str = "https://api.mistral.ai/v1";
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

pub fn subscription(base_url: &str, credentials: &ApiCredentials) -> HttpRequest {
    request(base_url, "/billing/subscription", credentials)
}

pub fn budget(base_url: &str, credentials: &ApiCredentials) -> HttpRequest {
    request(base_url, "/billing/budget", credentials)
}

fn request(base_url: &str, path: &str, credentials: &ApiCredentials) -> HttpRequest {
    HttpRequest {
        method: HttpMethod::Get,
        url: format!("{}{}", base_url.trim_end_matches('/'), path),
        headers: vec![
            (
                "Authorization".to_owned(),
                format!("Bearer {}", credentials.api_key.expose_secret()),
            ),
            ("Accept".to_owned(), "application/json".to_owned()),
        ],
        body: None,
        timeout: DEFAULT_TIMEOUT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn billing_requests_use_only_the_confirmed_bearer_header() {
        let credentials = ApiCredentials::new("api-secret");
        let request = subscription(DEFAULT_BASE_URL, &credentials);
        assert_eq!(
            request.url,
            "https://api.mistral.ai/v1/billing/subscription"
        );
        assert_eq!(request.method, HttpMethod::Get);
        assert_eq!(request.headers.len(), 2);
        assert!(request
            .headers
            .iter()
            .any(|(name, value)| { name == "Authorization" && value == "Bearer api-secret" }));
        assert!(!request
            .headers
            .iter()
            .any(|(name, _)| name == "DashboardContextAuth"));
        assert!(!format!("{request:?}").contains("api-secret"));
    }
}
