use serde::{de::IgnoredAny, Deserialize};

use super::super::error::MistralError;

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct InferenceResponse {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub created: Option<i64>,
    #[serde(default)]
    pub object: Option<String>,
    #[serde(default)]
    pub usage: Option<InferenceUsage>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct InferenceUsage {
    #[serde(default)]
    pub prompt_tokens: Option<u64>,
    #[serde(default)]
    pub completion_tokens: Option<u64>,
    #[serde(default)]
    pub total_tokens: Option<u64>,
}

#[derive(Deserialize)]
struct FormatProbe {
    #[serde(default)]
    stream: Option<bool>,
    #[serde(default)]
    choices: Option<Vec<ChoiceProbe>>,
}

#[derive(Deserialize)]
struct ChoiceProbe {
    #[serde(default)]
    delta: Option<IgnoredAny>,
}

pub fn parse_inference_response(json: &str) -> Result<InferenceResponse, MistralError> {
    let probe: FormatProbe = serde_json::from_str(json)
        .map_err(|error| MistralError::InvalidResponse(format!("JSON: {error}")))?;
    if probe.stream == Some(true)
        || probe
            .choices
            .as_ref()
            .is_some_and(|choices| choices.iter().any(|choice| choice.delta.is_some()))
    {
        return Err(MistralError::UnsupportedUsageFormat(
            "streaming responses are not supported yet".to_owned(),
        ));
    }

    let response: InferenceResponse = serde_json::from_str(json)
        .map_err(|error| MistralError::InvalidResponse(format!("JSON: {error}")))?;

    if let Some(object) = response.object.as_deref() {
        if object != "chat.completion" {
            return Err(MistralError::UnsupportedUsageFormat(format!(
                "object `{object}`; only non-streaming chat.completion responses are supported"
            )));
        }
    }

    let usage = response.usage.as_ref().ok_or_else(|| {
        MistralError::UnsupportedUsageFormat(
            "missing usage; streaming, batch, audio and OCR responses are not supported yet"
                .to_owned(),
        )
    })?;
    if usage.prompt_tokens.is_none()
        && usage.completion_tokens.is_none()
        && usage.total_tokens.is_none()
    {
        return Err(MistralError::UnsupportedUsageFormat(
            "usage contains no supported token counts".to_owned(),
        ));
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_fields_are_not_retained() {
        let response = parse_inference_response(
            r#"{
                "id": "response-1",
                "object": "chat.completion",
                "model": "mistral-small-latest",
                "created": 1760000000,
                "choices": [{"message": {"content": "private answer"}}],
                "prompt": "private prompt",
                "usage": {"prompt_tokens": 11, "completion_tokens": 7, "total_tokens": 18}
            }"#,
        )
        .unwrap();
        let debug = format!("{response:?}");
        assert!(!debug.contains("private answer"));
        assert!(!debug.contains("private prompt"));
        assert_eq!(response.usage.unwrap().total_tokens, Some(18));
    }

    #[test]
    fn streaming_and_missing_usage_are_rejected() {
        let streaming = r#"{"object":"chat.completion.chunk","usage":{"total_tokens":1}}"#;
        assert!(matches!(
            parse_inference_response(streaming),
            Err(MistralError::UnsupportedUsageFormat(_))
        ));
        assert!(matches!(
            parse_inference_response(r#"{"id":"x"}"#),
            Err(MistralError::UnsupportedUsageFormat(_))
        ));
        let delta_without_object =
            r#"{"choices":[{"delta":{"content":"private"}}],"usage":{"total_tokens":1}}"#;
        assert!(matches!(
            parse_inference_response(delta_without_object),
            Err(MistralError::UnsupportedUsageFormat(_))
        ));
        let stream_flag = r#"{"stream":true,"usage":{"total_tokens":1}}"#;
        assert!(matches!(
            parse_inference_response(stream_flag),
            Err(MistralError::UnsupportedUsageFormat(_))
        ));
    }
}
