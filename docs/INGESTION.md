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

The downloader estimates transfer and disk use before downloading, applies bounded concurrency and retry/backoff, writes files atomically, verifies LFS payload SHA-256, and reuses verified files. It uses public Hugging Face URLs and does not access requester-pays S3. Raw payloads live under `data/raw/` and are ignored by Git.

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
  PARQ --> CHECK[data-validate]
```

`make data-process` reads the three local subsets with DuckDB and creates a deterministic summary for the selected UTC date (default `2026-10-08`) at `data/aggregates/sample-overview.json`. It includes all-market liquidation summaries and BTC Hyperliquid perpetual candles, liquidation bars, and sampled top-20 book features. Use the Python script's `--date`, `--data-dir`, and `--output` options when processing another available day. The Rust `reservoir inspect` command uses lazy Polars scans for projected Parquet inspection; it does not perform the sample JSON aggregation.

## Troubleshooting

- `sample files missing`: run `make data-sample`, then `make data-process`.
- Checksum mismatch: remove the affected incomplete local file and rerun the same profile; the downloader verifies before accepting it.
- Insufficient disk space: review the printed estimate and free space before retrying. Do not request the full profile unless the archive fits locally.
- Validation fails on a new source revision: inspect the schema and manifest change before processing; do not assume a column-compatible update.
- Python cannot import DuckDB: run `python3 -m pip install -r requirements-data.txt` (or install into the project `.venv`).
- Web/API still show previous data: regenerate the overview and restart Axum, which loads the JSON at process start.

Run `make data-validate` after processing. The downloader and validation evidence are local manifests; the generated overview is not a replacement for raw Parquet.
