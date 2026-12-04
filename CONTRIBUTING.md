# Contributing

Bug reports, documentation improvements, and code contributions are welcome. For substantial changes, open an issue first so the scope and approach can be discussed.

## Development setup

Install the tools listed in the [README](README.md#quick-start), then run `make setup` to install dependencies and prepare the bounded local sample. This downloads approximately 0.1 GiB of public dataset files. The full archive is never downloaded by the default setup.

## Changes and pull requests

1. Fork the repository and create a branch for the change.
2. Keep each change focused and describe its user or research impact.
3. Add or update tests when behavior changes.
4. Run the relevant checks before opening a pull request:

   ```bash
   make test
   pnpm lint
   pnpm build
   cargo fmt --all -- --check
   ```

5. Open a pull request against `main`. Include a concise summary, the checks run, and any data or methodology limitations.

Do not commit downloaded Parquet files, generated local datasets, credentials, or `.env` files. Keep source data attribution and license terms with any derived or redistributed dataset. See [dataset analysis](docs/DATASET_ANALYSIS.md) and [data quality and provenance](docs/DATA_QUALITY.md).
