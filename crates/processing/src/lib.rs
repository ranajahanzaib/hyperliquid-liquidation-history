use polars::prelude::*;
use std::path::Path;

/// Inspect Parquet lazily; projections and predicates are pushed to the scan.
pub fn inspect_parquet(path: &Path, columns: &[&str]) -> PolarsResult<DataFrame> {
    let selection = columns.iter().map(|name| col(*name)).collect::<Vec<_>>();
    LazyFrame::scan_parquet(PlRefPath::try_from_path(path)?, ScanArgsParquet::default())?
        .select(selection)
        .limit(100)
        .collect()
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
