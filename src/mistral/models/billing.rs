use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{de, Deserialize, Deserializer};
use serde_json::Value;

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Subscription {
    #[serde(default, deserialize_with = "deserialize_optional_bool")]
    pub enterprise: Option<bool>,
    #[serde(default)]
    pub plan_name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_bool")]
    pub payg_enabled: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_optional_bool")]
    pub vibe_payg_enabled: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct BudgetResponse {
    #[serde(default)]
    pub api_budget: Option<Budget>,
    #[serde(default)]
    pub vibe_budget: Option<Budget>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Budget {
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_decimal")]
    pub initial_budget: Option<Decimal>,
    #[serde(default, deserialize_with = "deserialize_optional_bool")]
    pub payg_enabled: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_optional_datetime")]
    pub reset_at: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "deserialize_optional_decimal")]
    pub usage_percentage: Option<Decimal>,
}

fn deserialize_optional_bool<'de, D>(deserializer: D) -> Result<Option<bool>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(value)),
        Some(Value::String(value)) => match value.to_ascii_lowercase().as_str() {
            "true" => Ok(Some(true)),
            "false" => Ok(Some(false)),
            _ => Err(de::Error::custom("expected a boolean or 'true'/'false'")),
        },
        Some(Value::Number(value)) => match value.as_i64() {
            Some(0) => Ok(Some(false)),
            Some(1) => Ok(Some(true)),
            _ => Err(de::Error::custom("expected 0 or 1 for a boolean")),
        },
        Some(_) => Err(de::Error::custom("expected a boolean")),
    }
}

fn deserialize_optional_decimal<'de, D>(deserializer: D) -> Result<Option<Decimal>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    let text = match value {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(value)) => value,
        Some(Value::Number(value)) => value.to_string(),
        Some(_) => return Err(de::Error::custom("expected a decimal string or number")),
    };
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<Decimal>().map(Some).map_err(de::Error::custom)
}

fn deserialize_optional_datetime<'de, D>(deserializer: D) -> Result<Option<DateTime<Utc>>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<String>::deserialize(deserializer)?;
    let Some(value) = value else {
        return Ok(None);
    };
    if value.is_empty() {
        return Ok(None);
    }
    DateTime::parse_from_rfc3339(&value)
        .map(|value| Some(value.with_timezone(&Utc)))
        .map_err(de::Error::custom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documented_string_values_and_unknown_fields_are_accepted() {
        let subscription: Subscription = serde_json::from_str(
            r#"{
                "enterprise": "true",
                "plan_name": "TEAM",
                "payg_enabled": "true",
                "vibe_payg_enabled": "false",
                "new_beta_field": {"anything": true}
            }"#,
        )
        .unwrap();
        assert_eq!(subscription.enterprise, Some(true));
        assert_eq!(subscription.plan_name.as_deref(), Some("TEAM"));
        assert_eq!(subscription.payg_enabled, Some(true));
        assert_eq!(subscription.vibe_payg_enabled, Some(false));

        let budget: BudgetResponse = serde_json::from_str(
            r#"{
                "api_budget": {
                    "currency": "EUR",
                    "initial_budget": "300",
                    "payg_enabled": false,
                    "reset_at": "2027-01-01T00:00:00Z",
                    "usage_percentage": "42.5",
                    "future_field": null
                },
                "vibe_budget": null
            }"#,
        )
        .unwrap();
        let api = budget.api_budget.unwrap();
        assert_eq!(api.initial_budget, Some(Decimal::new(300, 0)));
        assert_eq!(api.usage_percentage, Some(Decimal::new(425, 1)));
        assert!(api.reset_at.is_some());
        assert!(budget.vibe_budget.is_none());
    }

    #[test]
    fn numeric_decimals_do_not_pass_through_float() {
        let budget: BudgetResponse = serde_json::from_str(
            r#"{"api_budget":{"initial_budget":0.1,"usage_percentage":12.34}}"#,
        )
        .unwrap();
        let api = budget.api_budget.unwrap();
        assert_eq!(api.initial_budget.unwrap().to_string(), "0.1");
        assert_eq!(api.usage_percentage.unwrap().to_string(), "12.34");

        let precise: BudgetResponse = serde_json::from_str(
            r#"{"api_budget":{"initial_budget":0.1234567890123456789012345678}}"#,
        )
        .unwrap();
        assert_eq!(
            precise
                .api_budget
                .unwrap()
                .initial_budget
                .unwrap()
                .to_string(),
            "0.1234567890123456789012345678"
        );
    }

    #[test]
    fn live_budget_shape_with_windows_and_extra_fields_is_accepted() {
        let budget: BudgetResponse = serde_json::from_str(
            r#"{
                "api_budget": {
                    "currency": "USD",
                    "initial_budget": 30.0,
                    "payg_enabled": false,
                    "reset_at": "2027-01-01T00:00:00Z",
                    "usage_percentage": 12.5,
                    "windows": [{
                        "amount": 30.0,
                        "counts_for": "api",
                        "name": "monthly",
                        "resets_at": "2027-01-01T00:00:00Z",
                        "usage_percentage": 12.5,
                        "used": 3.75
                    }]
                },
                "vibe_budget": {
                    "currency": "USD",
                    "initial_budget": 300.0,
                    "usage_percentage": 2.5
                },
                "currency": "USD",
                "initial_budget": 30.0,
                "merged": true,
                "reset_at": "2027-01-01T00:00:00Z",
                "usage_percentage": 12.5
            }"#,
        )
        .unwrap();
        let api = budget.api_budget.unwrap();
        assert_eq!(api.initial_budget.unwrap().to_string(), "30.0");
        assert_eq!(api.usage_percentage.unwrap().to_string(), "12.5");
        assert!(budget.vibe_budget.is_some());
    }
}
