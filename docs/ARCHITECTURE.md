# Architecture

Reservoir is a local-first research workstation. Its current data path is deliberately sample-scoped: Python discovers and downloads pinned public Parquet inputs, DuckDB computes one UTC day's overview, and the web app and Rust API read the generated JSON. Rust also contains ingestion, inspection, domain analytics, and API components; the presence of those crates does not imply a full-history warehouse is deployed.

```mermaid
flowchart LR
  HF[Hugging Face dataset revision] --> INV[data-discover: source inventory]
  HF --> DL[reservoir download: bounded, verified files]
  DL --> RAW[data/raw: local Parquet]
  RAW --> PROC[data-process: DuckDB sample aggregation]
  PROC --> JSON[data/aggregates/sample-overview.json]
  JSON --> WEB[Next.js workstation]
  JSON --> API[Axum sample API]
  WEB -->|cascade and snapshot requests| API
  RAW --> VAL[data-validate: sample checks]
```

## Components and ownership

| Component | Responsibility | Current boundary |
| --- | --- | --- |
| `scripts/data_discover.py` | Record the upstream file inventory and revision | Public metadata; does not download payloads |
| `crates/cli` (`reservoir`) | Inventory, inspect, and download Parquet profiles | Downloads are resumable and checksum-verified |
| `scripts/data_process.py` | Aggregate source Parquet with DuckDB | Produces a single-day JSON overview, not normalized tables |
| `scripts/data_validate.py` | Check source schemas and sample invariants | Checks selected source files only |
| `crates/domain` | Identity semantics and prior-only cascade candidates | Detector is a research method, not a causal model |
| `crates/api` | Serve sample summaries and cascade calculations | Loads one overview JSON at process start |
| `apps/web` | Render the research UI and same-origin routes | All displayed history is bounded by local inputs |

The Rust processing crate offers lazy Parquet inspection and bounded-memory canonical normalization for liquidation, candle, and order-book source partitions. It writes partition-scoped Parquet outputs and structured quarantine diagnostics. The sample overview processor remains Python and DuckDB; there is no DuckDB-backed query service or cross-partition publication workflow yet.

## Local request flow

The browser fetches the generated overview through the Next.js route. Cascade and order-book snapshot requests are proxied by the web server to the Axum service using `ANALYTICS_API_URL`. The API reads `OVERVIEW_JSON` once at startup; regenerate the JSON and restart the API to load new data. Both services mount/read data without writing to the sample.

## Rebuild and diagnose

```sh
make setup                 # first-time dependencies, sample, process, validation
make data-process          # rebuild JSON after raw inputs or date selection change
make data-validate         # validate selected source files
cargo run -p reservoir -- inventory data/raw
```

If a source file is absent, run `make data-sample`. If API startup reports missing or invalid overview JSON, run `make data-process`; if the browser shows old data, restart both the API (which loads once) and the web development server. See [ingestion](INGESTION.md), [data quality](DATA_QUALITY.md), and [deployment](DEPLOYMENT.md).

## Planned capabilities

Partitioned normalized datasets, arbitrary analytical queries, all-market candle and book histories, fill-level replay/export, event studies, and hosted production controls are not part of the current implementation. See [limitations](LIMITATIONS.md) for interpretation boundaries.
