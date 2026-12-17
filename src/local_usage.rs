use std::collections::{BTreeMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;

use crate::mistral::{models::inference::parse_inference_response, MistralError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageSource {
    ManualImport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimestampSource {
    ResponseCreated,
    ImportedAt,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LocalUsageEvent {
    pub source: UsageSource,
    pub response_id: Option<String>,
    pub model: Option<String>,
    pub occurred_at: DateTime<Utc>,
    pub timestamp_source: TimestampSource,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UsageAggregate {
    pub day: NaiveDate,
    pub model: Option<String>,
    pub requests: u64,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
    pub uses_imported_at: bool,
}

#[derive(Debug, Clone)]
pub struct ParsedImport {
    pub event: LocalUsageEvent,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportOutcome {
    pub duplicate: bool,
    pub warnings: Vec<String>,
}

pub fn parse_import(json: &str, imported_at: DateTime<Utc>) -> Result<ParsedImport, MistralError> {
    let response = parse_inference_response(json)?;
    let usage = response
        .usage
        .as_ref()
        .ok_or_else(|| MistralError::UnsupportedUsageFormat("missing usage".to_owned()))?;
    let prompt_tokens = usage.prompt_tokens;
    let completion_tokens = usage.completion_tokens;
    let total_tokens = usage.total_tokens;

    let mut warnings = Vec::new();
    let response_id = response.id.filter(|value| !value.trim().is_empty());
    if response_id.is_none() {
        warnings.push("Response id is missing; duplicate detection is unavailable".to_owned());
    }
    let model = response.model.filter(|value| !value.trim().is_empty());
    if model.is_none() {
        warnings.push("Model is missing; the event is grouped as Unknown model".to_owned());
    }

    let (occurred_at, timestamp_source) = match response.created {
        Some(created) => match DateTime::from_timestamp(created, 0) {
            Some(timestamp) => (timestamp, TimestampSource::ResponseCreated),
            None => {
                warnings.push("Invalid created timestamp; import time was used instead".to_owned());
                (imported_at, TimestampSource::ImportedAt)
            }
        },
        None => {
            warnings.push("Created timestamp is missing; import time was used instead".to_owned());
            (imported_at, TimestampSource::ImportedAt)
        }
    };

    if let (Some(prompt), Some(completion), Some(total)) =
        (prompt_tokens, completion_tokens, total_tokens)
    {
        match prompt.checked_add(completion) {
            Some(sum) if sum != total => warnings.push(format!(
                "total_tokens ({total}) does not equal prompt_tokens + completion_tokens ({sum}); returned total was preserved"
            )),
            None => warnings.push(
                "Token sum overflowed; the returned total_tokens value was preserved".to_owned(),
            ),
            _ => {}
        }
    }

    Ok(ParsedImport {
        event: LocalUsageEvent {
            source: UsageSource::ManualImport,
            response_id,
            model,
            occurred_at,
            timestamp_source,
            prompt_tokens,
            completion_tokens,
            total_tokens,
        },
        warnings,
    })
}

#[derive(Default)]
pub struct LocalUsageState {
    pub events: Vec<LocalUsageEvent>,
    pub aggregates: Vec<UsageAggregate>,
    pub prices: Vec<Price>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    response_ids: HashSet<String>,
}

impl LocalUsageState {
    pub fn import_json(
        &mut self,
        json: &str,
        imported_at: DateTime<Utc>,
    ) -> Result<ImportOutcome, MistralError> {
        let parsed = parse_import(json, imported_at)?;
        Ok(self.apply_parsed(parsed))
    }

    pub fn apply_parsed(&mut self, parsed: ParsedImport) -> ImportOutcome {
        let ParsedImport {
            event,
            mut warnings,
        } = parsed;
        if let Some(response_id) = event.response_id.as_ref() {
            if !self.response_ids.insert(response_id.clone()) {
                warnings.push(format!(
                    "Duplicate response id `{response_id}`; the event was not counted twice"
                ));
                self.warnings.extend(warnings.clone());
                return ImportOutcome {
                    duplicate: true,
                    warnings,
                };
            }
        }
        self.events.push(event);
        self.rebuild_aggregates();
        self.warnings.extend(warnings.clone());
        ImportOutcome {
            duplicate: false,
            warnings,
        }
    }

    pub fn record_error(&mut self, error: impl Into<String>) {
        self.errors.push(error.into());
    }

    pub fn add_price(&mut self, price: Price) {
        self.prices.push(price);
    }

    pub fn clear_session(&mut self) {
        *self = Self::default();
    }

    pub fn estimated_costs(&self, aggregate: &UsageAggregate) -> Vec<EstimatedCost> {
        estimate_costs(aggregate, &self.prices)
    }

    fn rebuild_aggregates(&mut self) {
        let mut grouped: BTreeMap<(NaiveDate, Option<String>), AggregateAccumulator> =
            BTreeMap::new();
        for event in &self.events {
            let key = (event.occurred_at.date_naive(), event.model.clone());
            let aggregate = grouped.entry(key).or_default();
            aggregate.requests = aggregate.requests.saturating_add(1);
            aggregate.uses_imported_at |= event.timestamp_source == TimestampSource::ImportedAt;
            aggregate.prompt.add(event.prompt_tokens);
            aggregate.completion.add(event.completion_tokens);
            aggregate.total.add(event.total_tokens);
        }
        self.aggregates = grouped
            .into_iter()
            .map(|((day, model), aggregate)| UsageAggregate {
                day,
                model,
                requests: aggregate.requests,
                prompt_tokens: aggregate.prompt.finish(),
                completion_tokens: aggregate.completion.finish(),
                total_tokens: aggregate.total.finish(),
                uses_imported_at: aggregate.uses_imported_at,
            })
            .collect();
    }
}

#[derive(Default)]
struct AggregateAccumulator {
    requests: u64,
    uses_imported_at: bool,
    prompt: TokenAccumulator,
    completion: TokenAccumulator,
    total: TokenAccumulator,
}

#[derive(Default)]
struct TokenAccumulator {
    sum: u64,
    missing: bool,
    overflow: bool,
}

impl TokenAccumulator {
    fn add(&mut self, value: Option<u64>) {
        match value {
            Some(value) => match self.sum.checked_add(value) {
                Some(sum) => self.sum = sum,
                None => self.overflow = true,
            },
            None => self.missing = true,
        }
    }

    fn finish(&self) -> Option<u64> {
        if self.missing || self.overflow {
            None
        } else {
            Some(self.sum)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriceUnit {
    PerToken,
    PerMillionTokens,
}

impl PriceUnit {
    fn divisor(self) -> Decimal {
        match self {
            Self::PerToken => Decimal::new(1, 0),
            Self::PerMillionTokens => Decimal::new(1_000_000, 0),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::PerToken => "per token",
            Self::PerMillionTokens => "per 1M tokens",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Price {
    pub model: String,
    pub input_price: Decimal,
    pub output_price: Decimal,
    pub unit: PriceUnit,
    pub currency: String,
    pub source: String,
    pub effective_date: NaiveDate,
    pub added_at: DateTime<Utc>,
}

impl Price {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        model: impl Into<String>,
        input_price: Decimal,
        output_price: Decimal,
        unit: PriceUnit,
        currency: impl Into<String>,
        source: impl Into<String>,
        effective_date: NaiveDate,
        added_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        let model = model.into();
        let currency = currency.into();
        let source = source.into();
        if model.trim().is_empty() {
            return Err("Model is required".to_owned());
        }
        if currency.trim().is_empty() {
            return Err("Currency is required".to_owned());
        }
        if input_price < Decimal::new(0, 0) || output_price < Decimal::new(0, 0) {
            return Err("Prices cannot be negative".to_owned());
        }
        Ok(Self {
            model,
            input_price,
            output_price,
            unit,
            currency: currency.to_uppercase(),
            source,
            effective_date,
            added_at,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EstimatedCost {
    pub currency: String,
    pub amount: Decimal,
}

pub fn estimate_costs(aggregate: &UsageAggregate, prices: &[Price]) -> Vec<EstimatedCost> {
    let (Some(prompt_tokens), Some(completion_tokens)) =
        (aggregate.prompt_tokens, aggregate.completion_tokens)
    else {
        return Vec::new();
    };
    let Some(model) = aggregate.model.as_deref() else {
        return Vec::new();
    };

    let mut selected: BTreeMap<String, (NaiveDate, DateTime<Utc>, Decimal)> = BTreeMap::new();
    for price in prices
        .iter()
        .filter(|price| price.model == model && price.effective_date <= aggregate.day)
    {
        let amount = (price.input_price * Decimal::from(prompt_tokens)
            + price.output_price * Decimal::from(completion_tokens))
            / price.unit.divisor();
        let replace = match selected.get(&price.currency) {
            Some((effective_date, added_at, _)) => {
                price.effective_date > *effective_date
                    || (price.effective_date == *effective_date && price.added_at > *added_at)
            }
            None => true,
        };
        if replace {
            selected.insert(
                price.currency.clone(),
                (price.effective_date, price.added_at, amount),
            );
        }
    }

    selected
        .into_iter()
        .map(|(currency, (_, _, amount))| EstimatedCost { currency, amount })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn imported_at() -> DateTime<Utc> {
        DateTime::from_timestamp(1_760_000_100, 0).unwrap()
    }

    fn response(id: &str, created: i64, prompt: u64, completion: u64, total: u64) -> String {
        format!(
            r#"{{"id":"{id}","object":"chat.completion","model":"mistral-small-latest","created":{created},"choices":[{{"message":{{"content":"do not store"}}}}],"usage":{{"prompt_tokens":{prompt},"completion_tokens":{completion},"total_tokens":{total}}}}}"#
        )
    }

    #[test]
    fn import_deduplicates_and_aggregates_by_model_and_utc_day() {
        let mut state = LocalUsageState::default();
        let json = response("response-1", 1_760_000_000, 10, 5, 15);
        let first = state.import_json(&json, imported_at()).unwrap();
        assert!(!first.duplicate);
        let second = state.import_json(&json, imported_at()).unwrap();
        assert!(second.duplicate);
        assert_eq!(state.events.len(), 1);
        assert_eq!(state.aggregates.len(), 1);
        let aggregate = &state.aggregates[0];
        assert_eq!(aggregate.requests, 1);
        assert_eq!(aggregate.prompt_tokens, Some(10));
        assert_eq!(aggregate.completion_tokens, Some(5));
        assert_eq!(aggregate.total_tokens, Some(15));
        assert_eq!(
            aggregate.day,
            DateTime::from_timestamp(1_760_000_000, 0)
                .unwrap()
                .date_naive()
        );
        assert!(!format!("{:?}", state.events).contains("do not store"));
    }

    #[test]
    fn missing_fields_and_total_mismatch_are_explicit() {
        let mut state = LocalUsageState::default();
        let outcome = state
            .import_json(
                r#"{"usage":{"prompt_tokens":5,"completion_tokens":7,"total_tokens":99}}"#,
                imported_at(),
            )
            .unwrap();
        assert!(outcome
            .warnings
            .iter()
            .any(|warning| warning.contains("Response id")));
        assert!(outcome
            .warnings
            .iter()
            .any(|warning| warning.contains("Model")));
        assert!(outcome
            .warnings
            .iter()
            .any(|warning| warning.contains("Created")));
        assert!(outcome
            .warnings
            .iter()
            .any(|warning| warning.contains("does not equal")));
        let event = &state.events[0];
        assert_eq!(event.timestamp_source, TimestampSource::ImportedAt);
        assert_eq!(event.total_tokens, Some(99));
    }

    #[test]
    fn missing_token_values_are_not_converted_to_zero() {
        let mut state = LocalUsageState::default();
        state
            .import_json(&response("one", 1_760_000_000, 1, 2, 3), imported_at())
            .unwrap();
        state
            .import_json(
                r#"{"id":"two","object":"chat.completion","model":"mistral-small-latest","created":1760000001,"usage":{"prompt_tokens":4,"total_tokens":4}}"#,
                imported_at(),
            )
            .unwrap();
        let aggregate = &state.aggregates[0];
        assert_eq!(aggregate.requests, 2);
        assert_eq!(aggregate.prompt_tokens, Some(5));
        assert_eq!(aggregate.completion_tokens, None);
        assert_eq!(aggregate.total_tokens, Some(7));
    }

    #[test]
    fn unsupported_format_is_an_error() {
        let mut state = LocalUsageState::default();
        assert!(matches!(
            state.import_json(
                r#"{"object":"chat.completion.chunk","usage":{"total_tokens":1}}"#,
                imported_at()
            ),
            Err(MistralError::UnsupportedUsageFormat(_))
        ));
        assert!(state.events.is_empty());
    }

    #[test]
    fn estimates_use_decimal_units_and_keep_currencies_separate() {
        let day = DateTime::from_timestamp(1_760_000_000, 0)
            .unwrap()
            .date_naive();
        let aggregate = UsageAggregate {
            day,
            model: Some("model-a".to_owned()),
            requests: 1,
            prompt_tokens: Some(1_000_000),
            completion_tokens: Some(500_000),
            total_tokens: Some(1_500_000),
            uses_imported_at: false,
        };
        let prices = vec![
            Price::new(
                "model-a",
                Decimal::new(2, 0),
                Decimal::new(10, 0),
                PriceUnit::PerMillionTokens,
                "EUR",
                "manual",
                day,
                imported_at(),
            )
            .unwrap(),
            Price::new(
                "model-a",
                Decimal::new(1, 0),
                Decimal::new(1, 0),
                PriceUnit::PerMillionTokens,
                "USD",
                "manual",
                day,
                imported_at(),
            )
            .unwrap(),
        ];
        let costs = estimate_costs(&aggregate, &prices);
        assert_eq!(costs.len(), 2);
        assert_eq!(costs[0].currency, "EUR");
        assert_eq!(costs[0].amount, Decimal::new(7, 0));
        assert_eq!(costs[1].currency, "USD");
        assert_eq!(costs[1].amount, Decimal::new(15, 1));
        assert!(estimate_costs(&aggregate, &prices[..1]).len() == 1);
        assert!(estimate_costs(&aggregate, &[]).is_empty());
    }

    #[test]
    fn clear_session_removes_events_ids_and_prices() {
        let mut state = LocalUsageState::default();
        state
            .import_json(
                &response("response-1", 1_760_000_000, 1, 2, 3),
                imported_at(),
            )
            .unwrap();
        state.clear_session();
        assert!(state.events.is_empty());
        assert!(state.aggregates.is_empty());
        assert!(state.prices.is_empty());
        state
            .import_json(
                &response("response-1", 1_760_000_000, 1, 2, 3),
                imported_at(),
            )
            .unwrap();
        assert_eq!(state.events.len(), 1);
    }
}
