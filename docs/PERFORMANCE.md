# Performance

The `reservoir inspect` CLI uses a Polars lazy Parquet scan with projected columns and a 100-row cap. The current overview API serves an approximately 0.9 MB precomputed one-day JSON payload and avoids unrestricted scans on dashboard requests.

End-to-end processing and cold/warm query benchmarks are not available. The three selected source files occupy about 0.11 GB; the published subsets total approximately 23.44 GB. The sample footprint does not describe full-history performance.
