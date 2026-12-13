#!/usr/bin/env python3
"""Build a deterministic one-day analytical payload from locally ingested Parquet."""
import argparse
import datetime as dt
import json
import pathlib
import re
import tempfile

import duckdb

ROOT = pathlib.Path(__file__).resolve().parents[1]

def rows(connection, sql, params=()):
    return connection.execute(sql, list(params)).fetchall()

def coverage_calendar(inventory, ingestion, daily_activity):
    documented = {}
    for line in (ROOT / "docs/DATASET_ANALYSIS.md").read_text().splitlines():
        for dataset in ("liquidations", "candles_1m", "orderbooks_perps"):
            if line.startswith(f"| `{dataset}`"):
                bounds = re.findall(r"\d{4}-\d{2}-\d{2}", line)
                if len(bounds) >= 2:
                    documented[dataset] = (dt.date.fromisoformat(bounds[0]), dt.date.fromisoformat(bounds[1]))
    if set(documented) != {"liquidations", "candles_1m", "orderbooks_perps"}:
        raise SystemExit("dataset coverage bounds are missing from docs/DATASET_ANALYSIS.md")
    source_files = {
        dataset: {entry["path"].split("/", 1)[1] for entry in details["paths"]}
        for dataset, details in inventory["datasets"].items()
    }
    local_files = {entry["source_path"]: entry["status"] for entry in ingestion.get("files", [])}
    daily_liquidations = {}
    for row in daily_activity:
        day = row[3].isoformat()
        daily_liquidations[day] = daily_liquidations.get(day, 0) + row[4]

    start = min(bounds[0] for bounds in documented.values())
    end = max(bounds[1] for bounds in documented.values())
    calendar = []
    day = start
    while day <= end:
        date = day.isoformat()
        states = {}
        for dataset, (first, last) in documented.items():
            if day < first or day > last:
                states[dataset] = "unavailable"
                continue
            if dataset == "liquidations":
                source_path = f"liquidations/liquidations_{day:%Y-%m}.parquet"
            else:
                source_path = f"{dataset}/{dataset}_{date}.parquet"
            if source_path.split("/", 1)[1] not in source_files[dataset]:
                states[dataset] = "missing"
                continue
            status = local_files.get(source_path)
            if status is None or status == "quarantined":
                states[dataset] = "partial"
            elif dataset == "liquidations" and daily_liquidations.get(date, 0) == 0:
                states[dataset] = "zero_activity"
            else:
                states[dataset] = "observed"
        calendar.append({"date_utc": date, "datasets": states})
        day += dt.timedelta(days=1)
    return calendar

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--date", default="2026-10-08")
    parser.add_argument("--data-dir", default="data/raw")
    parser.add_argument("--output", default="data/aggregates/sample-overview.json")
    args = parser.parse_args()
    day = dt.date.fromisoformat(args.date)
    base = pathlib.Path(args.data_dir)
    liquidations = base / "liquidations" / f"liquidations_{day:%Y-%m}.parquet"
    candles = base / "candles_1m" / f"candles_1m_{day:%Y-%m-%d}.parquet"
    books = base / "orderbooks_perps" / f"orderbooks_perps_{day:%Y-%m-%d}.parquet"
    missing = [str(p) for p in (liquidations, candles, books) if not p.exists()]
    if missing:
        raise SystemExit("sample files missing; run make data-sample first: " + ", ".join(missing))
    connection = duckdb.connect()
    connection.execute("SET TimeZone='UTC'")
    source_inventory = json.loads((ROOT / "data/manifests/source-inventory.json").read_text())
    ingestion_manifest = json.loads((ROOT / "data/manifests/ingestion-manifest.json").read_text())
    validation_report = json.loads((ROOT / "data/manifests/validation-report.json").read_text())
    liq, can, book = map(lambda p: p.as_posix(), (liquidations, candles, books))
    day_param = day.isoformat()
    stats = rows(connection, """SELECT count(*) AS fills,
      sum(abs(price * size)) AS notional,
      count(DISTINCT coin) AS markets,
      count(DISTINCT dex) AS venues,
      count(*) FILTER (WHERE liquidation_method='backstop') AS backstop_fills,
      count(*) FILTER (WHERE direction LIKE '%Long') AS long_fills,
      count(*) FILTER (WHERE direction LIKE '%Short') AS short_fills,
      count(*) FILTER (WHERE direction NOT LIKE '%Long' AND direction NOT LIKE '%Short') AS unknown_side_fills,
      min(timestamp), max(timestamp)
      FROM read_parquet(?) WHERE CAST(timestamp AS DATE)=?""", (liq, day_param))[0]
    if stats[0] == 0:
        raise SystemExit(f"no liquidation fills for UTC day {day_param}")
    market_stats = rows(connection, """SELECT dex, asset_class, coin, count(*) AS fills,
      sum(abs(price * size)) AS notional,
      count(DISTINCT tx_hash) AS transactions,
      count(*) FILTER (WHERE direction LIKE '%Long') AS long_fills,
      count(*) FILTER (WHERE direction LIKE '%Short') AS short_fills,
      sum(abs(price * size)) FILTER (WHERE direction LIKE '%Long') AS long_notional,
      sum(abs(price * size)) FILTER (WHERE direction LIKE '%Short') AS short_notional
      FROM read_parquet(?) WHERE CAST(timestamp AS DATE)=?
      GROUP BY dex, asset_class, coin ORDER BY notional DESC""", (liq, day_param))
    venues = rows(connection, """SELECT dex, count(*) AS fills, sum(abs(price * size)) AS notional,
      count(DISTINCT (asset_class, coin)) AS markets,
      count(*) FILTER (WHERE direction LIKE '%Long') AS long_fills,
      count(*) FILTER (WHERE direction LIKE '%Short') AS short_fills,
      sum(abs(price * size)) FILTER (WHERE direction LIKE '%Long') AS long_notional,
      sum(abs(price * size)) FILTER (WHERE direction LIKE '%Short') AS short_notional,
      count(*) FILTER (WHERE liquidation_method='backstop') AS backstop_fills
      FROM read_parquet(?) WHERE CAST(timestamp AS DATE)=? GROUP BY dex ORDER BY notional DESC""", (liq, day_param))
    timeline = rows(connection, """SELECT date_trunc('minute', timestamp) AS minute,
      sum(abs(price * size)) FILTER (WHERE direction LIKE '%Long') AS long_notional,
      sum(abs(price * size)) FILTER (WHERE direction LIKE '%Short') AS short_notional,
      sum(abs(price * size)) FILTER (WHERE direction NOT LIKE '%Long' AND direction NOT LIKE '%Short') AS unknown_notional,
      count(*) AS fills
      FROM read_parquet(?) WHERE CAST(timestamp AS DATE)=?
      GROUP BY 1 ORDER BY 1""", (liq, day_param))
    price = rows(connection, """SELECT minute, open, high, low, close, volume FROM read_parquet(?)
      WHERE CAST(minute AS DATE)=? AND asset_class='perp' AND dex='hyperliquid' AND coin='BTC'
      ORDER BY minute""", (can, day_param))
    market_prices = rows(connection, """SELECT dex, asset_class, coin,
      time_bucket(INTERVAL '15 minutes', minute) AS bucket,
      first(close ORDER BY minute) AS open,
      max(high) AS high, min(low) AS low,
      last(close ORDER BY minute) AS close, sum(volume) AS volume
      FROM read_parquet(?) WHERE CAST(minute AS DATE)=? AND asset_class='perp'
      GROUP BY dex, asset_class, coin, 4 ORDER BY dex, asset_class, coin, 4""", (can, day_param))
    btc_timeline = rows(connection, """SELECT date_trunc('minute', timestamp) AS minute,
      sum(abs(price*size)) FILTER (WHERE direction LIKE '%Long') AS long_notional,
      sum(abs(price*size)) FILTER (WHERE direction LIKE '%Short') AS short_notional,
      count(*) FILTER (WHERE direction LIKE '%Long') AS long_fills,
      count(*) FILTER (WHERE direction LIKE '%Short') AS short_fills,
      count(*) AS fills
      FROM read_parquet(?) WHERE CAST(timestamp AS DATE)=? AND asset_class='perp' AND dex='hyperliquid' AND coin='BTC'
      GROUP BY 1 ORDER BY 1""", (liq, day_param))
    venue_timeline = rows(connection, """SELECT dex, date_trunc('minute', timestamp) AS minute,
      sum(abs(price * size)) AS notional, count(*) AS fills,
      sum(abs(price * size)) FILTER (WHERE direction LIKE '%Long') AS long_notional,
      sum(abs(price * size)) FILTER (WHERE direction LIKE '%Short') AS short_notional
      FROM read_parquet(?) WHERE CAST(timestamp AS DATE)=?
      GROUP BY dex, 2 ORDER BY dex, 2""", (liq, day_param))
    market_timeline = rows(connection, """SELECT dex, asset_class, coin, date_trunc('minute', timestamp) AS minute,
      sum(abs(price * size)) FILTER (WHERE direction LIKE '%Long') AS long_notional,
      sum(abs(price * size)) FILTER (WHERE direction LIKE '%Short') AS short_notional,
      sum(abs(price * size)) FILTER (WHERE direction NOT LIKE '%Long' AND direction NOT LIKE '%Short') AS unknown_notional,
      count(*) AS fills FROM read_parquet(?) WHERE CAST(timestamp AS DATE)=?
      GROUP BY dex, asset_class, coin, 4 ORDER BY dex, asset_class, coin, 4""", (liq, day_param))
    daily_activity = rows(connection, """SELECT dex, asset_class, coin, CAST(timestamp AS DATE) AS day,
      count(*) AS fills, sum(abs(price * size)) AS notional
      FROM read_parquet(?) WHERE date_trunc('month', timestamp)=CAST(? || '-01' AS DATE)
      GROUP BY dex, asset_class, coin, 4 ORDER BY 4, dex, coin""", (liq, day.strftime("%Y-%m")))
    largest_fills = rows(connection, """WITH ranked AS (
      SELECT dex, asset_class, coin, timestamp, direction, price, size,
      abs(price * size) AS notional,
      row_number() OVER (PARTITION BY dex, asset_class, coin ORDER BY abs(price * size) DESC) AS rank
      FROM read_parquet(?) WHERE CAST(timestamp AS DATE)=?
      ) SELECT dex, asset_class, coin, timestamp, direction, price, size, notional
      FROM ranked WHERE rank <= 8 ORDER BY notional DESC""", (liq, day_param))
    size_distribution = rows(connection, """WITH fills AS (
      SELECT dex, asset_class, coin, abs(price * size) AS notional FROM read_parquet(?)
      WHERE CAST(timestamp AS DATE)=? AND price IS NOT NULL AND size IS NOT NULL
      ), buckets AS (
      SELECT dex, asset_class, coin, ntile(10) OVER (PARTITION BY dex, asset_class, coin ORDER BY notional) AS bucket, notional FROM fills
      ) SELECT dex, asset_class, coin, bucket, min(notional), max(notional), count(*) FROM buckets
      GROUP BY dex, asset_class, coin, bucket ORDER BY dex, asset_class, coin, bucket""", (liq, day_param))
    duplicate_liquidation_rows = rows(connection, """SELECT
      (SELECT count(*) FROM read_parquet(?)) -
      (SELECT count(*) FROM (SELECT DISTINCT * FROM read_parquet(?)))""", (liq, liq))[0][0]
    duplicate_candle_minutes = rows(connection, """SELECT count(*) - count(DISTINCT (dex, asset_class, coin, minute))
      FROM read_parquet(?) WHERE CAST(minute AS DATE)=?""", (can, day_param))[0][0]
    duplicate_orderbook_snapshots = rows(connection, """SELECT count(*) - count(DISTINCT (dex, coin, time))
      FROM read_parquet(?) WHERE CAST(time AS DATE)=?""", (book, day_param))[0][0]
    depth = rows(connection, """SELECT time,
      try_cast(bids[1].px AS DECIMAL(38,18)) AS best_bid,
      try_cast(asks[1].px AS DECIMAL(38,18)) AS best_ask,
      sum(try_cast(level.px AS DECIMAL(28,8))*try_cast(level.sz AS DECIMAL(28,8))) FILTER (WHERE side='bid') AS bid_depth,
      sum(try_cast(level.px AS DECIMAL(28,8))*try_cast(level.sz AS DECIMAL(28,8))) FILTER (WHERE side='ask') AS ask_depth
      FROM (
        SELECT time,bids,asks,unnest(bids) AS level,'bid' AS side FROM read_parquet(?) WHERE coin='BTC' AND dex='hyperliquid'
        UNION ALL
        SELECT time,bids,asks,unnest(asks) AS level,'ask' AS side FROM read_parquet(?) WHERE coin='BTC' AND dex='hyperliquid'
      ) levels WHERE CAST(time AS DATE)=? AND bids IS NOT NULL AND asks IS NOT NULL
      GROUP BY time,bids,asks ORDER BY time""", (book, book, day_param))
    # Keep monetary values serialized as decimal strings; JS clients must not infer extra precision.
    decimal = lambda value: None if value is None else format(value, "f")
    payload = {
        "source": "Hydromancer Reservoir",
        "license": "CC BY 4.0",
        "source_revision": source_inventory["revision"],
        "profile": "sample",
        "date_utc": day_param,
        "generated_at_utc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "coverage": {"liquidations": True, "candles": True, "orderbooks_perps": True, "candle_market": "hyperliquid|perp|BTC", "book_market": "hyperliquid|perp|BTC", "snapshot_interval": "1m"},
        "summary": {"fills": stats[0], "executed_fill_notional_usdc": decimal(stats[1]), "markets": stats[2], "venues": stats[3], "backstop_fills": stats[4], "long_position_fills": stats[5], "short_position_fills": stats[6], "unknown_side_fills": stats[7], "first_fill_utc": stats[8].isoformat(), "last_fill_utc": stats[9].isoformat()},
        "venue_totals": [{"venue": r[0], "fills": r[1], "notional_usdc": decimal(r[2]), "markets": r[3], "long_fills": r[4], "short_fills": r[5], "long_notional_usdc": decimal(r[6]), "short_notional_usdc": decimal(r[7]), "backstop_fills": r[8]} for r in venues],
        "top_markets": [{"market_id": f"{r[0]}|{r[1]}|{r[2]}", "venue": r[0], "asset_class": r[1], "coin": r[2], "fills": r[3], "notional_usdc": decimal(r[4]), "transactions": r[5], "long_fills": r[6], "short_fills": r[7], "long_notional_usdc": decimal(r[8]), "short_notional_usdc": decimal(r[9])} for r in market_stats[:12]],
        "markets": [{"market_id": f"{r[0]}|{r[1]}|{r[2]}", "venue": r[0], "asset_class": r[1], "coin": r[2], "fills": r[3], "notional_usdc": decimal(r[4]), "transactions": r[5], "long_fills": r[6], "short_fills": r[7], "long_notional_usdc": decimal(r[8]), "short_notional_usdc": decimal(r[9])} for r in market_stats],
        "venue_liquidations_by_minute": [{"venue": r[0], "timestamp_utc": r[1].isoformat(), "notional_usdc": decimal(r[2]), "fills": r[3], "long_notional_usdc": decimal(r[4]), "short_notional_usdc": decimal(r[5])} for r in venue_timeline],
        "market_liquidations_by_minute": [{"market_id": f"{r[0]}|{r[1]}|{r[2]}", "timestamp_utc": r[3].isoformat(), "long_notional_usdc": decimal(r[4]), "short_notional_usdc": decimal(r[5]), "unknown_notional_usdc": decimal(r[6]), "fills": r[7]} for r in market_timeline],
        "daily_liquidation_activity": [{"market_id": f"{r[0]}|{r[1]}|{r[2]}", "date_utc": r[3].isoformat(), "fills": r[4], "notional_usdc": decimal(r[5])} for r in daily_activity],
        "largest_fills": [{"venue": r[0], "asset_class": r[1], "coin": r[2], "timestamp_utc": r[3].isoformat(), "position_side": r[4], "price": decimal(r[5]), "size": decimal(r[6]), "notional_usdc": decimal(r[7])} for r in largest_fills],
        "liquidation_size_distribution": [{"market_id": f"{r[0]}|{r[1]}|{r[2]}", "bucket": r[3], "min_notional_usdc": decimal(r[4]), "max_notional_usdc": decimal(r[5]), "fills": r[6]} for r in size_distribution],
        "liquidations_by_minute": [{"timestamp_utc": r[0].isoformat(), "long_notional_usdc": decimal(r[1]), "short_notional_usdc": decimal(r[2]), "unknown_notional_usdc": decimal(r[3]), "fills": r[4]} for r in timeline],
        "btc_liquidations_by_minute": [{"timestamp_utc": r[0].isoformat(), "long_notional_usdc": decimal(r[1]), "short_notional_usdc": decimal(r[2]), "long_fills": r[3], "short_fills": r[4], "fills": r[5]} for r in btc_timeline],
        "btc_candles_1m": [{"timestamp_utc": r[0].isoformat(), "open": decimal(r[1]), "high": decimal(r[2]), "low": decimal(r[3]), "close": decimal(r[4]), "volume": decimal(r[5])} for r in price],
        "market_candles_15m": [{"market_id": f"{r[0]}|{r[1]}|{r[2]}", "timestamp_utc": r[3].isoformat(), "close": decimal(r[7])} for r in market_prices],
        "btc_orderbook_features_1m": [{"timestamp_utc": r[0].replace(tzinfo=dt.timezone.utc).isoformat(), "best_bid": decimal(r[1]), "best_ask": decimal(r[2]), "bid_depth_top20_usdc": decimal(r[3]), "ask_depth_top20_usdc": decimal(r[4])} for r in depth],
        "observatory": {
            "calendar": coverage_calendar(source_inventory, ingestion_manifest, daily_activity),
            "common_coverage": {"start_utc": f"{day_param}T00:00:00Z", "end_exclusive_utc": f"{(day + dt.timedelta(days=1)).isoformat()}T00:00:00Z", "days": 1},
            "quality": {
                "source_files": len(ingestion_manifest.get("files", [])),
                "duplicate_skipped_files": sum(entry.get("status") == "duplicate_skipped" for entry in ingestion_manifest.get("files", [])),
                "quarantined_files": sum(entry.get("status") == "quarantined" for entry in ingestion_manifest.get("files", [])),
                "duplicate_liquidation_rows": duplicate_liquidation_rows,
                "duplicate_candle_minutes": duplicate_candle_minutes,
                "duplicate_orderbook_snapshots": duplicate_orderbook_snapshots,
                "invalid_ohlc_rows": validation_report["candles"]["invalid_ohlc_rows"] if validation_report.get("sample_day_utc") == day_param else None,
                "invalid_or_empty_orderbook_sides": validation_report["orderbooks"]["invalid_or_empty_sides"] if validation_report.get("sample_day_utc") == day_param else None,
                "crossed_orderbook_quotes": validation_report["orderbooks"]["crossed_best_quotes"] if validation_report.get("sample_day_utc") == day_param else None,
            },
        },
    }
    output = ROOT / args.output
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=output.parent, prefix=output.name + ".", suffix=".partial", delete=False) as file:
        temp = pathlib.Path(file.name)
        json.dump(payload, file, indent=2)
        file.write("\n")
    temp.replace(output)
    print(f"Wrote {output} for {day_param} UTC")
    print(f"{stats[0]:,} fills; {stats[2]} markets; {stats[3]} venues; BTC candles={len(price):,}; BTC liquidations={len(btc_timeline):,} minute buckets; BTC book samples={len(depth):,}")

if __name__ == "__main__":
    main()
