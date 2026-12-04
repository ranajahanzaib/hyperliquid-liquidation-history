# API

Run `make api` from the repository root. The Axum service reads `data/aggregates/sample-overview.json` at startup. Configure `OVERVIEW_JSON`, `API_ADDR` and comma-separated `CORS_ORIGINS` as needed. Defaults bind `127.0.0.1:8080`; the default CORS allowlist covers local Next development ports.

The implemented sample routes are specified in [openapi.yaml](openapi.yaml).

| Route                                               | Current behavior                                      |
| --------------------------------------------------- | ----------------------------------------------------- |
| `GET /api/v1/health`                                | Service status                                        |
| `GET /api/v1/overview`                              | Full local sample payload                             |
| `GET /api/v1/markets`                               | Market groups present in the overview (top 12 only)   |
| `GET /api/v1/markets/{id}`                          | Matching sample market group                          |
| `GET /api/v1/markets/{id}/candles`                  | BTC 1m candles for the sample day                     |
| `GET /api/v1/markets/{id}/liquidations`             | BTC minute liquidation aggregates                     |
| `GET /api/v1/markets/{id}/liquidity`                | BTC sampled top-20 summary series                     |
| `GET /api/v1/venues`                                | Sample venue totals                                   |
| `GET /api/v1/venues/{id}`                           | Venue total and matching top-market groups            |
| `GET /api/v1/liquidations?limit=N`                  | Bounded minute aggregates (maximum 10,000)            |
| `GET /api/v1/cascades`                              | Sample detector output and configuration              |
| `GET /api/v1/cascades/{id}`                         | Candidate episode lookup by start time in ms          |
| `GET /api/v1/cascades/{id}/replay`                  | Minute aggregate replay window plus sample BTC series |
| `GET /api/v1/orderbooks/snapshot?timestamp_utc=...` | Matching BTC snapshot summary                         |
| `GET /api/v1/data/coverage`                         | Sample coverage metadata                              |
| `GET /api/v1/data/provenance`                       | Source attribution and generation metadata            |

The service loads a precomputed sample overview JSON at startup. It does not query non-BTC raw Parquet, provide fill-level pagination or export, use a DuckDB query cache, or expose the broader analytical endpoints. The [OpenAPI document](openapi.yaml) describes the implemented sample routes; response schemas and error models are not yet exhaustive. The Next.js route at `/api/v1/overview` independently serves the same local JSON to the browser.
