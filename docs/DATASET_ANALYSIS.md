# Dataset analysis

## Source and revision

The required public Hugging Face snapshot is `Hydromancer/hyperliquid-reservoir`, observed at revision `6b40203b4363771c26d4b1ecfda7dca92263e3d4` (repository metadata last modified 2026-11-19). Its card declares `cc-by-4.0`. Attribute the source to **Hydromancer, Reservoir** and include the license link in redistributed work. The repository listing and dataset card were inspected on 2026-12-04.

The dataset card reports these three subsets:

| Subset             | Published coverage            | Published contents                                              |
| ------------------ | ----------------------------- | --------------------------------------------------------------- |
| `liquidations`     | 2025-07-28 through 2026-11-17 | 7,862,966 fills; one file per month, all venues together        |
| `candles_1m`       | 2025-11-18 through 2026-11-17 | 112,733,388 rows; one file per day, includes perps, spot, HIP-4 |
| `orderbooks_perps` | 2025-12-15 through 2026-11-17 | 149,049,153 snapshots; minute samples, top 20 levels per side   |

These are dataset-card totals and date boundaries, not local counts. `python3 scripts/data_discover.py` captures every listed path, byte size, LFS payload hash, Xet hash and the repository revision without downloading Parquet data. The discovery call does not access the requester-pays S3 bucket. The reproducible 2026-10-08 overlapping sample has been downloaded and inspected locally.

## Source field mapping (from the dataset card)

- Liquidation rows: `timestamp`, `coin`, `dex`, `side`, `direction`, `liquidation_method`, `price`, `size`, `liquidation_mark_px`, `realized_pnl`, `start_position`, `fee`, `fee_token`, `address`, `tx_hash`, `order_id`, `trade_id`, plus other fill fields. Decimal fields retain source precision; unsigned identifiers serialize as strings in JavaScript-facing JSON.
- `direction` semantics distinguish `Close Long` / `Close Short` and `Liquidated Cross Long` / `Liquidated Isolated Long` (and short variants). Position-side classification follows documented suffixes; execution `side` is a separate property. Market and backstop rows are both present; backstop rows have `crossed=false`. Several fill rows can share a `tx_hash`, so fills and liquidation occurrences are distinct.
- Candles: `minute`, `coin`, `dex`, `asset_class`, `open`, `high`, `low`, `close`, `volume`. Keep `asset_class='perp'` in the core perp view. Minutes without trades are absent, not zero-valued candles.
- Perp books: `coin`, `dex`, `time`, `block_time_ms`, `block_number`, nested `bids` and `asks`; levels contain `px`, `sz`, and `n`. Price and size are text to preserve exact values. Snapshots are observations once a minute, not continuous books.

## Coverage limitations

The October 10, 2025 liquidation event is present in the liquidation subset; candles and order books in this published snapshot start later. Liquidation activity for that interval can be analyzed, while price and depth remain unavailable. The archive can contain other source parts, including the separate `crash_fills` subset; those parts are outside this application's selected source scope. Missing candle and book observations are not inferred.

Coverage is not uniform by market or venue. Market identity uses `(dex, asset_class, coin)` rather than ticker alone. The dataset card lists venue-prefixed names such as `xyz:MSFT`, spot IDs such as `@107`, and HIP-4 IDs beginning with `#`. Perpetual comparisons are scoped to verified perpetual instruments.

## Limitations and attribution

The source inventory covers all listed files in the three published subsets. The local inspection covers only the selected October 2026 partitions; schema details below are observations of the downloaded revision and can change in future revisions. The published Hugging Face snapshot is dated and is not updated daily. Source: [Hydromancer Reservoir dataset card](https://huggingface.co/datasets/Hydromancer/hyperliquid-reservoir), [Reservoir documentation](https://docs.hydromancer.xyz/reservoir). Licensed CC BY 4.0.

## Physical Parquet schema observed locally

Inspected with DuckDB 2.0.1 from the pinned revision on the October 2026 sample. `DESCRIBE` reports all listed source columns as nullable. Values below are the actual Parquet logical types after DuckDB reads the files.

| Subset             | Observed columns and types                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |         Sample rows |
| ------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------: |
| `liquidations`     | `coin VARCHAR`, `dex VARCHAR`, `asset_class VARCHAR`, `base_symbol VARCHAR`, `quote_symbol VARCHAR`, `price DECIMAL(20,10)`, `size DECIMAL(20,10)`, `side VARCHAR`, `timestamp TIMESTAMP WITH TIME ZONE`, `direction VARCHAR`, `realized_pnl DECIMAL(20,10)`, `tx_hash VARCHAR`, `order_id UBIGINT`, `trade_id UBIGINT`, `fee DECIMAL(20,10)`, `fee_token VARCHAR`, `address VARCHAR`, `crossed BOOLEAN`, `start_position DECIMAL(20,10)`, `client_order_id VARCHAR`, `builder VARCHAR`, `builder_fee DECIMAL(20,10)`, `deployer_fee DECIMAL(20,10)`, `priority_gas DECIMAL(20,10)`, `twap_id UBIGINT`, `is_liquidation BOOLEAN`, `liquidation_mark_px DECIMAL(20,10)`, `liquidation_method VARCHAR` |   649,306 (October) |
| `candles_1m`       | `minute TIMESTAMP WITH TIME ZONE`, `coin VARCHAR`, `dex VARCHAR`, `asset_class VARCHAR`, `open/high/low/close DECIMAL(20,10)`, `volume DECIMAL(38,10)`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | 371,420 (October 8) |
| `orderbooks_perps` | `coin VARCHAR`, `dex VARCHAR`, `time TIMESTAMP` (no zone in the Parquet logical type), `block_time_ms BIGINT`, `block_number UBIGINT`, `bids/asks STRUCT(px VARCHAR, sz VARCHAR, n UINTEGER)[]`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | 483,840 (October 8) |

The source card defines timestamps as UTC; the order-book `time` column lacks a timezone annotation and is interpreted as UTC by source contract. Candle time and liquidation event time retain timezone-aware types. Source numeric values are fixed precision decimals, not binary floating-point fields. IDs are unsigned 64-bit integers and serialize as strings in JavaScript-facing JSON. Bid/ask levels are arrays of nested structs with text price/size and unsigned order counts.

The checked October 8 book file has 336 distinct markets across five venues and 4–20 levels per side. All 483,840 records had non-empty sides and uncrossed best quotes. All 371,420 candle rows passed the OHLC invariant check.

## Sample event inspection

With DuckDB `TimeZone=UTC`, October 8 ranks first among October 2026 days by `SUM(ABS(price × size))` in the raw liquidation partition: 80,887 fills, 288 markets, four venues, all quote currency USDC, totaling 336,699,429.533997 USDC of absolute executed fill notional. This is an observed sample statistic, not trader losses, realized PnL or a causal claim. That date has candles and book snapshots, so it is selected as the overlapping sample. Day boundaries use UTC, matching the source contract and timezone-aware liquidation and candle fields. In UTC, the liquidation source has 3,734 fills on October 10, 2026; the separate October 10, 2025 liquidation event predates the candle/book subset starts.
