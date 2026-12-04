# Data model

The source market key is `venue | asset_class | source_symbol`. Never join on ticker alone. The source distinguishes execution side from the `direction` field that describes the liquidated position. Long/short classification is derived from documented direction suffixes; unknown values remain unknown.

Liquidation fills are observations, not whole liquidation occurrences. Multiple fills can share a transaction. Notional is `abs(price × size)` in the quote currency and is not a loss estimate. Source identifiers and decimal values stay strings when written into JavaScript-facing JSON.

The sample payload contains UTC minute aggregates and a BTC reference market series. It is an analytical summary, not a normalized representation of every source row. See [dataset analysis](DATASET_ANALYSIS.md) for the inspected Parquet types and [limitations](LIMITATIONS.md) for the available coverage.
