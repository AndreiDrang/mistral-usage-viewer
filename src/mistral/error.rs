use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    Timeout,
    Message(String),
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Timeout => write!(f, "request timed out"),
            Self::Message(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for TransportError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MistralError {
    Transport(TransportError),
    Timeout,
    Unauthorized,
    Forbidden,
    UnsupportedEndpoint,
    RateLimited { retry_after: Option<String> },
    BadRequest(String),
    ServerError(u16),
    InvalidResponse(String),
    UnsupportedUsageFormat(String),
}

impl MistralError {
    pub(crate) fn for_status(
        status: u16,
        body: &[u8],
        retry_after: Option<String>,
        secrets: &[&str],
    ) -> Self {
        match status {
            401 => Self::Unauthorized,
            403 => Self::Forbidden,
            404 => Self::UnsupportedEndpoint,
            429 => Self::RateLimited { retry_after },
            400..=499 => Self::BadRequest(sanitize_body(body, secrets)),
            500..=599 => Self::ServerError(status),
            _ => Self::InvalidResponse(format!("unexpected HTTP status {status}")),
        }
    }
}

impl From<TransportError> for MistralError {
    fn from(error: TransportError) -> Self {
        match error {
            TransportError::Timeout => Self::Timeout,
            TransportError::Message(message) => Self::Transport(TransportError::Message(message)),
        }
    }
}

impl fmt::Display for MistralError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(error) => write!(f, "Transport error: {error}"),
            Self::Timeout => write!(f, "Request timed out"),
            Self::Unauthorized => write!(f, "Unauthorized (401); check the Mistral API key"),
            Self::Forbidden => write!(f, "Forbidden (403); the required scope is missing"),
            Self::UnsupportedEndpoint => {
                write!(f, "This endpoint is not supported for the current account")
            }
            Self::RateLimited { retry_after } => {
                write!(f, "Rate limited (429)")?;
                if let Some(retry_after) = retry_after {
                    write!(f, "; Retry-After: {retry_after}")?;
                }
                Ok(())
            }
            Self::BadRequest(message) if message.is_empty() => write!(f, "Bad request (400)"),
            Self::BadRequest(message) => write!(f, "Bad request (400): {message}"),
            Self::ServerError(status) => write!(f, "Mistral server error (HTTP {status})"),
            Self::InvalidResponse(message) => write!(f, "Invalid response: {message}"),
            Self::UnsupportedUsageFormat(message) => {
                write!(f, "Unsupported usage format: {message}")
            }
        }
    }
}

impl std::error::Error for MistralError {}

pub(crate) fn sanitize_text(text: &str, secrets: &[&str]) -> String {
    let mut sanitized = text.to_owned();
    let mut secrets: Vec<&str> = secrets
        .iter()
        .copied()
        .filter(|secret| !secret.is_empty())
        .collect();
    secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
    for secret in secrets {
        sanitized = sanitized.replace(secret, "[redacted]");
    }
    sanitized.chars().take(512).collect()
}

pub(crate) fn sanitize_body(body: &[u8], secrets: &[&str]) -> String {
    sanitize_text(&String::from_utf8_lossy(body), secrets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_body_is_truncated_and_secrets_are_redacted() {
        let body = format!("token=secret-value {}", "x".repeat(600));
        let sanitized = sanitize_body(body.as_bytes(), &["secret-value"]);
        assert!(!sanitized.contains("secret-value"));
        assert!(sanitized.contains("[redacted]"));
        assert!(sanitized.chars().count() <= 512);
    }

    #[test]
    fn status_errors_do_not_include_response_secrets() {
        let error = MistralError::for_status(401, b"secret-value", None, &["secret-value"]);
        assert_eq!(error, MistralError::Unauthorized);
        assert!(!error.to_string().contains("secret-value"));
    }
}
