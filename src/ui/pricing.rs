use gpui::{div, prelude::*, px, Context, Div, Entity};

use crate::{
    app_state::{AppState, UiState},
    local_usage::Price,
};

use super::{button, field, muted, section, text_input::TextInput, RootView};

pub struct PricingInputs {
    pub model: Entity<TextInput>,
    pub input_price: Entity<TextInput>,
    pub output_price: Entity<TextInput>,
    pub currency: Entity<TextInput>,
    pub source: Entity<TextInput>,
    pub effective_date: Entity<TextInput>,
}

impl PricingInputs {
    pub fn new(cx: &mut Context<RootView>) -> Self {
        Self {
            model: cx.new(|cx| TextInput::new(cx, "Model id", false)),
            input_price: cx.new(|cx| TextInput::new(cx, "Input price per 1M tokens", false)),
            output_price: cx.new(|cx| TextInput::new(cx, "Output price per 1M tokens", false)),
            currency: cx.new(|cx| TextInput::new(cx, "Currency, e.g. EUR", false)),
            source: cx.new(|cx| TextInput::new(cx, "Price source", false)),
            effective_date: cx.new(|cx| TextInput::new(cx, "Effective date YYYY-MM-DD", false)),
        }
    }
}

pub fn render(
    cx: &mut Context<RootView>,
    state: &AppState,
    inputs: &PricingInputs,
    ui: &UiState,
) -> Div {
    let mut content = section("Manual pricing")
        .child(muted(
            "Optional estimated cost, not an invoice. Prices are per 1M tokens; no pricing page is scraped and currencies are never converted.",
        ))
        .child(field("Model", inputs.model.clone()))
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(field("Input price", inputs.input_price.clone()))
                .child(field("Output price", inputs.output_price.clone())),
        )
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(field("Currency", inputs.currency.clone()))
                .child(field("Effective date", inputs.effective_date.clone())),
        )
        .child(field("Source", inputs.source.clone()))
        .child(button("Add price", cx.listener(RootView::add_price)));
    if let Some(notice) = &ui.pricing_notice {
        content = content.child(muted(notice.clone()));
    }
    for price in &state.local_usage.prices {
        content = content.child(price_row(price));
    }
    content
}

fn price_row(price: &Price) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .p(px(8.))
        .bg(gpui::rgb(0xf8fafc))
        .rounded(px(6.))
        .child(format!(
            "{} — {} {}",
            price.model,
            price.currency,
            price.unit.label()
        ))
        .child(format!(
            "Input: {}; output: {}",
            price.input_price, price.output_price
        ))
        .child(format!(
            "Effective: {}; source: {}",
            price.effective_date, price.source
        ))
}
