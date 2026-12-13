# Data ingestion

## Source and profiles

The upstream source is the public [Hydromancer Reservoir dataset](https://huggingface.co/datasets/Hydromancer/hyperliquid-reservoir). The repository revision is pinned in `data/manifests/source-inventory.json`; the inventory records file paths, byte sizes, Git pointer IDs, LFS SHA-256 values, and Xet hashes. The reproducible `sample` profile downloads the October 8, 2026 UTC liquidation, candle, and perpetual order-book inputs. `research` selects date partitions and `full` requires an explicit confirmation because of its size. The source partitions contain all markets and venues for their period, so market/venue selection occurs during analysis.

```sh
make data-discover
make data-sample
# Example date-bounded research selection:
make data-ingest PROFILE=research ARGS="--start 2026-10-01 --end 2026-10-31"
# Full archive requires deliberate confirmation:
make data-ingest PROFILE=full ARGS=--yes
```

The downloader estimates transfer and disk use before downloading, applies bounded concurrency and retry/backoff, streams byte-progress events, writes files atomically, verifies LFS payload SHA-256, and reuses verified files. It uses public Hugging Face URLs and does not access requester-pays S3. Raw payloads live under `data/raw/` and are ignored by Git.

Select source subsets during date-bounded downloads with `--datasets`:

```sh
make data-ingest PROFILE=research ARGS="--start 2026-10-01 --end 2026-10-31 --datasets liquidations,candles_1m"
```

The source partitions are monthly for liquidations and daily for candles/books. They are not partitioned by market or venue, so dataset/date filters select files while market/venue filters apply to local inspection rows:

```sh
cargo run -p reservoir -- inspect data/raw/liquidations/liquidations_2026-10.parquet coin,dex,timestamp --market BTC --venue hyperliquid
```

The inspection command returns up to 100 projected matching rows. Ingestion/download rejects `--market` and `--venue` instead of silently pretending to filter source files.

## Import local Parquet

`reservoir ingest` imports one or more source files or recursively scans directories. It infers the dataset from the parent folder or filename, validates required source columns and core records, copies accepted files atomically, and records SHA-256 checksums and outcomes in the shared ingestion manifest. Existing matching content is skipped. Files with unreadable Parquet schemas, missing required columns or values, invalid candle OHLC ranges, empty book sides, or a destination name collision are copied to a quarantine directory with a JSON reason sidecar. A file with any invalid rows is quarantined intact so no source rows are silently lost.

```sh
cargo run -p reservoir -- ingest /path/to/incoming \
  --output data/raw \
  --manifest data/manifests/ingestion-manifest.json \
  --quarantine data/quarantine \
  --datasets liquidations,candles_1m \
  --start 2026-10-01 --end 2026-10-31
```

Dataset and date filters apply to source partition names. The ingester emits JSON-lines events for imported, skipped, quarantined, retried, and byte-progress outcomes; the manifest retains source revision, checksums, and file outcomes for audit and repeat ingestion.

## Processing flow

```mermaid
flowchart TD
  DISC[data-discover] --> INV[source-inventory.json]
  SEL[profile/date selection] --> FETCH[reservoir download]
  INV --> FETCH
  FETCH --> MAN[ingestion-manifest.json]
  FETCH --> PARQ[local source Parquet]
  PARQ --> DUCK[DuckDB UTC aggregation]
  DUCK --> OUT[sample-overview.json]
  PARQ --> CANON[reservoir normalize]
  CANON --> TABLES[canonical Parquet and quarantine diagnostics]
  PARQ --> CHECK[data-validate]
```

`make data-process` reads the three local subsets with DuckDB and creates a deterministic summary for the selected UTC date (default `2026-10-08`) at `data/aggregates/sample-overview.json`. It includes all-market liquidation summaries and BTC Hyperliquid perpetual candles, liquidation bars, and sampled top-20 book features. Use the Python script's `--date`, `--data-dir`, and `--output` options when processing another available day. The Rust `reservoir inspect` command uses lazy Polars scans for projected Parquet inspection; `reservoir normalize` creates canonical source-partition Parquet outputs. See [canonical processing](PROCESSING.md) for schemas, rollups, order-book features, slippage estimates, and quarantine behavior.

## Troubleshooting

- `sample files missing`: run `make data-sample`, then `make data-process`.
- Checksum mismatch: remove the affected incomplete local file and rerun the same profile; the downloader verifies before accepting it.
- Insufficient disk space: review the printed estimate and free space before retrying. Do not request the full profile unless the archive fits locally.
- Validation fails on a new source revision: inspect the schema and manifest change before processing; do not assume a column-compatible update.
- Python cannot import DuckDB: run `python3 -m pip install -r requirements-data.txt` (or install into the project `.venv`).
- Web/API still show previous data: regenerate the overview and restart Axum, which loads the JSON at process start.

Run `make data-validate` after processing. The downloader and validation evidence are local manifests; the generated overview is not a replacement for raw Parquet.
