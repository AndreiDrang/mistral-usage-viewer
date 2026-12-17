use chrono::{DateTime, Utc};
use rust_decimal::Decimal;

use gpui::{div, prelude::*, px, rgb, Div};

use crate::{
    app_state::{BillingState, EndpointState},
    mistral::models::billing::{Budget, Subscription},
};

use super::{muted, section};

pub fn render(state: &BillingState) -> Div {
    section("Billing data")
        .child(muted(
            "Billing uses the same Bearer API key as inference. Budget scope is not exposed by these responses, so this is not labeled organization-wide.",
        ))
        .child(endpoint_status("Subscription", &state.subscription))
        .child(subscription_card(state.subscription.data.as_ref()))
        .child(endpoint_status("Budget", &state.budget))
        .child(budget_card("API budget", state.budget.data.as_ref().and_then(|data| data.api_budget.as_ref())))
        .child(budget_card("Vibe budget", state.budget.data.as_ref().and_then(|data| data.vibe_budget.as_ref())))
}

fn endpoint_status<T>(label: &'static str, state: &EndpointState<T>) -> Div {
    let mut row = div().flex().flex_col().gap(px(2.)).child(
        div()
            .flex()
            .gap(px(8.))
            .child(div().text_color(rgb(0x0f172a)).child(label))
            .child(muted(state.status.label())),
    );
    if state.stale {
        row = row.child(muted(
            "Previous successful data is stale after the latest error.",
        ));
    }
    if let Some(fetched_at) = state.fetched_at {
        row = row.child(muted(format!("Last success: {}", format_time(fetched_at))));
    }
    if let Some(error) = &state.error {
        row = row.child(muted(format!("Error: {error}")));
    }
    row
}

fn subscription_card(subscription: Option<&Subscription>) -> Div {
    let Some(subscription) = subscription else {
        return muted("Subscription: Not exposed");
    };
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .p(px(10.))
        .bg(rgb(0xf8fafc))
        .rounded(px(6.))
        .child(format!(
            "Plan: {}",
            subscription.plan_name.as_deref().unwrap_or("Not exposed")
        ))
        .child(format!(
            "PAYG: {}",
            optional_bool(subscription.payg_enabled)
        ))
        .child(format!(
            "Vibe PAYG: {}",
            optional_bool(subscription.vibe_payg_enabled)
        ))
        .child(format!(
            "Enterprise: {}",
            optional_bool(subscription.enterprise)
        ))
}

fn budget_card(label: &'static str, budget: Option<&Budget>) -> Div {
    let Some(budget) = budget else {
        return muted(format!("{label}: Not exposed"));
    };
    let mut card = div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .p(px(10.))
        .bg(rgb(0xf8fafc))
        .rounded(px(6.))
        .child(div().text_color(rgb(0x0f172a)).child(label))
        .child(format!(
            "Currency: {}",
            budget.currency.as_deref().unwrap_or("Not exposed")
        ))
        .child(format!(
            "Initial budget: {}",
            optional_decimal(budget.initial_budget.as_ref())
        ))
        .child(format!(
            "Usage percentage: {}",
            optional_decimal(budget.usage_percentage.as_ref())
        ))
        .child(format!("PAYG: {}", optional_bool(budget.payg_enabled)))
        .child(format!(
            "Reset at: {}",
            budget
                .reset_at
                .map(format_time)
                .unwrap_or_else(|| "Not exposed".to_owned())
        ));
    if let Some(percentage) = budget.usage_percentage.as_ref() {
        if *percentage < Decimal::new(0, 0) || *percentage > Decimal::new(100, 0) {
            card = card.child(muted(
                "Warning: usage_percentage is outside 0..100; the returned value was preserved.",
            ));
        }
    }
    card
}

fn optional_bool(value: Option<bool>) -> String {
    value.map_or_else(|| "Not exposed".to_owned(), |value| value.to_string())
}

fn optional_decimal(value: Option<&Decimal>) -> String {
    value.map_or_else(|| "Not exposed".to_owned(), ToString::to_string)
}

fn format_time(value: DateTime<Utc>) -> String {
    value.format("%Y-%m-%d %H:%M:%S UTC").to_string()
}
