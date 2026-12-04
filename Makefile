.PHONY: setup dev build api rust-build data-discover data-sample data-ingest data-process data-validate data-build test
PROFILE ?= sample
PYTHON ?= .venv/bin/python

# Fresh setup resolves current web/data packages and prepares only the bounded real sample.
setup:
	pnpm install
	python3 -m venv .venv
	.venv/bin/pip install -r requirements-data.txt
	python3 scripts/data_discover.py
	cargo run -p reservoir -- download --profile sample
	.venv/bin/python scripts/data_process.py
	.venv/bin/python scripts/data_validate.py

dev:
	WATCHPACK_POLLING=true pnpm dev

api:
	cargo run -p liquidation-api

rust-build:
	cargo build --workspace

build:
	pnpm build

data-discover:
	python3 scripts/data_discover.py

data-sample: data-discover
	cargo run -p reservoir -- download --profile sample

data-ingest: data-discover
	cargo run -p reservoir -- download --profile $(PROFILE) $(ARGS)

data-process:
	$(PYTHON) scripts/data_process.py

data-validate:
	$(PYTHON) scripts/data_validate.py

data-build: data-process data-validate

test:
	python3 -m unittest discover -s tests -v
	cargo test --workspace
