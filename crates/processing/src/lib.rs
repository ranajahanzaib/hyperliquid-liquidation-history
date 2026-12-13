use polars::prelude::*;
use std::path::Path;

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
            "direction",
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
