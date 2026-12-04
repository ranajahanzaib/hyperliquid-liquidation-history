# Current limitations

- Local raw files and the processed sample are kept out of Git. Reproduce them with `make setup` or the documented data commands.
- The checked sample covers one overlapping UTC day plus that month's complete liquidation partition. It does not represent all markets or dates in the published archive.
- Discovery and overview processing use Python with DuckDB. Rust provides domain semantics, a prior-only median/MAD detector, lazy Polars Parquet inspection, a downloader, and an Axum sample API; it does not normalize the source datasets.
- Axum serves the generated one-day overview, top sample markets, sample venues, bounded minute aggregates, detector output, and BTC snapshot summaries. It does not query normalized Parquet or expose fill-level cursor pagination, arbitrary filters, full book levels, slippage, exports, event studies, correlations, or lead-lag analysis.
- The web app has sample-backed explorer summaries, top-market detail, venue comparison, hourly notional heatmap, liquidity summary, provenance and methodology pages. The explorer is grouped by market, not individual fills. Cascade replay lacks fill-level playback; correlation and event-study pages explain why the one-day input is insufficient.
- Market and venue selection, multi-day date ranges, persistent shared filters, command palette, full order-book heatmap and event-study configuration are not part of the sample application.
- The source inventory uses Hugging Face repository metadata. Local schema inspection covers only the downloaded October 2026 sample, so future revisions may differ.
- The Hugging Face copy is a dated snapshot. Coverage can vary by market and venue.
- October 10, 2025 liquidation activity predates the published candle and order-book coverage; price and depth observations are unavailable for that date.
- Order books are one-minute top-20 snapshots, not continuous histories or order-by-order queue data.
- Descriptive results do not imply causality, trader losses, profitable strategies or execution quality.
