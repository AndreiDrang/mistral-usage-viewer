use gpui::{div, prelude::*, px, rgb, Context, Div, SharedString};

use crate::{
    app_state::UiState,
    local_usage::{LocalUsageState, UsageAggregate},
};

use super::{button, muted, section, RootView};

pub fn render(cx: &mut Context<RootView>, state: &LocalUsageState, ui: &UiState) -> Div {
    let mut content = section("Local Usage")
        .child(muted("Session-only, imported requests only. Restarting clears this journal."))
        .child(muted(
            "Choose a real non-streaming chat/completions JSON response. Only id, model, created and usage are extracted; prompts and answers are discarded.",
        ))
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(button("Import JSON file", cx.listener(RootView::import_json)))
                .child(button("Clear session data", cx.listener(RootView::clear_session))),
        );
    if ui.import_in_progress {
        content = content.child(muted("Reading and validating JSON..."));
    }
    if let Some(notice) = &ui.import_notice {
        content = content.child(muted(notice.clone()));
    }
    if state.events.is_empty() {
        content = content.child(muted(
            "No imported events yet. Billing availability does not affect this offline import.",
        ));
    } else {
        content = content.child(table_header()).children(
            state
                .aggregates
                .iter()
                .rev()
                .map(|aggregate| aggregate_row(state, aggregate)),
        );
    }
    if !state.prices.is_empty() {
        content = content.child(muted("Estimated cost, not an invoice. Missing prices or incomplete tokens show as unavailable."));
    }
    for warning in state.warnings.iter().rev().take(5) {
        content = content.child(muted(format!("Warning: {warning}")));
    }
    for error in state.errors.iter().rev().take(5) {
        content = content.child(muted(format!("Import error: {error}")));
    }
    content
}

fn table_header() -> Div {
    row(vec![
        ("UTC day", 110.),
        ("Model", 170.),
        ("Requests", 70.),
        ("Input", 90.),
        ("Output", 90.),
        ("Total", 90.),
        ("Estimated cost", 180.),
    ])
    .text_color(rgb(0x0f172a))
}

fn aggregate_row(state: &LocalUsageState, aggregate: &UsageAggregate) -> Div {
    let day = if aggregate.uses_imported_at {
        format!("{} (import time)", aggregate.day)
    } else {
        aggregate.day.to_string()
    };
    let costs = state.estimated_costs(aggregate);
    let costs = if costs.is_empty() {
        "—".to_owned()
    } else {
        costs
            .iter()
            .map(|cost| format!("{} {}", cost.amount.round_dp(6), cost.currency))
            .collect::<Vec<_>>()
            .join(", ")
    };
    row(vec![
        (day, 110.),
        (
            aggregate
                .model
                .clone()
                .unwrap_or_else(|| "Unknown model".to_owned()),
            170.,
        ),
        (aggregate.requests.to_string(), 70.),
        (optional_tokens(aggregate.prompt_tokens), 90.),
        (optional_tokens(aggregate.completion_tokens), 90.),
        (optional_tokens(aggregate.total_tokens), 90.),
        (costs, 180.),
    ])
}

fn row(cells: Vec<(impl Into<SharedString>, f32)>) -> Div {
    let mut row = div()
        .flex()
        .flex_row()
        .gap(px(6.))
        .py(px(5.))
        .border_b_1()
        .border_color(rgb(0xe2e8f0));
    for (content, width) in cells {
        row = row.child(div().w(px(width)).text_size(px(11.)).child(content.into()));
    }
    row
}

fn optional_tokens(value: Option<u64>) -> String {
    value.map_or_else(|| "—".to_owned(), |value| value.to_string())
}
