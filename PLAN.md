# Mistral Usage Viewer — актуальный план MVP после live preflight

## Статус этой редакции

Эта редакция заменяет предыдущее предположение об обязательном `DashboardContextAuth`.

Live preflight с временным обычным Studio API key показал:

- `GET /v1/models` возвращает 200;
- `GET /v1/billing/subscription` возвращает 200 только с `Authorization: Bearer ...`;
- `GET /v1/billing/budget` возвращает 200 только с Bearer и содержит числовые USD budgets;
- `GET /v1/billing/spending-limits/me` возвращает 200 только с Bearer;
- контрольные запросы без ключа к Billing возвращают 401;
- проверенные `/v1/admin/*` endpoints возвращают 401 с Bearer и `x-api-key`;
- проверенные `/v1/observability/*` endpoints возвращают 403.

**Следствие:** приложение использует один Studio API key для подтверждённых Billing endpoints. `DashboardContextAuth`, второй secret и логика для недоступных Admin/Observability endpoints из MVP удаляются. Исторический per-key usage по-прежнему не обещается.

---

# 1. Scope PoC

## 1.1. Что входит в MVP

- запуск через `cargo run`, одно GPUI-окно;
- один masked Studio API key, хранящийся только в памяти;
- ручное обновление плана, PAYG и API/Vibe budgets по кнопке;
- независимые `GET /v1/billing/subscription` и `GET /v1/billing/budget`;
- импорт реальных JSON-ответов собственных inference-запросов;
- извлечение `usage` из импортированных ответов;
- локальный журнал usage **только в памяти текущей сессии**;
- дедупликация response IDs и агрегаты по моделям и UTC-дням;
- опциональный estimated cost по вручную заданным ценам;
- ссылки и пояснения для ручной сверки с веб-дашбордом Mistral;
- только реальные данные, без пользовательского mock-режима.

Fake transport и fixture-ответы разрешены только в автоматических тестах.

## 1.2. Что не входит в MVP

- Enterprise Admin API и Admin API key;
- все `/v1/admin/*` endpoints, включая API keys, workspaces, users, usage и limits;
- `/v1/observability/*` endpoints;
- автоматическая историческая синхронизация аккаунта;
- per-key таблица по всем ключам организации;
- фактический per-key или organization cost через Admin API;
- автоматический захват запросов через proxy/SDK;
- browser automation и извлечение сессионных headers из DevTools;
- on-disk history, БД, config file и OS keyring;
- auto-polling, tray, уведомления, autostart и layer-shell;
- интеграция остальных product endpoints, даже если их list-версии вернули 200 в preflight.

`GET /v1/billing/spending-limits/me` подтверждён, но не интегрирован в текущий MVP: это отдельное расширение scope, а не скрытая часть текущей задачи.

## 1.3. Источники данных и их смысл

| Источник | Что можно показать | Период | Ограничение |
|---|---|---|---|
| `GET /v1/billing/subscription` | План, PAYG, Vibe PAYG, enterprise flag | Текущий subscription | Подтверждён для тестового ключа; ошибки других аккаунтов обрабатываются |
| `GET /v1/billing/budget` | API/Vibe budgets, currency, initial budget, usage percentage, reset time | Текущий billing period | Scope ответа не выдаётся за organization-wide без доказательств |
| Импорт inference-ответов | Model, request count, input/output/total tokens | Только импортированные события текущей сессии | Нет ретроспективы и данных других приложений |
| Веб-дашборд Mistral | Total cost, cost per day, usage по категориям | Выбранный billing period | Ручной источник; приложение не автоматизирует браузер |
| Локальная таблица цен | Estimated cost по записанным токенам | Период локальных событий | Не фактический счёт; нужны актуальные цены и валюта |

---

# 2. Структура проекта

```text
src/
├── main.rs                 # bootstrap GPUI Application и RootView
├── app_state.rs            # API credentials, billing state, local usage state, UI state
├── billing_sync.rs         # ручное обновление подтверждённых Billing endpoints
├── local_usage.rs          # import, normalization, deduplication, aggregation, pricing
├── mistral/
│   ├── mod.rs              # публичный API модуля
│   ├── client.rs           # BillingApi facade
│   ├── transport.rs        # HttpTransport и ReqwestTransport
│   ├── auth.rs             # ApiCredentials с одним SecretValue и redacted Debug
│   ├── error.rs            # transport, HTTP, decoding, permissions
│   ├── models/
│   │   ├── mod.rs
│   │   ├── billing.rs      # subscription, budget
│   │   └── inference.rs    # usage из inference-ответов
│   └── endpoints/
│       ├── mod.rs
│       └── billing.rs      # subscription и budget, только Bearer header
└── ui/
    ├── mod.rs
    ├── root.rs             # общий layout и статусы
    ├── setup.rs            # один masked API key
    ├── billing.rs          # plan, PAYG, budgets
    ├── usage_table.rs      # локальные events и агрегаты
    ├── pricing.rs          # опциональный estimated cost
    └── text_input.rs       # переиспользуемый GPUI input
```

Модули `mistral` и `local_usage` не импортируют GPUI. Admin- и Observability-модули не создаются. `tray.rs`, `panel.rs`, `notify.rs` и persistence не создаются. Существующие зависимости не удаляются.

---

# 3. Переиспользуемый клиент

## 3.1. Слои

| Слой | Ответственность |
|---|---|
| `transport` | HTTP method, URL, headers, body, timeout, status, response bytes |
| `auth` | Один API key и маскирование секрета |
| `endpoints` | Формирование requests для подтверждённых Billing endpoints |
| `models` | Typed Serde-модели Billing и inference usage |
| `client` | Удобный `BillingApi` facade |
| `local_usage` | Нормализация реальных usage-ответов и локальные агрегаты |

```rust
trait HttpTransport {
    fn execute(&self, request: HttpRequest)
        -> Result<HttpResponse, TransportError>;
}
```

Production-реализация использует `reqwest::blocking` в отдельном worker. Fake-реализация применяется только в тестах.

## 3.2. Авторизация

```rust
struct ApiCredentials {
    api_key: SecretValue,
}
```

`SecretValue` имеет redacted `Debug`, выводящий только `[redacted]`. Секреты не попадают в ошибки, логи, snapshots и текстовые сообщения UI.

| Сервис | Base URL | Авторизация | Статус |
|---|---|---|---|
| Billing | `https://api.mistral.ai/v1` | `Authorization: Bearer ...` | Подтверждён live preflight |
| Inference | `https://api.mistral.ai/v1` | `Authorization: Bearer ...` | Validation probes reached endpoints; valid paid calls не выполнялись |
| Admin API | `https://api.mistral.ai/v1/admin` | Требует другой Admin key | 401 для тестового ключа; не используется |
| Observability | `https://api.mistral.ai/v1` | Требуются дополнительные права | 403 для тестового ключа; не используется |

## 3.3. Endpoint-методы

```rust
billing.get_subscription()
billing.get_budget()
```

| Возможность | Endpoint | Поведение |
|---|---|---|
| План и PAYG | `GET /v1/billing/subscription` | Независимый ручной запрос |
| API/Vibe budgets | `GET /v1/billing/budget` | Независимый ручной запрос |

Оба запроса выполняются только по явной команде пользователя. Ошибка одного endpoint не удаляет успешные данные другого. Другие endpoints не добавляются «на всякий случай».

## 3.4. Модели и числовые данные

- Денежные суммы, цены и `usage_percentage` — `rust_decimal::Decimal`, не `f64`.
- `serde_json` использует `arbitrary_precision`, поэтому numeric JSON decimals не проходят через `f64`.
- Token counts и request counts — целочисленные типы.
- Время — `DateTime<Utc>`.
- Nullable и новые Beta-поля — `Option<T>`/`#[serde(default)]`.
- Не использовать `deny_unknown_fields`: реальный budget содержит дополнительные top-level fields и `windows`.
- Фактические numeric USD budgets проверены через реальный `BillingApi`, не только через documentation examples.
- Отсутствующий budget или usage означает `Unavailable`, а не `0`.

Для локальных событий используется отдельная нормальная модель:

```rust
struct LocalUsageEvent {
    source: UsageSource,
    response_id: Option<String>,
    model: Option<String>,
    occurred_at: DateTime<Utc>,
    timestamp_source: TimestampSource,
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
    total_tokens: Option<u64>,
}
```

## 3.5. Ошибки

```text
Transport / Timeout
Unauthorized
Forbidden / missing scope
UnsupportedEndpoint
RateLimited
BadRequest
ServerError
InvalidResponse
UnsupportedUsageFormat
```

- timeout конечный, 30 секунд;
- 401/403 не повторяются автоматически;
- 429 показывается пользователю, `Retry-After` сохраняется при наличии;
- автоматических retry и background polling нет;
- response body в ошибке усекается и проверяется на отсутствие secrets;
- неподдерживаемый usage format показывается явно и не превращается в нулевые токены.

---

# 4. Сценарии получения данных

## 4.1. Ручное обновление Billing

UI-поток:

```text
Setup → Checking → Available
                  ├→ Partial
                  └→ Unavailable
```

1. При запуске сетевых запросов нет.
2. Пользователь опционально вводит один masked Studio API key.
3. По кнопке `Refresh billing` независимо вызываются `subscription` и `budget`.
4. Сохраняются `fetched_at`, результат каждого endpoint и capability status.
5. Успешная секция обновляется атомарно.
6. При ошибке повторного запроса предыдущие данные остаются с пометкой stale.
7. Смена API key инвалидирует только billing snapshot.
8. Автоматического опроса нет.

Capability states:

```text
NotConfigured
Checking
Available
Unauthorized
Forbidden
Unsupported
Failed
```

UI не называет бюджет «organization budget», если scope конкретного ответа невозможно определить. Если API key absent или отклонён, billing-секция показывает причину, а локальный usage продолжает работать.

## 4.2. Локальный импорт реальных inference-ответов

UI-поток:

```text
Import JSON → Validate → Normalize → Deduplicate → Aggregate → UI
```

1. Пользователь выбирает JSON-ответ собственного inference-запроса через native file picker.
2. Parser извлекает только `id`, `model`, `created` и `usage`.
3. Prompts, messages и generated content не сохраняются в journal/UI/logs.
4. Поддерживается непотоковый chat/completions response с documented `usage`.
5. Streaming, batch, audio, OCR и другие форматы получают явный `UnsupportedUsageFormat`.
6. Событие помещается в in-memory журнал.
7. Агрегаты строятся по model и UTC-дню.
8. UI показывает, что данные относятся только к импортированным событиям текущей сессии.

Обработка полей:

- `prompt_tokens`, `completion_tokens`, `total_tokens` — optional; отсутствующее значение не заменяется на ноль;
- если `total_tokens` не совпадает с sum input/output, возвращённый total сохраняется и показывается warning;
- если есть `created`, используется время запроса;
- если `created` отсутствует, используется время импорта с `TimestampSource::ImportedAt`;
- duplicate response ID не учитывается повторно;
- если `id` отсутствует, показывается предупреждение о возможных дублях;
- model сохраняется как возвращённая строка; alias автоматически не сопоставляется с ценой.

## 4.3. Опциональный estimated cost

Estimated cost строится только из локальных событий и вручную заданной таблицы цен.

Таблица цены содержит model, input/output price, unit, currency, source, effective date и время добавления в текущей сессии. Расчёт выполняется через `Decimal` с явным преобразованием units.

- нет цены для model → cost `Unavailable`, не `0`;
- разные currencies не суммируются и не конвертируются без явного курса;
- UI показывает `Estimated cost, not an invoice`;
- estimate не включает credits, discounts, taxes, subscription allowance и другие продукты;
- автоматический scraping pricing pages не используется.

---

# 5. Состояние и многопоточность

```rust
struct AppState {
    api_credentials: Option<ApiCredentials>, // никогда не логировать
    billing: BillingState,
    local_usage: LocalUsageState,
    ui: UiState,
}
```

`BillingState` содержит subscription и budgets, `fetched_at`, capability statuses, partial errors, stale flag, `generation_id` и `running_generation`.

`LocalUsageState` содержит in-memory events, response IDs для deduplication, агрегаты, опциональную таблицу цен, import errors и warnings.

- Сетевые Billing-запросы выполняются вне UI thread.
- Одновременно выполняется только один billing refresh.
- Результат старого generation игнорируется; старый worker должен завершиться перед новым refresh.
- Большой импорт JSON выполняется вне UI thread.
- Обновление `AppState` и `cx.notify()` происходят на UI thread.
- Network и parsing никогда не выполняются внутри `Render::render`.
- Смена API key очищает только billing snapshot.
- `Clear session data` очищает локальные события и цены независимо от Billing.
- После перезапуска credentials, billing snapshot, локальные события и цены исчезают.

---

# 6. Экраны MVP

## Setup / Billing

- один masked Mistral API key;
- пояснение, что используются только подтверждённые Billing endpoints и local import;
- кнопка `Refresh billing`;
- статусы subscription и budget по отдельности;
- время последнего успешного обновления.

Billing cards при успешном ответе показывают plan, PAYG, API budget, Vibe budget, currency, initial budget, usage percentage и reset time.

## Local Usage

- кнопка импорта реального inference JSON;
- подпись `Session-only, imported requests only`;
- пустое состояние и объяснение поддерживаемого формата;
- таблица агрегатов по UTC day/model/requests/input/output/total/estimated cost;
- ошибки unsupported format и warnings о duplicates/missing fields;
- кнопка `Clear session data`.

## Web dashboard help

Информационная секция содержит ручные пути `Admin Panel → API → Usage` и `Admin Panel → Billing → Subscription` и ссылки на документацию. Приложение не автоматизирует браузер и не утверждает, что эти веб-данные уже загружены.

---

# 7. Preflight methodology и ограничения audit

Официальный API inventory содержал 379 method+path операций. Безопасный audit выполнил 156 GET paths после исключения 16 stream/download/credential/action-like routes; Admin paths проверялись с Bearer и `x-api-key`.

- 28 list endpoints вернули 200; они зафиксированы в sanitized audit, но не все нужны usage viewer.
- Item routes с deliberately nonexistent ID вернули 400/404/422; такие ответы не считаются доказательством доступа или его отсутствия.
- Empty validation POST probes достигли inference endpoints без valid paid request; classifications остались inconclusive.
- Paid/valid inference, creation, update, delete, archive, cancel, credential routes, downloads, signed URLs, exports и streams намеренно не выполнялись.

Поэтому план не утверждает, что каждый мутирующий или платный endpoint доступен ключу. В MVP включаются только подтверждённые и необходимые сценарии.

---

# 8. Corner cases

| Ситуация | Поведение |
|---|---|
| Нет API key | Billing unavailable; local usage продолжает работать |
| API key возвращает 401/403 | Без retry; показать причину и не выдавать нули |
| Subscription works, budget fails | Partial result; subscription сохраняется |
| Scope budget неизвестен | Не называть его organization budget |
| Budget отсутствует | `Not exposed`, не `0` |
| Usage percentage вне ожидаемого диапазона | Сохранить Decimal-значение и показать warning |
| Нет usage за локальный период | Empty state, не ошибка |
| Duplicate response ID | Событие не учитывается повторно |
| Response ID отсутствует | Предупреждение о возможных дублях |
| `total_tokens` не равен input + output | Сохранить возвращённый total и показать warning |
| Отсутствуют tokens/model/created | Optional fields и явный timestamp source |
| Streaming/batch/audio/OCR JSON | `UnsupportedUsageFormat`, не нулевой usage |
| Нет цены для model | Estimated cost unavailable, не `0` |
| Разные currencies | Не суммировать и не конвертировать без курса |
| Смена API key | Инвалидировать только billing snapshot |
| Очистка во время импорта | Отложить очистку до завершения worker |
| Перезапуск приложения | Session data удаляется; UI предупреждает заранее |
| Промпт или answer содержат секреты | Не сохранять их; извлекать только usage metadata |
| Beta API добавило поле | Десериализация не падает |
| Секрет попал в ошибку/Debug | Считается дефектом безопасности |

---

# 9. Критерии приёмки

1. `cargo run` открывает окно без credentials и без сетевых запросов при старте.
2. Приложение использует один Bearer API key и не отправляет `DashboardContextAuth`.
3. Приложение не требует Admin API key и не пытается использовать Admin/Observability endpoints.
4. Пользователь может импортировать реальный inference JSON и увидеть корректные model, request count и token totals.
5. Duplicate response ID не удваивает usage; invalid и unsupported JSON получают понятную ошибку.
6. Prompts, messages и generated content не сохраняются и не логируются.
7. Локальные данные явно помечены как session-only и относящиеся только к импортированным запросам.
8. Ручной refresh показывает plan/PAYG и доступные budgets с `fetched_at`; реальный client preflight пройден.
9. При 401/403 или отсутствии API key billing-секция честно показывает недоступность, а локальные данные сохраняются.
10. Estimated cost всегда помечен как оценка; missing price не превращается в нулевую стоимость.
11. Пройдены `cargo fmt --check`, `cargo check`, unit tests, `cargo build` и запуск в graphical Linux session.

---

# 10. Следующие итерации и источники

## Следующие итерации

- опциональная интеграция подтверждённого `GET /v1/billing/spending-limits/me` после отдельного scope decision;
- автоматический захват usage через local proxy или SDK adapter;
- поддержка streaming responses и дополнительных inference endpoints после отдельных safe tests;
- привязка локальных событий к key/account без хранения секрета;
- постоянная локальная история — только после отдельного выбора формата и расположения;
- tray, notifications и auto-polling — после появления надежного источника данных.

Admin и Observability не включаются в roadmap для текущего ключа. Другие product endpoints добавляются только если они нужны продукту и подтверждены безопасным preflight.

## Официальные источники

- [API Reference](https://docs.mistral.ai/api)
- [Beta Billing — subscription, budget и spending limits](https://docs.mistral.ai/api/endpoint/beta/billing)
- [Usage and rate limits — веб-дашборд](https://docs.mistral.ai/admin/billing-usage/usage-limits)
- [Subscriptions](https://docs.mistral.ai/admin/billing-usage/subscriptions)
- [Admin API authentication — другой тип ключа](https://docs.mistral.ai/admin/admin-api/authentication)
- [Create a Studio API key](https://docs.mistral.ai/getting-started/quickstarts/studio/activate-and-generate-api-key)
