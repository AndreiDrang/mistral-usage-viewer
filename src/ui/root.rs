use std::{
    fs,
    path::Path,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::Duration,
};

use chrono::{NaiveDate, Utc};
use rust_decimal::Decimal;

use gpui::{
    div, prelude::*, px, rgb, App, Context, Entity, MouseUpEvent, PathPromptOptions, Render,
    Subscription, Window,
};

use crate::{
    app_state::AppState,
    billing_sync::{self, BillingSyncOutcome},
    local_usage::{parse_import, ParsedImport, Price, PriceUnit},
    mistral::ApiCredentials,
};

use super::{
    billing, link, muted,
    pricing::{self, PricingInputs},
    section, setup,
    text_input::TextInput,
    usage_table,
};

const MAX_IMPORT_BYTES: usize = 10 * 1024 * 1024;

pub struct RootView {
    state: AppState,
    api_key: Entity<TextInput>,
    pricing_inputs: PricingInputs,
    _subscriptions: Vec<Subscription>,
}

impl RootView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let api_key = cx.new(|cx| TextInput::new(cx, "Mistral API key", true));
        let subscriptions = vec![cx.observe(&api_key, |view, _, cx| view.sync_credentials(cx))];
        let pricing_inputs = PricingInputs::new(cx);
        Self {
            state: AppState::default(),
            api_key,
            pricing_inputs,
            _subscriptions: subscriptions,
        }
    }

    fn sync_credentials(&mut self, cx: &mut Context<Self>) {
        let api_key = input_value(&self.api_key, cx);
        let credentials = ApiCredentials::new(api_key);
        let credentials = credentials.is_complete().then_some(credentials);
        self.state.set_api_credentials(credentials);
        cx.notify();
    }

    pub(crate) fn refresh_billing(
        &mut self,
        _: &MouseUpEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state.billing.is_refreshing() {
            self.state.ui.billing_notice = Some(
                "Wait for the current billing request to finish before starting another one."
                    .to_owned(),
            );
            cx.notify();
            return;
        }
        let api_key = input_value(&self.api_key, cx);
        let credentials = ApiCredentials::new(api_key);
        if !credentials.is_complete() {
            self.state.ui.billing_notice =
                Some("Enter a Mistral API key, or use local import without billing.".to_owned());
            cx.notify();
            return;
        }

        self.state.set_api_credentials(Some(credentials.clone()));
        let Some(generation_id) = self.state.billing.begin_refresh() else {
            return;
        };
        self.state.ui.billing_notice = None;
        let (sender, receiver) = mpsc::channel();
        billing_sync::spawn_refresh(credentials, generation_id, sender);
        self.spawn_billing_receiver(receiver, cx);
        cx.notify();
    }

    fn spawn_billing_receiver(
        &self,
        receiver: Receiver<BillingSyncOutcome>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(25))
                .await;
            match receiver.try_recv() {
                Ok(outcome) => {
                    let _ = this.update(cx, |view, cx| {
                        view.state.billing.apply_outcome(outcome);
                        cx.notify();
                    });
                    break;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => break,
            }
        })
        .detach();
    }

    pub(crate) fn import_json(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.state.ui.import_in_progress {
            return;
        }
        self.state.ui.import_in_progress = true;
        self.state.ui.import_notice = None;
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Select a Mistral inference JSON response".into()),
        });
        cx.spawn(async move |this, cx| {
            let path = match picker.await {
                Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                    Some(path) => path,
                    None => {
                        let _ = this.update(cx, |view, cx| view.cancel_import(cx));
                        return;
                    }
                },
                Ok(Ok(None)) => {
                    let _ = this.update(cx, |view, cx| view.cancel_import(cx));
                    return;
                }
                Ok(Err(error)) => {
                    let _ = this.update(cx, |view, cx| {
                        view.finish_import(Err(format!("File picker error: {error}")), cx)
                    });
                    return;
                }
                Err(_) => {
                    let _ = this.update(cx, |view, cx| {
                        view.finish_import(Err("File picker was cancelled".to_owned()), cx)
                    });
                    return;
                }
            };

            let (sender, receiver) = mpsc::channel();
            thread::spawn(move || {
                let _ = sender.send(read_import(&path));
            });
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(25))
                    .await;
                match receiver.try_recv() {
                    Ok(result) => {
                        let _ = this.update(cx, |view, cx| view.finish_import(result, cx));
                        break;
                    }
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => {
                        let _ = this.update(cx, |view, cx| {
                            view.finish_import(
                                Err("Import worker stopped unexpectedly".to_owned()),
                                cx,
                            )
                        });
                        break;
                    }
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn cancel_import(&mut self, cx: &mut Context<Self>) {
        self.state.ui.import_in_progress = false;
        self.state.ui.import_notice = None;
        cx.notify();
    }

    fn finish_import(&mut self, result: Result<ParsedImport, String>, cx: &mut Context<Self>) {
        self.state.ui.import_in_progress = false;
        match result {
            Ok(parsed) => {
                let outcome = self.state.local_usage.apply_parsed(parsed);
                self.state.ui.import_notice = Some(if outcome.duplicate {
                    "Duplicate response id; the event was not counted twice".to_owned()
                } else {
                    format!(
                        "Imported one event; {} warning(s). Total session events: {}",
                        outcome.warnings.len(),
                        self.state.local_usage.events.len()
                    )
                });
            }
            Err(error) => {
                self.state.local_usage.record_error(error.clone());
                self.state.ui.import_notice = Some(error);
            }
        }
        cx.notify();
    }

    pub(crate) fn clear_session(
        &mut self,
        _: &MouseUpEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state.ui.import_in_progress {
            self.state.ui.import_notice = Some(
                "Wait for the current import to finish before clearing session data".to_owned(),
            );
            cx.notify();
            return;
        }
        self.state.local_usage.clear_session();
        self.state.ui.import_notice = Some("Local session data cleared".to_owned());
        self.state.ui.pricing_notice = None;
        cx.notify();
    }

    pub(crate) fn add_price(
        &mut self,
        _: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let model = input_value(&self.pricing_inputs.model, cx);
        let input_price = input_value(&self.pricing_inputs.input_price, cx);
        let output_price = input_value(&self.pricing_inputs.output_price, cx);
        let currency = input_value(&self.pricing_inputs.currency, cx);
        let source = input_value(&self.pricing_inputs.source, cx);
        let effective_date = input_value(&self.pricing_inputs.effective_date, cx);

        let input_price = match input_price.parse::<Decimal>() {
            Ok(value) => value,
            Err(_) => {
                self.pricing_error("Input price must be a decimal number", cx);
                return;
            }
        };
        let output_price = match output_price.parse::<Decimal>() {
            Ok(value) => value,
            Err(_) => {
                self.pricing_error("Output price must be a decimal number", cx);
                return;
            }
        };
        let effective_date = match NaiveDate::parse_from_str(&effective_date, "%Y-%m-%d") {
            Ok(value) => value,
            Err(_) => {
                self.pricing_error("Effective date must use YYYY-MM-DD", cx);
                return;
            }
        };
        let price = match Price::new(
            model,
            input_price,
            output_price,
            PriceUnit::PerMillionTokens,
            currency,
            if source.is_empty() {
                "manual".to_owned()
            } else {
                source
            },
            effective_date,
            Utc::now(),
        ) {
            Ok(price) => price,
            Err(error) => {
                self.pricing_error(&error, cx);
                return;
            }
        };
        let model = price.model.clone();
        self.state.local_usage.add_price(price);
        self.state.ui.pricing_notice = Some(format!("Added manual price for {model}"));
        for input in [
            &self.pricing_inputs.model,
            &self.pricing_inputs.input_price,
            &self.pricing_inputs.output_price,
            &self.pricing_inputs.currency,
            &self.pricing_inputs.source,
            &self.pricing_inputs.effective_date,
        ] {
            input.update(cx, |input, cx| input.set_text("", window, cx));
        }
        cx.notify();
    }

    fn pricing_error(&mut self, message: &str, cx: &mut Context<Self>) {
        self.state.ui.pricing_notice = Some(message.to_owned());
        cx.notify();
    }
}

impl Render for RootView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let setup_view = setup::render(cx, &self.state, self.api_key.clone());
        let billing_view = billing::render(&self.state.billing);
        let usage_view = usage_table::render(cx, &self.state.local_usage, &self.state.ui);
        let pricing_view = pricing::render(cx, &self.state, &self.pricing_inputs, &self.state.ui);
        div()
            .flex()
            .flex_col()
            .size_full()
            .id("root-scroll")
            .overflow_y_scroll()
            .bg(rgb(0xf1f5f9))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .p(px(20.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(26.))
                                    .text_color(rgb(0x0f172a))
                                    .child("Mistral Usage Viewer"),
                            )
                            .child(muted(
                                "PoC for a regular paid plan: confirmed Billing endpoints, manual local import, no automatic history or on-disk secrets.",
                            )),
                    )
                    .child(setup_view)
                    .child(billing_view)
                    .child(usage_view)
                    .child(pricing_view)
                    .child(
                        section("Web dashboard help")
                            .child(muted(
                                "Use these manual references for reconciliation; the app does not automate the browser or claim these values are loaded.",
                            ))
                            .child(muted("Admin Panel → API → Usage"))
                            .child(muted("Admin Panel → Billing → Subscription"))
                            .child(link(
                                "Usage and rate limits documentation",
                                "https://docs.mistral.ai/admin/billing-usage/usage-limits",
                            ))
                            .child(link(
                                "Beta Billing documentation",
                                "https://docs.mistral.ai/api/endpoint/beta/billing",
                            )),
                    ),
            )
    }
}

fn input_value(input: &Entity<TextInput>, cx: &App) -> String {
    input.read(cx).text().trim().to_owned()
}

fn read_import(path: &Path) -> Result<ParsedImport, String> {
    let bytes = fs::read(path).map_err(|error| format!("Could not read selected file: {error}"))?;
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err("Selected JSON file exceeds the 10 MiB import limit".to_owned());
    }
    let json =
        String::from_utf8(bytes).map_err(|_| "Selected file is not valid UTF-8 JSON".to_owned())?;
    parse_import(&json, Utc::now()).map_err(|error| error.to_string())
}
