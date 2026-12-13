use polars::prelude::*;
use polars_time::prelude::{ClosedWindow, Duration, Label};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    num::NonZeroUsize,
    path::{Path, PathBuf},
};

/// Required source columns for each public dataset subset.
pub fn required_source_columns(dataset: &str) -> Option<&'static [&'static str]> {
    match dataset {
        "liquidations" => Some(&[
            "timestamp",
            "coin",
            "dex",
            "asset_class",
            "price",
            "size",
            "side",
            "direction",
            "liquidation_method",
            "quote_symbol",
            "liquidation_mark_px",
            "realized_pnl",
            "address",
            "tx_hash",
            "order_id",
            "trade_id",
            "is_liquidation",
        ]),
        "candles_1m" => Some(&[
            "minute",
            "coin",
            "dex",
            "asset_class",
            "open",
            "high",
            "low",
            "close",
            "volume",
        ]),
        "orderbooks_perps" => Some(&["coin", "dex", "time", "bids", "asks"]),
        _ => None,
    }
}

/// Validate that a source Parquet file can be scanned and contains its key columns.
/// Returns the missing column names so ingestion can quarantine the file with context.
pub fn validate_source_schema(path: &Path, dataset: &str) -> PolarsResult<Vec<String>> {
    let required = required_source_columns(dataset)
        .ok_or_else(|| polars::error::PolarsError::ComputeError("unknown dataset".into()))?;
    let mut scan =
        LazyFrame::scan_parquet(PlRefPath::try_from_path(path)?, ScanArgsParquet::default())?;
    let schema = scan.collect_schema()?;
    Ok(required
        .iter()
        .filter(|column| schema.get(**column).is_none())
        .map(|column| (*column).to_owned())
        .collect())
}

/// Count rows with missing required source values or invalid candle OHLC bounds.
/// A positive count causes local ingestion to quarantine the complete source file,
/// preserving every original row for inspection instead of silently dropping data.
pub fn invalid_source_record_count(path: &Path, dataset: &str) -> PolarsResult<u32> {
    let required = required_source_columns(dataset)
        .ok_or_else(|| polars::error::PolarsError::ComputeError("unknown dataset".into()))?;
    let mut scan =
        LazyFrame::scan_parquet(PlRefPath::try_from_path(path)?, ScanArgsParquet::default())?;
    let schema = scan.collect_schema()?;
    if let Some(missing) = required
        .iter()
        .find(|column| schema.get(**column).is_none())
    {
        return Err(polars::error::PolarsError::ColumnNotFound(
            format!("required source column {missing} is missing").into(),
        ));
    }
    let mut invalid = col(required[0]).is_null();
    for column in &required[1..] {
        invalid = invalid.or(col(*column).is_null());
    }
    if dataset == "candles_1m" {
        invalid = invalid
            .or(col("high")
                .cast(DataType::Float64)
                .lt(col("low").cast(DataType::Float64)))
            .or(col("high")
                .cast(DataType::Float64)
                .lt(col("open").cast(DataType::Float64)))
            .or(col("high")
                .cast(DataType::Float64)
                .lt(col("close").cast(DataType::Float64)))
            .or(col("low")
                .cast(DataType::Float64)
                .gt(col("open").cast(DataType::Float64)))
            .or(col("low")
                .cast(DataType::Float64)
                .gt(col("close").cast(DataType::Float64)));
    } else if dataset == "orderbooks_perps" {
        invalid = invalid
            .or(col("bids").list().len().eq(lit(0)))
            .or(col("asks").list().len().eq(lit(0)));
    }
    let invalid_rows = scan
        .filter(invalid)
        .select([len().alias("invalid")])
        .collect()?;
    Ok(invalid_rows
        .column("invalid")?
        .u32()?
        .get(0)
        .unwrap_or_default())
}

/// Inspect Parquet lazily; projections and predicates are pushed to the scan.
pub fn inspect_parquet(path: &Path, columns: &[&str]) -> PolarsResult<DataFrame> {
    let selection = columns.iter().map(|name| col(*name)).collect::<Vec<_>>();
    LazyFrame::scan_parquet(PlRefPath::try_from_path(path)?, ScanArgsParquet::default())?
        .select(selection)
        .limit(100)
        .collect()
}

/// Inspect up to 100 projected rows after applying source market and venue filters.
pub fn inspect_parquet_filtered(
    path: &Path,
    columns: &[&str],
    market: Option<&str>,
    venue: Option<&str>,
) -> PolarsResult<DataFrame> {
    let mut scan =
        LazyFrame::scan_parquet(PlRefPath::try_from_path(path)?, ScanArgsParquet::default())?;
    let schema = scan.collect_schema()?;
    if let Some(market) = market {
        if schema.get("coin").is_none() {
            return Err(polars::error::PolarsError::ColumnNotFound(
                "market filter requires a coin column".into(),
            ));
        }
        scan = scan.filter(
            col("coin")
                .cast(DataType::String)
                .eq(lit(market.to_owned())),
        );
    }
    if let Some(venue) = venue {
        if schema.get("dex").is_none() {
            return Err(polars::error::PolarsError::ColumnNotFound(
                "venue filter requires a dex column".into(),
            ));
        }
        scan = scan.filter(col("dex").cast(DataType::String).eq(lit(venue.to_owned())));
    }
    let selection = columns.iter().map(|name| col(*name)).collect::<Vec<_>>();
    scan.select(selection).limit(100).collect()
}

pub fn validate_candles(frame: &DataFrame) -> PolarsResult<usize> {
    let bad = frame
        .clone()
        .lazy()
        .filter(
            col("high")
                .cast(DataType::Float64)
                .lt(col("low").cast(DataType::Float64))
                .or(col("high")
                    .cast(DataType::Float64)
                    .lt(col("open").cast(DataType::Float64)))
                .or(col("high")
                    .cast(DataType::Float64)
                    .lt(col("close").cast(DataType::Float64)))
                .or(col("low")
                    .cast(DataType::Float64)
                    .gt(col("open").cast(DataType::Float64)))
                .or(col("low")
                    .cast(DataType::Float64)
                    .gt(col("close").cast(DataType::Float64))),
        )
        .select([len().alias("invalid")])
        .collect()?;
    Ok(bad.column("invalid")?.u32()?.get(0).unwrap_or_default() as usize)
}

/// Normalize one source partition and stream row groups to a canonical Parquet file.
/// Each input file is processed independently so memory is bounded by the streaming
/// engine's batch size rather than by the full local dataset.
pub fn normalize_source_file(
    input: &Path,
    dataset: &str,
    output_root: &Path,
    source_revision: &str,
) -> PolarsResult<Vec<PathBuf>> {
    let scan = source_scan(input, dataset, output_root)?;
    let output = match dataset {
        "liquidations" => normalize_liquidations(scan, input, output_root, source_revision)?,
        "candles_1m" => normalize_candles(scan, input, output_root, source_revision)?,
        "orderbooks_perps" => normalize_orderbooks(scan, input, output_root, source_revision)?,
        _ => return Err(compute_error(format!("unknown source dataset: {dataset}"))),
    };
    Ok(output)
}

fn source_scan(input: &Path, dataset: &str, output_root: &Path) -> PolarsResult<LazyFrame> {
    let missing = match validate_source_schema(input, dataset) {
        Ok(missing) => missing,
        Err(error) => {
            quarantine_source(
                input,
                dataset,
                output_root,
                &format!("source schema could not be read: {error}"),
            )?;
            return Err(error);
        }
    };
    let invalid = if missing.is_empty() {
        match invalid_source_record_count(input, dataset) {
            Ok(count) => count,
            Err(error) => {
                quarantine_source(
                    input,
                    dataset,
                    output_root,
                    &format!("source records could not be validated: {error}"),
                )?;
                return Err(error);
            }
        }
    } else {
        0
    };
    if !missing.is_empty() || invalid > 0 {
        let reason = if missing.is_empty() {
            format!("{invalid} rows failed required-value or source consistency checks")
        } else {
            format!("missing required source columns: {}", missing.join(", "))
        };
        quarantine_source(input, dataset, output_root, &reason)?;
        return Err(compute_error(format!("source quarantined: {reason}")));
    }
    LazyFrame::scan_parquet(PlRefPath::try_from_path(input)?, ScanArgsParquet::default())
}

fn quarantine_source(input: &Path, dataset: &str, root: &Path, reason: &str) -> PolarsResult<()> {
    let mut hasher = Sha256::new();
    let mut source = File::open(input).map_err(|error| compute_error(error.to_string()))?;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = std::io::Read::read(&mut source, &mut buffer)
            .map_err(|error| compute_error(error.to_string()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let checksum = hex::encode(hasher.finalize());
    let directory = root.join("quarantine").join(dataset);
    fs::create_dir_all(&directory).map_err(|error| compute_error(error.to_string()))?;
    let name = format!("{}-{}", &checksum[..12], file_name(input));
    let quarantined = directory.join(&name);
    fs::copy(input, &quarantined).map_err(|error| compute_error(error.to_string()))?;
    let diagnostic = serde_json::json!({
        "source_path": input,
        "dataset": dataset,
        "payload_sha256": checksum,
        "reason": reason,
        "canonical_outputs_written": false
    });
    let sidecar = quarantined.with_extension("quarantine.json");
    let bytes =
        serde_json::to_vec_pretty(&diagnostic).map_err(|error| compute_error(error.to_string()))?;
    fs::write(sidecar, bytes).map_err(|error| compute_error(error.to_string()))?;
    Ok(())
}

fn normalize_liquidations(
    scan: LazyFrame,
    input: &Path,
    root: &Path,
    revision: &str,
) -> PolarsResult<Vec<PathBuf>> {
    let source_file = input.to_string_lossy().into_owned();
    let source_row = col("_source_row").cast(DataType::String);
    let direction = col("direction").cast(DataType::String);
    let method = col("liquidation_method")
        .cast(DataType::String)
        .str()
        .to_lowercase();
    let normalized = scan
        .with_row_index("_source_row", None)
        .with_columns([
            concat_str([col("dex"), col("asset_class"), col("coin")], "|", false)
                .alias("market_id"),
            when(direction.clone().str().ends_with(lit("Long")))
                .then(lit("long"))
                .when(direction.str().ends_with(lit("Short")))
                .then(lit("short"))
                .otherwise(lit("unknown"))
                .alias("liquidated_position_side"),
            (col("price") * col("size"))
                .abs()
                .alias("executed_quote_notional"),
            col("side").alias("execution_side"),
            col("size").alias("executed_quantity"),
            col("quote_symbol").alias("quote_currency"),
            when(
                method
                    .clone()
                    .str()
                    .contains(lit("deleverag"), false)
                    .or(method.str().contains(lit("adl"), false)),
            )
            .then(lit("automatic_deleveraging"))
            .when(col("is_liquidation").eq(lit(true)))
            .then(lit("liquidation"))
            .otherwise(lit("other_source_event"))
            .alias("event_class"),
            concat_str([lit(source_file.as_str()), source_row], "#", false).alias("event_id"),
            lit(source_file.as_str()).alias("source_file"),
            lit(revision).alias("source_revision"),
        ])
        .drop(cols(["_source_row"]));
    let path = root.join("liquidation_fills").join(file_name(input));
    write_lazy_parquet(normalized, &path)?;
    Ok(vec![path])
}

fn normalize_candles(
    scan: LazyFrame,
    input: &Path,
    root: &Path,
    revision: &str,
) -> PolarsResult<Vec<PathBuf>> {
    let source_file = input.to_string_lossy().into_owned();
    let canonical = scan
        .filter(col("asset_class").eq(lit("perp")))
        .with_columns([
            concat_str([col("dex"), col("asset_class"), col("coin")], "|", false)
                .alias("market_id"),
            col("dex").alias("venue_id"),
            col("minute").alias("timestamp_utc"),
            col("volume").alias("base_volume"),
            lit(source_file.as_str()).alias("source_file"),
            lit(revision).alias("source_revision"),
        ])
        .select([
            col("timestamp_utc"),
            col("market_id"),
            col("venue_id"),
            col("asset_class"),
            col("open"),
            col("high"),
            col("low"),
            col("close"),
            col("base_volume"),
            col("source_file"),
            col("source_revision"),
        ]);
    let mut paths = Vec::new();
    let one_minute = root.join("candles_1m").join(file_name(input));
    write_lazy_parquet(canonical.clone(), &one_minute)?;
    paths.push(one_minute);
    for (period, every) in [
        ("5m", "5m"),
        ("15m", "15m"),
        ("1h", "1h"),
        ("4h", "4h"),
        ("1d", "1d"),
    ] {
        let options = DynamicGroupOptions {
            every: Duration::parse(every),
            period: Duration::parse(every),
            offset: Duration::parse("0ns"),
            label: Label::Left,
            include_boundaries: false,
            closed_window: ClosedWindow::Left,
            ..Default::default()
        };
        let rolled = canonical
            .clone()
            .sort(
                ["market_id", "timestamp_utc"],
                SortMultipleOptions::default(),
            )
            .group_by_dynamic(
                col("timestamp_utc"),
                [col("market_id"), col("venue_id"), col("asset_class")],
                options,
            )
            .agg([
                col("open").first().alias("open"),
                col("high").max().alias("high"),
                col("low").min().alias("low"),
                col("close").last().alias("close"),
                col("base_volume").sum().alias("base_volume"),
                col("source_file").first().alias("source_file"),
                col("source_revision").first().alias("source_revision"),
            ]);
        let output = root
            .join(format!("candles_{period}"))
            .join(file_name(input));
        write_lazy_parquet(rolled, &output)?;
        paths.push(output);
    }
    Ok(paths)
}

fn normalize_orderbooks(
    scan: LazyFrame,
    input: &Path,
    root: &Path,
    revision: &str,
) -> PolarsResult<Vec<PathBuf>> {
    let source_file = input.to_string_lossy().into_owned();
    let base = scan.with_row_index("_source_row", None).with_columns([
        concat_str(
            [
                lit(source_file.as_str()),
                col("_source_row").cast(DataType::String),
            ],
            "#",
            false,
        )
        .alias("snapshot_id"),
        concat_str([col("dex"), lit("perp"), col("coin")], "|", false).alias("market_id"),
        col("dex").alias("venue_id"),
        col("time").alias("timestamp_utc"),
        lit(true).alias("timestamp_timezone_assumed_utc"),
        lit(source_file.as_str()).alias("source_file"),
        lit(revision).alias("source_revision"),
    ]);
    let source_level_count = |side: &str| col(side).list().len();
    let level_values = |side: &str, field: &str| {
        col(side).list().eval(
            element()
                .struct_()
                .field_by_name(field)
                .cast(DataType::Float64),
        )
    };
    let level_notionals = |side: &str| {
        col(side).list().eval(
            element()
                .struct_()
                .field_by_name("px")
                .cast(DataType::Float64)
                * element()
                    .struct_()
                    .field_by_name("sz")
                    .cast(DataType::Float64),
        )
    };
    let bid_px = level_values("bids", "px");
    let ask_px = level_values("asks", "px");
    let bid_depth = level_notionals("bids").list().sum();
    let ask_depth = level_notionals("asks").list().sum();
    let features = base
        .clone()
        .with_columns([
            bid_px.clone().list().max().alias("best_bid"),
            ask_px.clone().list().min().alias("best_ask"),
            source_level_count("bids").alias("bid_level_count"),
            source_level_count("asks").alias("ask_level_count"),
            bid_depth.clone().alias("bid_depth_top20"),
            ask_depth.clone().alias("ask_depth_top20"),
        ])
        .with_columns([
            ((col("best_bid") + col("best_ask")) / lit(2.0)).alias("midprice"),
            (col("best_ask") - col("best_bid")).alias("spread"),
        ])
        .with_columns([
            ((col("best_ask") - col("best_bid")) / col("midprice") * lit(10_000.0))
                .alias("spread_bps"),
        ])
        .with_columns([((col("bid_depth_top20") - col("ask_depth_top20"))
            / (col("bid_depth_top20") + col("ask_depth_top20")))
        .alias("depth_imbalance")])
        .select([
            col("snapshot_id"),
            col("timestamp_utc"),
            col("market_id"),
            col("venue_id"),
            col("block_time_ms"),
            col("block_number"),
            col("best_bid"),
            col("best_ask"),
            col("midprice"),
            col("spread"),
            col("spread_bps"),
            col("bid_depth_top20"),
            col("ask_depth_top20"),
            col("depth_imbalance"),
            col("bid_level_count"),
            col("ask_level_count"),
            col("timestamp_timezone_assumed_utc"),
            col("source_file"),
            col("source_revision"),
        ]);
    let snapshot_path = root.join("orderbook_snapshots").join(file_name(input));
    write_lazy_parquet(features.clone(), &snapshot_path)?;

    let bid_levels = flatten_levels(base.clone(), "bids", "bid")?;
    let ask_levels = flatten_levels(base, "asks", "ask")?;
    let levels = concat([bid_levels, ask_levels], UnionArgs::default())?;
    let levels_path = root.join("orderbook_levels").join(file_name(input));
    write_lazy_parquet(levels, &levels_path)?;

    let depth_path = root.join("orderbook_depth_bands").join(file_name(input));
    let banded = depth_band_summary(&snapshot_path, &levels_path)?;
    write_lazy_parquet(banded, &depth_path)?;
    let slippage_path = root.join("orderbook_slippage").join(file_name(input));
    write_lazy_parquet(
        slippage_summary(&levels_path, &snapshot_path)?,
        &slippage_path,
    )?;
    Ok(vec![snapshot_path, levels_path, depth_path, slippage_path])
}

fn flatten_levels(base: LazyFrame, source_side: &str, side: &str) -> PolarsResult<LazyFrame> {
    let list_len = col(source_side).list().len().cast(DataType::Int64);
    let levels = base
        .select([
            col("snapshot_id"),
            col("timestamp_utc"),
            col("market_id"),
            col("venue_id"),
            col("block_time_ms"),
            col("block_number"),
            col("timestamp_timezone_assumed_utc"),
            col("source_file"),
            col("source_revision"),
            col(source_side).alias("level_data"),
            int_ranges(lit(0), list_len, lit(1), DataType::UInt32).alias("level"),
        ])
        .with_columns([lit(side).alias("side")])
        .explode(
            cols(["level_data", "level"]),
            ExplodeOptions {
                empty_as_null: false,
                keep_nulls: false,
            },
        )
        .unnest(cols(["level_data"]), None)
        .select([
            col("snapshot_id"),
            col("timestamp_utc"),
            col("market_id"),
            col("venue_id"),
            col("block_time_ms"),
            col("block_number"),
            col("side"),
            col("level"),
            col("px").alias("source_price"),
            col("sz").alias("source_quantity"),
            col("n").alias("order_count"),
            col("px").cast(DataType::Float64).alias("price"),
            col("sz").cast(DataType::Float64).alias("quantity"),
            col("timestamp_timezone_assumed_utc"),
            col("source_file"),
            col("source_revision"),
        ])
        .with_columns([(col("price") * col("quantity")).alias("available_notional")]);
    Ok(levels)
}

fn depth_band_summary(snapshot_path: &Path, levels_path: &Path) -> PolarsResult<LazyFrame> {
    let snapshots = LazyFrame::scan_parquet(
        PlRefPath::try_from_path(snapshot_path)?,
        ScanArgsParquet::default(),
    )?;
    let levels = LazyFrame::scan_parquet(
        PlRefPath::try_from_path(levels_path)?,
        ScanArgsParquet::default(),
    )?;
    let joined = levels.join(
        snapshots
            .clone()
            .select([col("snapshot_id"), col("midprice")]),
        [col("snapshot_id")],
        [col("snapshot_id")],
        JoinArgs::new(JoinType::Inner),
    );
    let mut expressions = Vec::new();
    for band in [5.0, 10.0, 25.0, 50.0, 100.0] {
        let fraction = lit(band / 10_000.0);
        let notional = col("available_notional");
        expressions.push(
            when(
                col("side")
                    .eq(lit("bid"))
                    .and(col("price").gt_eq(col("midprice") * (lit(1.0) - fraction.clone()))),
            )
            .then(notional.clone())
            .otherwise(lit(0.0))
            .sum()
            .alias(format!("bid_depth_{band:.0}bps")),
        );
        expressions.push(
            when(
                col("side")
                    .eq(lit("ask"))
                    .and(col("price").lt_eq(col("midprice") * (lit(1.0) + fraction))),
            )
            .then(notional)
            .otherwise(lit(0.0))
            .sum()
            .alias(format!("ask_depth_{band:.0}bps")),
        );
    }
    Ok(joined
        .group_by([col("snapshot_id")])
        .agg(expressions)
        .join(
            snapshots,
            [col("snapshot_id")],
            [col("snapshot_id")],
            JoinArgs::new(JoinType::Inner),
        )
        .select([
            col("snapshot_id"),
            col("timestamp_utc"),
            col("market_id"),
            col("venue_id"),
            col("bid_depth_5bps"),
            col("ask_depth_5bps"),
            col("bid_depth_10bps"),
            col("ask_depth_10bps"),
            col("bid_depth_25bps"),
            col("ask_depth_25bps"),
            col("bid_depth_50bps"),
            col("ask_depth_50bps"),
            col("bid_depth_100bps"),
            col("ask_depth_100bps"),
            col("source_file"),
            col("source_revision"),
        ]))
}

fn slippage_summary(levels_path: &Path, snapshots_path: &Path) -> PolarsResult<LazyFrame> {
    let levels = LazyFrame::scan_parquet(
        PlRefPath::try_from_path(levels_path)?,
        ScanArgsParquet::default(),
    )?;
    let snapshots = LazyFrame::scan_parquet(
        PlRefPath::try_from_path(snapshots_path)?,
        ScanArgsParquet::default(),
    )?;
    let targets = DataFrame::new(
        3,
        vec![Series::new("target_notional".into(), [1_000.0_f64, 10_000.0, 100_000.0]).into()],
    )?
    .lazy();
    let side_targets = DataFrame::new(
        2,
        vec![
            Series::new("taker_side".into(), ["buy", "sell"]).into(),
            Series::new("book_side".into(), ["ask", "bid"]).into(),
        ],
    )?
    .lazy();
    let simulated = levels
        .filter(col("price").gt(lit(0.0)))
        .join(targets, [], [], JoinArgs::new(JoinType::Cross))
        .join(side_targets, [], [], JoinArgs::new(JoinType::Cross))
        .filter(col("side").eq(col("book_side")))
        .sort(
            ["snapshot_id", "taker_side", "target_notional", "level"],
            SortMultipleOptions::default(),
        )
        .with_columns([col("available_notional")
            .cum_sum(false)
            .over(["snapshot_id", "taker_side", "target_notional"])?
            .alias("cumulative_notional")])
        .with_columns([
            (col("cumulative_notional") - col("available_notional")).alias("prior_notional")
        ])
        .with_columns([when(col("target_notional").gt(col("prior_notional")))
            .then(
                when(
                    (col("target_notional") - col("prior_notional")).lt(col("available_notional")),
                )
                .then(col("target_notional") - col("prior_notional"))
                .otherwise(col("available_notional")),
            )
            .otherwise(lit(0.0))
            .alias("filled_notional")])
        .group_by([
            col("snapshot_id"),
            col("taker_side"),
            col("target_notional"),
        ])
        .agg([
            col("filled_notional").sum().alias("filled_quote_notional"),
            (col("filled_notional") / col("price"))
                .sum()
                .alias("filled_base_quantity"),
        ])
        .join(
            snapshots.select([
                col("snapshot_id"),
                col("timestamp_utc"),
                col("market_id"),
                col("venue_id"),
                col("midprice"),
                col("source_file"),
                col("source_revision"),
            ]),
            [col("snapshot_id")],
            [col("snapshot_id")],
            JoinArgs::new(JoinType::Inner),
        )
        .with_columns([
            (col("filled_quote_notional") / col("filled_base_quantity")).alias("estimated_vwap")
        ])
        .with_columns([
            when(col("taker_side").eq(lit("buy")))
                .then((col("estimated_vwap") - col("midprice")) / col("midprice") * lit(10_000.0))
                .otherwise(
                    (col("midprice") - col("estimated_vwap")) / col("midprice") * lit(10_000.0),
                )
                .alias("estimated_slippage_bps"),
            (col("filled_quote_notional") + col("target_notional") * lit(1e-9))
                .gt_eq(col("target_notional"))
                .alias("fully_filled_within_observed_depth"),
        ]);
    Ok(simulated.select([
        col("snapshot_id"),
        col("timestamp_utc"),
        col("market_id"),
        col("venue_id"),
        col("taker_side"),
        col("target_notional"),
        col("filled_quote_notional"),
        col("filled_base_quantity"),
        col("estimated_vwap"),
        col("estimated_slippage_bps"),
        col("fully_filled_within_observed_depth"),
        col("source_file"),
        col("source_revision"),
    ]))
}

fn write_lazy_parquet(mut frame: LazyFrame, output: &Path) -> PolarsResult<()> {
    let parent = output
        .parent()
        .ok_or_else(|| compute_error("output path has no parent directory"))?;
    fs::create_dir_all(parent).map_err(|error| compute_error(error.to_string()))?;
    let temp = output.with_file_name(format!(".{}.tmp", file_name(output)));
    let schema = frame.collect_schema()?;
    let chunk_size = NonZeroUsize::new(65_536);
    let batches = frame.collect_batches(Engine::Streaming, true, chunk_size, true)?;
    let file = File::create(&temp).map_err(|error| compute_error(error.to_string()))?;
    let write_result = (|| {
        let mut writer = ParquetWriter::new(file).batched(&schema)?;
        for batch in batches {
            let mut batch = batch?;
            batch.rechunk_mut();
            writer.write_batch(&batch)?;
        }
        writer.finish()
    })();
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    fs::rename(&temp, output).map_err(|error| compute_error(error.to_string()))?;
    Ok(())
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("source.parquet")
        .to_owned()
}

fn compute_error(message: impl Into<String>) -> PolarsError {
    PolarsError::ComputeError(message.into().into())
}
