# Architecture

## Implemented components

`apps/web` is a Next.js App Router workstation. Its `/api/v1/overview` route serves a locally generated JSON payload and the overview pages render observed sample groupings. `scripts/data_discover.py` inventories the read-only Hugging Face metadata API and records a revision-pinned inventory. `scripts/data_ingest.py` downloads selected public Hugging Face Parquet files with retries, bounded concurrency, atomic writes and LFS SHA-256 verification. `scripts/data_process.py` uses DuckDB to aggregate the sample into an overview payload; `scripts/data_validate.py` checks the selected sample's schemas and basic invariants.

The Cargo workspace contains `liquidation-domain` (identity, position-side semantics and prior-only cascade candidate detection), `liquidation-processing` (lazy Polars Parquet scan and candle validation), `liquidation-ingestion` (local Parquet inventory and downloader), `liquidation-api` (Axum sample endpoints), and the `reservoir` CLI. The Rust API reads the generated overview artifact. Dataset discovery and overview processing use Python and DuckDB.

The Axum service serves sample-derived responses and does not query normalized Parquet. The processor writes a JSON overview; normalized Parquet publication and arbitrary analytical queries are outside the current implementation.

## Target data flow

```mermaid
flowchart LR
  HF[Hugging Face Parquet snapshot] --> ING[Resumable Rust ingestion]
  LOCAL[User supplied Parquet] --> ING
  ING --> RAW[Immutable raw files + manifest]
  RAW --> PROC[Rust and Polars normalization]
  PROC --> PARQ[Partitioned analytical Parquet]
  PARQ --> DUCK[DuckDB query layer]
  DUCK --> API[Axum API]
  API --> WEB[Next.js research interface]
```

The target data flow describes planned capabilities. Full-history normalization, multiple timeframe aggregates, historical baselines, fill-level replay and export, event studies, and production deployment controls are not included in the current implementation.
