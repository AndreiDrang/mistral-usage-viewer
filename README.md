# mistral-usage-viewer

Linux desktop PoC built with [GPUI](https://gpui.rs/) for a regular paid Mistral plan. It uses one Studio API key and does not call the Enterprise Admin API.

## Implemented MVP

- One GPUI window launched with `cargo run`; no network requests are made at startup.
- One masked Studio API key with a manual **Refresh billing** action. The key is sent only as `Authorization: Bearer ...`; `DashboardContextAuth` is not required by the tested server.
- Independent manual requests for `GET /v1/billing/subscription` and `GET /v1/billing/budget`, with plan/PAYG, API/Vibe budgets, `fetched_at`, partial errors, and stale-state handling.
- Manual import of a real, non-streaming chat/completions JSON response through the native file picker. Only `id`, `model`, `created`, and `usage` are extracted; prompts, messages, and generated content are not retained.
- Session-only, in-memory deduplication and aggregates by model and UTC day. Missing token values remain unavailable rather than becoming zero.
- Optional manual prices per 1M tokens using `rust_decimal::Decimal`. Estimated costs are labeled as estimates, are not invoices, and different currencies are never summed or converted.
- Links and instructions for manual reconciliation with the Mistral web dashboard.

All credentials, billing snapshots, imported events, and prices disappear when the process exits. There is no config file, database, OS keyring, on-disk history, polling, proxy, tray, notification, autostart, or layer-shell integration in this PoC.

## Verified endpoint scope

A live preflight with the supplied temporary key confirmed:

- `GET /v1/models` → 200.
- `GET /v1/billing/subscription` → 200 with Bearer alone; no-auth control → 401.
- `GET /v1/billing/budget` → 200 with Bearer alone; numeric USD budgets deserialize through the Rust client.
- `GET /v1/billing/spending-limits/me` → 200 with Bearer alone. It is not currently integrated into the MVP.
- Tested `/v1/admin/*` endpoints → 401 with both Bearer and `x-api-key`.
- Tested `/v1/observability/*` endpoints → 403.

Other product list endpoints were inventoried but are not integrated into this usage viewer. Paid/valid inference, mutating requests, streams, downloads, exports, and credential routes were deliberately not executed. Item routes probed with nonexistent IDs are not treated as proof of access.

A regular Studio inference key still does not provide historical per-request account usage. Local JSON import remains independent of Billing availability.

## Linux build dependencies

Debian/Ubuntu:

```sh
sudo apt update
sudo apt install build-essential pkg-config libfontconfig-dev \
  libwayland-dev libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libvulkan1
```

The repository pins Rust 1.100.1 in `rust-toolchain.toml` because the resolved GPUI 0.3.0 debug build uses an API unavailable in older installed toolchains. `reqwest` uses `rustls-tls`, `json`, and `blocking`; `serde_json` uses `arbitrary_precision` so numeric monetary values do not pass through `f64`. No OpenSSL development package or direct Tokio dependency is required.

Then:

```sh
cargo run
```

GPUI picks Wayland when `WAYLAND_DISPLAY` is set, otherwise X11 when `DISPLAY` is set. A graphical Linux session and working Vulkan/OpenGL drivers are required to open the window.

## Validation

```sh
cargo fmt --check
cargo check
cargo test
cargo build
```

Unit tests use fake transports and real JSON fixtures only inside tests. There is no user-facing mock mode.

## License

Apache-2.0.
