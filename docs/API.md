# API

The Rust/Axum API serves the locally generated sample overview. Start it from the repository root with `make api`; it reads `data/aggregates/sample-overview.json` once at startup. Run `make data-process` after changing source files, then restart the API to load the new payload. The default listener is `127.0.0.1:8080`; configure `API_ADDR`, `OVERVIEW_JSON`, and comma-separated `CORS_ORIGINS` when needed.

The complete request, success-response, and documented error schemas are in [openapi.yaml](openapi.yaml). For example:

```sh
curl -sS 'http://127.0.0.1:8080/api/v1/liquidations?limit=100'
curl -sS 'http://127.0.0.1:8080/api/v1/cascades?baseline_minutes=60&mad_multiplier=6'
curl -sS 'http://127.0.0.1:8080/api/v1/data/coverage'
```

## Route behavior

| Route | Behavior |
| --- | --- |
| `GET /api/v1/health` | Service status |
| `GET /api/v1/overview` | Entire generated sample payload |
| `GET /api/v1/markets` | Top market groups and sample coverage |
| `GET /api/v1/markets/{id}` | Matching market group; 404 outside loaded top groups |
| `GET /api/v1/markets/{id}/candles` | BTC 1m candles; 404 for other markets |
| `GET /api/v1/markets/{id}/liquidations` | BTC minute aggregates; 404 for other markets |
| `GET /api/v1/markets/{id}/liquidity` | BTC observed book summaries; 404 for other markets |
| `GET /api/v1/venues` | Sample venue totals |
| `GET /api/v1/venues/{id}` | Venue total and matching top markets; 404 when absent |
| `GET /api/v1/liquidations?limit=N` | Minute aggregates, clamped to 1–10,000 rows |
| `GET /api/v1/cascades` | Candidate episodes using requested/clamped detector settings; 429 when both analytics slots are occupied |
| `GET /api/v1/cascades/{id}` | Default-configuration episode by start epoch milliseconds |
| `GET /api/v1/cascades/{id}/replay` | Minute aggregates and BTC reference observations for the episode |
| `GET /api/v1/orderbooks/snapshot?timestamp_utc=...` | Matching BTC summary; 404 when not present |
| `GET /api/v1/data/coverage` | Sample coverage and source revision |
| `GET /api/v1/data/provenance` | Source attribution and generation metadata |

The Next.js `/api/v1/overview` route independently serves the same local file. The Axum API does not query arbitrary Parquet, expose individual fill records, or provide fill-level pagination/export. The API is sample-scoped and should not be interpreted as a full-history data service.

## Troubleshooting

- API exits at startup: confirm `OVERVIEW_JSON` exists and is valid JSON; run `make data-process`.
- Port bind error: choose an unused `API_ADDR`, for example `127.0.0.1:8081`.
- Browser CORS failure during direct API calls: set `CORS_ORIGINS` to the exact origin; same-origin Next routes generally avoid direct browser CORS.
- Cascade request returns 429: retry after the response's `retry_after_seconds` hint.
- Market/candle/snapshot returns 404: the route only serves loaded sample groups and BTC observations; check the identifier/date and coverage before assuming a service fault.
