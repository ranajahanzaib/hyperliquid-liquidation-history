# Hyperliquid Liquidation History Explorer

A local-first research workstation for investigating forced liquidations against historical prices and sampled order-book depth across Hyperliquid and HIP-3 venues. Built around Hydromancer Reservoir, it explicitly distinguishes source archive coverage from data actually present on disk.

![Hyperliquid Liquidation History Explorer Overview](docs/screenshots/overview.png)
_Overview workstation displaying the October 8, 2026 UTC sample: `$336.7M` executed liquidation fill notional across `80,887` fills, `288` markets, and `4` venues, alongside BTC perpetual price/liquidation series, sampled top-20 order-book depth, and venue flow._

## Problem & Motivation

Analyzing forced liquidations on decentralized perpetual exchanges requires aligning fill-level liquidation records with contemporaneous trade prices and order-book liquidity without conflating venue identities or fabricating missing history. This project provides:

- **Explicit coverage separation:** Tracks what exists in the upstream Hugging Face archive versus what has been downloaded and processed locally.
- **Venue-aware market identity:** Preserves `venue` (`hyperliquid`, `xyz`, `io`, `para`) alongside `coin` and `asset_class` so cross-venue tickers are never merged silently.
- **Prior-only cascade detection:** Identifies elevated liquidation episodes using a rolling median/MAD detector computed strictly from preceding activity (no lookahead).
- **Interactive research UI & sample API:** Combines a Next.js App Router interface with a Rust/Axum API and Polars/DuckDB data tooling.

## Showcase

### Cascade Candidates

Prior-only rolling median/MAD cascade candidates across the sample day.

![Cascade Candidates](docs/screenshots/cascades.png)

### Cascade Replay

Minute-by-minute replay of BTC price response, observed top-20 order-book depth, and event feeds.

![Cascade Replay](docs/screenshots/cascade-replay.png)

### Liquidation Explorer

Markets ranked by observed liquidation notional across Hyperliquid and HIP-3 venues.

![Liquidation Explorer](docs/screenshots/explorer.png)

### Liquidity Laboratory

Minute-sampled BTC top-20 bid/ask depth and spreads across the UTC day.

![Liquidity Laboratory](docs/screenshots/liquidity.png)

### Hourly Activity Heatmap

Liquidation notional grouped by UTC hour, highlighting peak activity windows.

![Hourly Activity Heatmap](docs/screenshots/heatmap.png)

## Quick Start

Requirements: macOS, Linux, or Windows under WSL; Node.js, pnpm, Python 3, and a Rust toolchain.

```bash
make setup
make dev
```

`make setup` installs web dependencies, creates a project-local Python virtual environment with DuckDB, inventories the public Hugging Face snapshot, downloads the bounded October 8, 2026 sample, builds the local overview payload, and validates its invariants. It does not access the requester-pays S3 bucket or download the full archive.

Open the URL printed by Next.js (default `http://localhost:3000`). Run the Axum API in a separate terminal to power cascade and snapshot routes:

```bash
make api
```

The Axum API defaults to `http://127.0.0.1:8080`. To use custom ports, set `API_ADDR` for `liquidation-api` and `ANALYTICS_API_URL` for Next.js (see `.env.example` and [API documentation](docs/API.md)).

## Dataset and Sample

The upstream dataset is [Hydromancer Reservoir on Hugging Face](https://huggingface.co/datasets/Hydromancer/hyperliquid-reservoir), licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Redistributed data requires credit to Hydromancer, Reservoir. On the inspected snapshot, the three subsets total about 23.44 GB. The default sample is about 0.11 GB and uses the pinned repository revision recorded in `data/manifests/source-inventory.json`.

October 8, 2026 is the highest absolute executed liquidation fill notional day in the October partition under UTC grouping. It contains `80,887` fills across `288` markets and `4` venues (USDC quote), with overlapping 1-minute candles and sampled order books. Reported notional reflects executed fill notional, not trader losses or realized PnL. The October 10, 2025 liquidation episode predates published candle and order-book coverage; no price or depth history is fabricated for it.

Raw Parquet files stay local and are ignored by Git. The source inventory, ingestion manifest, and validation report record revision, file checksums, and sample provenance.

## Data & CLI Commands

After `make setup`:

- `make data-discover` — refreshes the read-only Hugging Face repository inventory.
- `make data-sample` — downloads the bounded sample profile.
- `make data-ingest PROFILE=research ARGS="--start 2026-10-01 --end 2026-10-31"` — fetches selected date partitions with bounded concurrency and SHA-256 verification.
- `make data-ingest PROFILE=full ARGS=--yes` — requests the full profile after printing its size estimate (omit `--yes` to confirm interactively for profiles over 1 GiB).
- `make data-ingest PROFILE=research ARGS="--start 2026-10-01 --end 2026-10-31 --datasets liquidations,candles_1m"` — limits downloads to selected source subsets and date partitions. Source files are not partitioned by market or venue.
- `make data-process` — generates `data/aggregates/sample-overview.json` using DuckDB.
- `make data-validate` — checks schemas, UTC coverage, OHLC consistency, and empty/crossed order-book sides.
- `cargo run -p reservoir -- inventory data/raw` — inventories local Parquet files and sizes.
- `cargo run -p reservoir -- ingest /path/to/incoming --output data/raw` — validates, de-duplicates, imports, or quarantines local source Parquet and updates the ingestion manifest.
- `cargo run -p reservoir -- inspect data/raw/liquidations/liquidations_2026-10.parquet coin,dex,timestamp --market BTC --venue hyperliquid` — lazily projects and filters local Parquet rows via Polars.
- `cargo run -p reservoir -- normalize data/raw/liquidations/liquidations_2026-10.parquet --dataset liquidations --revision SOURCE_SHA --output data/processed` — validates and normalizes source partitions, writing canonical Parquet and quarantine diagnostics.

To refresh the local Python data environment directly:

```bash
.venv/bin/pip install -r requirements-data.txt
```

## Testing & Build

```bash
make test         # Runs Python unit tests and Rust workspace tests
make rust-build   # Compiles the Rust workspace
make build        # Builds the Next.js production bundle
```

## Architecture and Scope

- **Next.js (`apps/web`)**: App Router research interface serving sample-backed liquidation totals, BTC price and liquidation series, sampled top-20 depth, venue totals, market rankings, an hourly notional heatmap, cascade replay, coverage, and methodology views with dark and light themes.
- **Rust Workspace (`crates/`)**:
  - `liquidation-domain` — market identity, position-side semantics, and prior-only cascade candidate detection.
  - `liquidation-processing` — bounded-memory canonical Parquet normalization, rollups, order-book features, slippage estimates, and quarantine diagnostics.
  - `liquidation-ingestion` — local Parquet inventory and resumable downloader.
  - `liquidation-api` — Axum sample API serving market/venue summaries, bounded minute aggregates, cascade candidates/replay, and BTC order-book snapshots.
  - `reservoir` — CLI for inventory, inspection, and profile-based downloads.
- **Python & DuckDB (`scripts/`)**: Discovery, ingestion helpers, deterministic sample aggregation, and invariant validation.

The current release is a sample-scoped research application. Canonical Parquet normalization is available locally, while the API and UI do not yet query the full Parquet history. Fill-level pagination, all-market candle browsing, fill-level replay, API-backed historical slippage, multi-period event studies, correlations, data exports, and browser end-to-end tests are not included. Docker and Compose files are provided for local deployment; hosted production deployment has not been verified.

Further documentation: [canonical processing](docs/PROCESSING.md) · [architecture](docs/ARCHITECTURE.md) · [API](docs/API.md) · [dataset analysis](docs/DATASET_ANALYSIS.md) · [XYZ cash-open liquidation analysis](docs/XYZ_OPEN_ANALYSIS.md) · [cascade method](docs/CASCADE_DETECTION.md) · [order-book method](docs/ORDERBOOK_METHODOLOGY.md) · [performance](docs/PERFORMANCE.md) · [deployment](docs/DEPLOYMENT.md) · [limitations](docs/LIMITATIONS.md).

## Community

See the [contribution guide](CONTRIBUTING.md), [Code of Conduct](CODE_OF_CONDUCT.md), and [security policy](.github/SECURITY.md).

## License & Custom Work

[![Hire me](https://img.shields.io/badge/Open%20to%20work-work%40withrana.com-brightgreen)](mailto:work@withrana.com) [![LinkedIn](https://img.shields.io/badge/LinkedIn-workwithrana-0A66C2?style=flat&logo=linkedin&logoColor=white)](https://www.linkedin.com/in/workwithrana)
[![Upwork](https://img.shields.io/badge/Upwork-Hire%20Me-14A800?style=flat&logo=upwork&logoColor=white)](https://www.upwork.com/freelancers/~01bbcf6edb91a8df5f)
[![Contra](https://img.shields.io/badge/Contra-Hire%20Me-000000?style=flat)](https://contra.com/ranajahanzaib/)

**License:** MIT, see [LICENSE](LICENSE). Free for personal, academic, and commercial use. The separately sourced Hydromancer Reservoir data is licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/); the software license does not replace the dataset's attribution and license terms.

**Author:** Rana Jahanzaib

**Need this built for your stack?** Email me what you're working on: work@withrana.com
