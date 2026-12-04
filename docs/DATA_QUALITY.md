# Data quality and provenance

`data/manifests/source-inventory.json` pins the public Hugging Face revision and lists source path, size, Git pointer ID, LFS payload SHA-256 and Xet hash for each selected subset file. `data/manifests/ingestion-manifest.json` records the sample files fetched or reused. Local raw files are excluded from version control.

`make data-validate` inspects the actual downloaded Parquet schemas through DuckDB, confirms the sample files match the pinned revision and checks:

- Core liquidation price, size and direction values are non-null for the selected UTC day.
- Candle OHLC consistency (`low ≤ min(open, close) ≤ max(open, close) ≤ high`).
- Order-book sides are present and non-empty, and best bid is below best ask.
- UTC date and sample coverage for the three required subsets.

The generated report is `data/manifests/validation-report.json`. On the inspected October 8 sample: 80,887 liquidations; 330,264 perpetual candles among 371,420 all-class candle rows; 483,840 order-book snapshots; zero invalid OHLC rows; zero empty book sides and zero crossed best quotes. These checks cover this specific sample, not the entire archive.

Quality checks do not measure duplicate fills, gaps by market, invalid nested levels, quarantine rates, incremental reprocessing, or full-source schema drift. These dimensions are outside the current validation report.
