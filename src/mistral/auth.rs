use std::fmt;

#[derive(Clone, PartialEq, Eq)]
pub struct SecretValue(String);

impl SecretValue {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose_secret(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[redacted]")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiCredentials {
    pub api_key: SecretValue,
}

impl ApiCredentials {
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: SecretValue::new(api_key),
        }
    }

    pub fn is_complete(&self) -> bool {
        !self.api_key.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_debug_is_redacted() {
        let credentials = ApiCredentials::new("api-secret");
        let debug = format!("{credentials:?}");
        assert!(!debug.contains("api-secret"));
        assert!(debug.contains("[redacted]"));
    }
}
