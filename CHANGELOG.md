# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- A reproducible, local sample workflow for liquidation fills, one-minute candles, and sampled perpetual order books.
- Sample-backed overview, market and venue summaries, liquidity views, and a configurable descriptive cascade detector with replay.
- Rust workspace, Axum sample API, contributor guidance, security reporting policy, and data methodology documentation.

### Changed

- Replaced the starter README and generic contribution instructions with project-specific setup, licensing, scope, and development guidance.
- Clarified that the software uses the MIT License while the Hydromancer Reservoir dataset has separate CC BY 4.0 terms.
- Bound local development and Compose ports to loopback by default.
