# Data quality and provenance

## Lineage

`data/manifests/source-inventory.json` records the public dataset revision and source file metadata, including size, Git pointer ID, LFS SHA-256, and Xet hash. `data/manifests/ingestion-manifest.json` records selected files fetched or reused locally. Raw Parquet files are local and excluded from version control. `data/manifests/validation-report.json` records checks run against the selected sample.

```mermaid
flowchart LR
  UP[Source revision + file hashes] --> INV[source inventory]
  INV --> DL[Downloader verification]
  DL --> RAW[Local raw Parquet]
  RAW --> VAL[Schema, date, OHLC, book checks]
  VAL --> REP[Validation report]
  RAW --> PROC[Overview aggregation]
  INV --> PROC
  PROC --> OUT[Generated overview]
```

## Validation performed

Run `make data-validate` after ingestion. The current report checks that selected files match the pinned inventory revision, required source schemas are readable, source coverage includes the chosen UTC date, core liquidation price/size/direction values are present, candles satisfy `low ≤ min(open, close) ≤ max(open, close) ≤ high`, and book sides are present with best bid below best ask.

On the inspected October 8, 2026 sample, validation reported 80,887 liquidation fills, 330,264 perpetual candles among 371,420 all-class candle rows, and 483,840 book snapshots. No invalid OHLC rows, empty book sides, or crossed best quotes were found. These counts describe that revision and date only; regenerate the report after changing the input files.

## Gaps and troubleshooting

The current checks do not measure duplicate fill rates, per-market temporal gaps, every nested-level anomaly, quarantine rates, incremental reprocessing equivalence, or full-archive schema drift. A passing report is not evidence that every source row is correct.

- Revision mismatch: rerun discovery and review the new inventory before ingesting; do not mix files from different revisions.
- Hash mismatch: discard the affected local download and fetch it again before processing.
- Missing date or subset: run the matching profile/date download and confirm the files appear in the ingestion manifest.
- Candle or book invariant failure: inspect offending source rows and the source schema; do not silently drop or repair observations.
- Stale report: rerun `make data-validate` after replacing or adding source Parquet.

For the exact file-level provenance and source limits, see [dataset analysis](DATASET_ANALYSIS.md) and [limitations](LIMITATIONS.md).
