use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderValue, Method, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use liquidation_domain::{CascadeConfig, MinuteActivity, detect_cascades};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, env, net::SocketAddr, sync::Arc, time::Duration};
use tokio::sync::Semaphore;
use tower_http::{
    compression::CompressionLayer,
    cors::{AllowOrigin, CorsLayer},
    timeout::TimeoutLayer,
    trace::TraceLayer,
};

#[derive(Clone)]
struct AppState {
    sample: Arc<Value>,
    analytics_slots: Arc<Semaphore>,
}
#[derive(Deserialize)]
struct RangeQuery {
    limit: Option<usize>,
}
#[derive(Deserialize)]
struct CascadeQuery {
    baseline_minutes: Option<usize>,
    mad_multiplier: Option<f64>,
    absolute_floor_usdc: Option<f64>,
    minimum_active_minutes: Option<usize>,
    merge_gap_minutes: Option<usize>,
}
impl CascadeQuery {
    fn config(self) -> CascadeConfig {
        let mut config = CascadeConfig::default();
        config.baseline_minutes = self
            .baseline_minutes
            .unwrap_or(config.baseline_minutes)
            .clamp(20, 1440);
        config.minimum_history = 20.min(config.baseline_minutes);
        config.mad_multiplier = self
            .mad_multiplier
            .unwrap_or(config.mad_multiplier)
            .clamp(0.0, 100.0);
        config.absolute_floor = self
            .absolute_floor_usdc
            .unwrap_or(config.absolute_floor)
            .clamp(0.0, 1e15);
        config.minimum_active_minutes = self
            .minimum_active_minutes
            .unwrap_or(config.minimum_active_minutes)
            .clamp(2, 100);
        config.merge_gap_minutes = self
            .merge_gap_minutes
            .unwrap_or(config.merge_gap_minutes)
            .min(30);
        config
    }
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let path =
        env::var("OVERVIEW_JSON").unwrap_or_else(|_| "data/aggregates/sample-overview.json".into());
    let bytes = tokio::fs::read(&path).await.unwrap_or_else(|e| {
        eprintln!("cannot read {path}: {e}; run make data-process");
        std::process::exit(2)
    });
    let sample: Value = serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        eprintln!("invalid overview JSON: {e}");
        std::process::exit(2)
    });
    let app = Router::new()
        .route(
            "/api/v1/health",
            get(|| async { Json(json!({"status":"ok","service":"reservoir-api"})) }),
        )
        .route("/api/v1/overview", get(overview))
        .route("/api/v1/markets", get(markets))
        .route("/api/v1/markets/{id}", get(market))
        .route("/api/v1/markets/{id}/candles", get(market_candles))
        .route(
            "/api/v1/markets/{id}/liquidations",
            get(market_liquidations),
        )
        .route("/api/v1/markets/{id}/liquidity", get(market_liquidity))
        .route("/api/v1/venues", get(venues))
        .route("/api/v1/venues/{id}", get(venue))
        .route("/api/v1/liquidations", get(liquidations))
        .route("/api/v1/cascades", get(cascades))
        .route("/api/v1/cascades/{id}", get(cascade_detail))
        .route("/api/v1/cascades/{id}/replay", get(cascade_replay))
        .route("/api/v1/orderbooks/snapshot", get(orderbook_snapshot))
        .route("/api/v1/data/coverage", get(coverage))
        .route("/api/v1/data/provenance", get(provenance))
        .with_state(AppState {
            sample: Arc::new(sample),
            analytics_slots: Arc::new(Semaphore::new(2)),
        })
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(15),
        ))
        .layer(CompressionLayer::new())
        .layer(
            CorsLayer::new()
                .allow_origin(configured_origins())
                .allow_methods([Method::GET])
                .allow_headers([header::CONTENT_TYPE]),
        )
        .layer(TraceLayer::new_for_http());
    let addr: SocketAddr = env::var("API_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8080".into())
        .parse()
        .expect("valid API_ADDR");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind API listener");
    tracing::info!(%addr,"Reservoir API listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .expect("serve API");
}

async fn overview(State(s): State<AppState>) -> Json<Value> {
    Json((*s.sample).clone())
}
async fn markets(State(s): State<AppState>) -> Json<Value> {
    Json(json!({"markets":s.sample["top_markets"],"coverage":sample_coverage(&s)}))
}
async fn market(Path(id): Path<String>, State(s): State<AppState>) -> impl IntoResponse {
    let found = s.sample["top_markets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|m| m["market_id"].as_str() == Some(id.as_str()));
    match found {
        Some(m) => (
            StatusCode::OK,
            Json(json!({"market":m,"coverage":sample_coverage(&s)})),
        ),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({"error":"market_not_in_loaded_sample","market_id":id})),
        ),
    }
}
async fn market_candles(Path(id): Path<String>, State(s): State<AppState>) -> impl IntoResponse {
    if id == "hyperliquid|perp|BTC" || id == "BTC" {
        (
            StatusCode::OK,
            Json(
                json!({"market_id":"hyperliquid|perp|BTC","candles":s.sample["btc_candles_1m"],"coverage":sample_coverage(&s)}),
            ),
        )
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(json!({"error":"candles_not_in_loaded_sample"})),
        )
    }
}
async fn market_liquidations(
    Path(id): Path<String>,
    State(s): State<AppState>,
) -> impl IntoResponse {
    if id == "hyperliquid|perp|BTC" || id == "BTC" {
        (
            StatusCode::OK,
            Json(
                json!({"market_id":"hyperliquid|perp|BTC","minute_aggregates":s.sample["btc_liquidations_by_minute"],"coverage":sample_coverage(&s)}),
            ),
        )
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(json!({"error":"market_not_in_loaded_sample"})),
        )
    }
}
async fn market_liquidity(Path(id): Path<String>, State(s): State<AppState>) -> impl IntoResponse {
    if id == "hyperliquid|perp|BTC" || id == "BTC" {
        (
            StatusCode::OK,
            Json(
                json!({"market_id":"hyperliquid|perp|BTC","observed_snapshots":s.sample["btc_orderbook_features_1m"],"coverage":sample_coverage(&s)}),
            ),
        )
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(json!({"error":"market_not_in_loaded_sample"})),
        )
    }
}
async fn venues(State(s): State<AppState>) -> Json<Value> {
    Json(json!({"venues":s.sample["venue_totals"],"coverage":sample_coverage(&s)}))
}
async fn venue(Path(id): Path<String>, State(s): State<AppState>) -> impl IntoResponse {
    let v = s.sample["venue_totals"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|v| v["venue"].as_str() == Some(id.as_str()));
    match v {
        Some(v) => (
            StatusCode::OK,
            Json(
                json!({"venue":v,"markets":s.sample["top_markets"].as_array().into_iter().flatten().filter(|m|m["venue"]==id).collect::<Vec<_>>(),"coverage":sample_coverage(&s)}),
            ),
        ),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({"error":"venue_not_in_loaded_sample"})),
        ),
    }
}
async fn liquidations(Query(q): Query<RangeQuery>, State(s): State<AppState>) -> Json<Value> {
    let rows = s.sample["liquidations_by_minute"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let limit = q.limit.unwrap_or(10_000).clamp(1, 10_000);
    Json(
        json!({"minute_aggregates":rows.into_iter().take(limit).collect::<Vec<_>>(),"limit":limit,"coverage":sample_coverage(&s),"detail":"This sample API exposes minute aggregates; fill-level records remain in the local source Parquet."}),
    )
}
async fn cascades(
    Query(query): Query<CascadeQuery>,
    State(s): State<AppState>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let permit = s.analytics_slots.clone().try_acquire_owned().map_err(|_| {
        (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({"error":"analytics_capacity_reached","retry_after_seconds":1})),
        )
    })?;
    let config = query.config();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        Json(cascade_payload(&s, config))
    })
    .await
    .map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error":"cascade_analysis_failed"})),
        )
    })
}
fn activity_rows(s: &AppState) -> Vec<MinuteActivity> {
    let observed = s.sample["liquidations_by_minute"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let ts = v["timestamp_utc"].as_str()?;
            let millis = parse_iso_millis(ts)?;
            Some(MinuteActivity {
                timestamp_ms: millis,
                notional: decimal(&v["long_notional_usdc"])
                    + decimal(&v["short_notional_usdc"])
                    + decimal(&v["unknown_notional_usdc"]),
                long_notional: decimal(&v["long_notional_usdc"]),
                short_notional: decimal(&v["short_notional_usdc"]),
                fill_count: v["fills"].as_u64().unwrap_or(0),
                markets: vec![],
                venues: vec![],
                price: None,
                observed_depth: None,
                spread_bps: None,
            })
        })
        .map(|row| (row.timestamp_ms, row))
        .collect::<HashMap<_, _>>();
    // This selected daily Parquet file covers the full UTC day. Missing sparse
    // minute rows therefore mean confirmed zero liquidation activity here.
    let start = s.sample["date_utc"]
        .as_str()
        .and_then(|date| parse_iso_millis(&format!("{date}T00:00:00Z")))
        .unwrap_or(0);
    (0..1440)
        .map(|minute| {
            let timestamp_ms = start + minute * 60_000;
            observed
                .get(&timestamp_ms)
                .cloned()
                .unwrap_or(MinuteActivity {
                    timestamp_ms,
                    notional: 0.0,
                    long_notional: 0.0,
                    short_notional: 0.0,
                    fill_count: 0,
                    markets: vec![],
                    venues: vec![],
                    price: None,
                    observed_depth: None,
                    spread_bps: None,
                })
        })
        .collect::<Vec<_>>()
}
async fn cascade_detail(Path(id): Path<String>, State(s): State<AppState>) -> impl IntoResponse {
    let payload = cascade_payload(&s, CascadeConfig::default());
    let episode = payload["episodes"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|e| e["start_ms"].as_i64().is_some_and(|v| v.to_string() == id));
    match episode {
        Some(e) => (
            StatusCode::OK,
            Json(
                json!({"episode":e,"coverage":sample_coverage(&s),"interpretation":payload["interpretation"]}),
            ),
        ),
        None => (
            StatusCode::NOT_FOUND,
            Json(
                json!({"error":"cascade_not_found_in_loaded_sample","sample_date_utc":s.sample["date_utc"]}),
            ),
        ),
    }
}
async fn cascade_replay(Path(id): Path<String>, State(s): State<AppState>) -> impl IntoResponse {
    let payload = cascade_payload(&s, CascadeConfig::default());
    let episode = payload["episodes"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|e| e["start_ms"].as_i64().is_some_and(|v| v.to_string() == id));
    match episode {
        Some(e) => {
            let start = e["start_ms"].as_i64().unwrap_or(0);
            let end = e["end_ms"].as_i64().unwrap_or(0);
            let date = s.sample["date_utc"].as_str().unwrap_or("");
            let day_start = parse_iso_millis(&format!("{date}T00:00:00Z")).unwrap_or(0);
            let observed = s.sample["liquidations_by_minute"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|r| {
                    let t = parse_iso_millis(r["timestamp_utc"].as_str()?)?;
                    Some((t, r.clone()))
                })
                .collect::<HashMap<_, _>>();
            let first = ((start - day_start) / 60_000).clamp(0, 1439);
            let last = ((end - day_start) / 60_000).clamp(first + 1, 1440);
            let events = (first..last).map(|minute| {
                let t = day_start + minute * 60_000;
                observed.get(&t).cloned().unwrap_or_else(|| {
                    let hour=minute/60; let minute_of_hour=minute%60;
                    json!({"timestamp_utc":format!("{date}T{hour:02}:{minute_of_hour:02}:00+00:00"),"long_notional_usdc":"0","short_notional_usdc":"0","unknown_notional_usdc":"0","fills":0})
                })
            }).collect::<Vec<_>>();
            (
                StatusCode::OK,
                Json(
                    json!({"episode":e,"events_by_minute":events,"candles":s.sample["btc_candles_1m"],"book_observations":s.sample["btc_orderbook_features_1m"],"coverage":sample_coverage(&s),"warning":"Sample replay contains minute aggregates and BTC observations only; it does not contain the fill-level events for every market."}),
                ),
            )
        }
        None => (
            StatusCode::NOT_FOUND,
            Json(
                json!({"error":"cascade_not_found_in_loaded_sample","sample_date_utc":s.sample["date_utc"]}),
            ),
        ),
    }
}
#[derive(Deserialize)]
struct SnapshotQuery {
    timestamp_utc: String,
}
async fn orderbook_snapshot(
    Query(q): Query<SnapshotQuery>,
    State(s): State<AppState>,
) -> impl IntoResponse {
    let row = s.sample["btc_orderbook_features_1m"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["timestamp_utc"].as_str() == Some(q.timestamp_utc.as_str()));
    match row {
        Some(r) => (
            StatusCode::OK,
            Json(
                json!({"market_id":"hyperliquid|perp|BTC","snapshot":r,"coverage":sample_coverage(&s),"detail":"Derived top-20 summary only; the nested source snapshot remains in Parquet."}),
            ),
        ),
        None => (
            StatusCode::NOT_FOUND,
            Json(
                json!({"error":"snapshot_not_found_in_loaded_sample","timestamp_utc":q.timestamp_utc}),
            ),
        ),
    }
}
fn cascade_payload(s: &AppState, config: CascadeConfig) -> Value {
    let rows = activity_rows(s);
    let episodes = detect_cascades(&rows, &config);
    json!({"episodes":episodes,"detector":config,"coverage":sample_coverage(s),"interpretation":"Observed clusters; temporal order does not establish causation. A one-day sample cannot provide a stable historical market baseline."})
}
async fn coverage(State(s): State<AppState>) -> Json<Value> {
    Json(
        json!({"source":s.sample["source"],"revision":s.sample["source_revision"],"sample_date_utc":s.sample["date_utc"],"coverage":s.sample["coverage"],"manifest":"data/manifests/ingestion-manifest.json"}),
    )
}
async fn provenance(State(s): State<AppState>) -> Json<Value> {
    Json(
        json!({"source":s.sample["source"],"license":s.sample["license"],"revision":s.sample["source_revision"],"generated_at_utc":s.sample["generated_at_utc"],"profile":s.sample["profile"]}),
    )
}
fn sample_coverage(s: &AppState) -> Value {
    json!({"date_utc":s.sample["date_utc"],"source_revision":s.sample["source_revision"],"profile":s.sample["profile"]})
}
fn configured_origins() -> AllowOrigin {
    let raw = env::var("CORS_ORIGINS")
        .unwrap_or_else(|_| "http://localhost:3000,http://127.0.0.1:3002".into());
    let values = raw
        .split(',')
        .filter_map(|s| HeaderValue::from_str(s.trim()).ok())
        .collect::<Vec<_>>();
    AllowOrigin::list(values)
}
fn decimal(v: &Value) -> f64 {
    v.as_str().and_then(|s| s.parse().ok()).unwrap_or(0.0)
}
fn parse_iso_millis(s: &str) -> Option<i64> {
    let (date, time) = s.split_once('T')?;
    let (y, mo, d) = (
        date.get(0..4)?.parse::<i64>().ok()?,
        date.get(5..7)?.parse::<i64>().ok()?,
        date.get(8..10)?.parse::<i64>().ok()?,
    );
    let (hh, mm, ss) = (
        time.get(0..2)?.parse::<i64>().ok()?,
        time.get(3..5)?.parse::<i64>().ok()?,
        time.get(6..8)?.parse::<i64>().ok()?,
    );
    let days = days_from_civil(y, mo, d);
    Some((days * 86400 + hh * 3600 + mm * 60 + ss) * 1000)
}
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
