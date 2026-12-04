# Available analytics

The sample processor uses DuckDB over local source Parquet with `TimeZone='UTC'`.

- Daily absolute executed fill notional is `SUM(ABS(price × size))`. It remains quote-currency notional; for the selected sample the quote is USDC. It is not realized PnL, trader loss, or a liquidation occurrence count.
- Liquidated position side is derived from the documented `direction` suffix (`Long` or `Short`). Unknown semantics are retained as unknown; execution `side` is not used for this classification.
- A liquidation row is a fill. Fills that share `tx_hash` can belong to one transaction; neither fill count nor unique transactions are presented as unique liquidation episodes.
- BTC price is the one-minute Hyperliquid BTC perpetual close, normalized to the first observed close in the selected day. Missing candle observations are not filled in.
- BTC liquidation bars group BTC/Hyperliquid perpetual fills by UTC minute and show long/short quote notional.
- BTC top-20 depth sums observed price × size per side for each sampled book. Mean spread is `(best ask − best bid) / mid × 10,000` basis points. The mean top-20 bid/ask sum is across observed snapshots only.
- One-minute order-book snapshots are not treated as a continuously reconstructed book. No market impact or execution quality is inferred.

The application includes a configurable sample cascade detector; its method and limits are documented in [cascade detection](CASCADE_DETECTION.md). Lead/lag analysis, event studies, and synchronized cross-market statistics are outside the current sample implementation.
