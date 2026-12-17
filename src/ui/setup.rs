use gpui::{div, prelude::*, px, Context, Div, Entity};

use crate::app_state::AppState;

use super::{button, field, muted, section, text_input::TextInput, RootView};

pub fn render(cx: &mut Context<RootView>, state: &AppState, api_key: Entity<TextInput>) -> Div {
    let credential_status = if state.api_credentials.is_some() {
        "API key is held in memory for this session only."
    } else {
        "Enter a Studio API key for the confirmed Billing endpoints. No request is made until Refresh billing."
    };
    let mut content = section("Setup / Billing")
        .child(muted(
            "This app uses only the confirmed Billing endpoints and manual local import. Admin API and historical per-key account usage are not called.",
        ))
        .child(field("Mistral API key (masked)", api_key))
        .child(muted(credential_status))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(button("Refresh billing", cx.listener(RootView::refresh_billing)))
                .child(muted("Manual request; no polling")),
        );
    if let Some(notice) = &state.ui.billing_notice {
        content = content.child(muted(notice.clone()));
    }
    content
}
