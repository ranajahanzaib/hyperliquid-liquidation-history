#!/usr/bin/env python3
"""Measure XYZ-perpetual liquidation concentration around the NYSE core open."""

from __future__ import annotations

import argparse
import datetime as dt
import glob
import hashlib
import json
import random
import sys
from pathlib import Path

import duckdb

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_INPUT = ROOT / "data/raw/liquidations/liquidations_*.parquet"
HOLIDAYS = {
    # Full-day closures and early-close days in the pinned source period.
    "2025-11-27",
    "2025-12-25",
    "2026-01-01",
    "2026-01-19",
    "2026-02-16",
    "2026-04-03",
    "2026-05-25",
    "2026-06-19",
    "2026-07-03",
    "2026-09-07",
    "2025-11-28",
    "2025-12-24",
}


def parse_date(value: str) -> dt.date:
    return dt.date.fromisoformat(value)


def session_dates(start: dt.date, end: dt.date) -> list[dt.date]:
    dates = []
    day = start
    while day <= end:
        if day.weekday() < 5 and day.isoformat() not in HOLIDAYS:
            dates.append(day)
        day += dt.timedelta(days=1)
    return dates


def verify_source_files(input_glob: str) -> tuple[str, int]:
    inventory_path = ROOT / "data/manifests/source-inventory.json"
    inventory = json.loads(inventory_path.read_text(encoding="utf-8"))
    expected = {
        item["path"]: item["lfs"]["oid"]
        for item in inventory["datasets"]["liquidations"]["paths"]
    }
    raw_root = (ROOT / "data/raw").resolve()
    files = sorted(glob.glob(input_glob))
    if not files:
        raise SystemExit(f"no local files matched {input_glob}")
    for filename in files:
        path = Path(filename).resolve()
        try:
            relative = path.relative_to(raw_root).as_posix()
        except ValueError as error:
            raise SystemExit(f"input file is outside data/raw: {filename}") from error
        expected_hash = expected.get(relative)
        if expected_hash is None:
            raise SystemExit(f"input file is not listed in the pinned inventory: {relative}")
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        if digest != expected_hash:
            raise SystemExit(f"SHA-256 does not match the pinned inventory: {relative}")
    return inventory["revision"], len(files)


def ratio_ci(
    daily_rows: list[tuple],
    numerator: int,
    denominator: int,
    divisor: int,
    iterations: int,
    seed: int,
) -> tuple[float, float]:
    rng = random.Random(seed)
    sample_size = len(daily_rows)
    estimates = []
    for _ in range(iterations):
        sample = rng.choices(daily_rows, k=sample_size)
        top = sum(row[numerator] for row in sample)
        bottom = sum(row[denominator] for row in sample)
        if bottom > 0:
            estimates.append(divisor * top / bottom)
    if not estimates:
        return (float("nan"), float("nan"))
    estimates.sort()
    return (
        estimates[int(0.025 * (len(estimates) - 1))],
        estimates[int(0.975 * (len(estimates) - 1))],
    )


def fmt(value: float, digits: int = 2) -> str:
    return f"{value:,.{digits}f}"


def analyze(input_glob: str, start: dt.date | None, end: dt.date | None, bootstrap: int, seed: int) -> str:
    revision, source_file_count = verify_source_files(input_glob)
    conn = duckdb.connect()
    conn.execute("SET TimeZone='UTC'")
    conn.execute(
        """
        CREATE TEMP TABLE source_events AS
        SELECT coin AS market,
               CAST(timestamp AT TIME ZONE 'America/New_York' AS DATE) AS session_date,
               EXTRACT(HOUR FROM timestamp AT TIME ZONE 'America/New_York')::INTEGER * 60
                 + EXTRACT(MINUTE FROM timestamp AT TIME ZONE 'America/New_York')::INTEGER AS minute_et,
               ABS(price * size) AS notional_usdc
        FROM read_parquet(?)
        WHERE dex='xyz' AND asset_class='perp'
        """,
        [input_glob],
    )
    minimum, maximum, event_count, market_count, quote_symbols = conn.execute(
        """
        SELECT MIN(session_date), MAX(session_date), COUNT(*), COUNT(DISTINCT market),
               STRING_AGG(DISTINCT quote_symbol, ', ' ORDER BY quote_symbol)
        FROM (
            SELECT coin AS market,
                   CAST(timestamp AT TIME ZONE 'America/New_York' AS DATE) AS session_date,
                   quote_symbol
            FROM read_parquet(?)
            WHERE dex='xyz' AND asset_class='perp'
        )
        """,
        [input_glob],
    ).fetchone()
    if minimum is None:
        raise SystemExit("no rows matched dex='xyz' and asset_class='perp'")
    start = max(start or minimum, minimum)
    end = min(end or maximum, maximum)
    if start > end:
        raise SystemExit(f"requested range does not overlap local data ({minimum} through {maximum})")
    if start.year < 2025 or end.year > 2026:
        raise SystemExit("the built-in NYSE holiday list covers the pinned 2025–2026 source period only")
    conn.execute("DELETE FROM source_events WHERE session_date < ? OR session_date > ?", [start, end])

    sessions = session_dates(start, end)
    conn.execute("CREATE TEMP TABLE sessions(session_date DATE)")
    conn.executemany("INSERT INTO sessions VALUES (?)", [(day,) for day in sessions])
    conn.execute(
        """
        CREATE TEMP TABLE market_days AS
        SELECT DISTINCT e.session_date, e.market
        FROM source_events e INNER JOIN sessions s USING (session_date)
        """
    )
    conn.execute(
        """
        CREATE TEMP TABLE window_activity AS
        SELECT session_date, market,
               FLOOR((minute_et - 570) / 5)::INTEGER AS window_index,
               COUNT(*) AS fills,
               SUM(notional_usdc) AS notional_usdc
        FROM source_events
        WHERE minute_et >= 570 AND minute_et < 960
        GROUP BY session_date, market, window_index
        """
    )
    conn.execute(
        """
        CREATE TEMP TABLE panel AS
        SELECT m.session_date, m.market, b.range AS window_index,
               COALESCE(w.fills, 0) AS fills,
               COALESCE(w.notional_usdc, 0) AS notional_usdc
        FROM market_days m CROSS JOIN range(78) b
        LEFT JOIN window_activity w
          ON w.session_date=m.session_date AND w.market=m.market AND w.window_index=b.range
        """
    )
    conn.execute(
        """
        CREATE TEMP TABLE daily AS
        SELECT s.session_date,
               COALESCE(SUM(p.fills) FILTER (WHERE p.window_index=0), 0) AS open_fills,
               COALESCE(SUM(p.fills) FILTER (WHERE p.window_index>0), 0) AS other_fills,
               COALESCE(SUM(p.notional_usdc) FILTER (WHERE p.window_index=0), 0) AS open_notional,
               COALESCE(SUM(p.notional_usdc) FILTER (WHERE p.window_index>0), 0) AS other_notional,
               COALESCE(COUNT(*) FILTER (WHERE p.window_index=0 AND p.fills>0), 0) AS open_market_days,
               COALESCE(COUNT(*) FILTER (WHERE p.window_index>0 AND p.fills>0), 0) AS other_market_windows
        FROM sessions s LEFT JOIN panel p USING (session_date)
        GROUP BY s.session_date
        """
    )

    all_rows = conn.execute("SELECT * FROM daily ORDER BY session_date").fetchall()
    monday_rows = [row for row in all_rows if row[0].weekday() == 0]
    weekday_rows = [row for row in all_rows if row[0].weekday() != 0]
    group_counts = conn.execute(
        """
        SELECT COUNT(DISTINCT session_date), COUNT(*) / 78,
               SUM(fills) FILTER (WHERE window_index=0),
               SUM(notional_usdc) FILTER (WHERE window_index=0),
               SUM(fills) FILTER (WHERE window_index>0),
               SUM(notional_usdc) FILTER (WHERE window_index>0),
               COUNT(*) FILTER (WHERE window_index=0 AND fills>0),
               COUNT(*) FILTER (WHERE window_index>0 AND fills>0)
        FROM panel
        """
    ).fetchone()
    monday_counts = conn.execute(
        """
        SELECT COUNT(DISTINCT session_date), COUNT(*) / 78,
               SUM(fills) FILTER (WHERE window_index=0),
               SUM(notional_usdc) FILTER (WHERE window_index=0),
               SUM(fills) FILTER (WHERE window_index>0),
               SUM(notional_usdc) FILTER (WHERE window_index>0),
               COUNT(*) FILTER (WHERE window_index=0 AND fills>0),
               COUNT(*) FILTER (WHERE window_index>0 AND fills>0)
        FROM panel WHERE DAYOFWEEK(session_date)=1
        """
    ).fetchone()
    one_minute = conn.execute(
        """
        SELECT
          COUNT(*) FILTER (WHERE minute_et=570),
          SUM(notional_usdc) FILTER (WHERE minute_et=570),
          COUNT(*) FILTER (WHERE minute_et>570 AND minute_et<960),
          SUM(notional_usdc) FILTER (WHERE minute_et>570 AND minute_et<960)
        FROM source_events e INNER JOIN sessions s USING (session_date)
        WHERE minute_et>=570 AND minute_et<960
        """
    ).fetchone()
    first_windows = conn.execute(
        """
        SELECT window_index, SUM(fills), SUM(notional_usdc)
        FROM panel WHERE window_index < 6
        GROUP BY window_index ORDER BY window_index
        """
    ).fetchall()
    monday_first_windows = conn.execute(
        """
        SELECT window_index, SUM(fills), SUM(notional_usdc)
        FROM panel WHERE window_index < 6 AND DAYOFWEEK(session_date)=1
        GROUP BY window_index ORDER BY window_index
        """
    ).fetchall()

    def metrics(counts: tuple, daily_rows: list[tuple], seed_offset: int) -> dict[str, float]:
        _, market_days, open_fills, open_notional, other_fills, other_notional, open_active, other_active = counts
        return {
            "market_days": market_days,
            "open_fills": open_fills,
            "mean_other_fills": other_fills / 77,
            "fill_ratio": open_fills / (other_fills / 77),
            "open_notional": float(open_notional),
            "mean_other_notional": float(other_notional) / 77,
            "notional_ratio": float(open_notional) / (float(other_notional) / 77),
            "open_active": open_active,
            "mean_other_active": other_active / 77,
            "active_ratio": open_active / (other_active / 77),
            "fill_ci": ratio_ci(daily_rows, 1, 2, 77, bootstrap, seed + seed_offset),
            "notional_ci": ratio_ci(daily_rows, 3, 4, 77, bootstrap, seed + seed_offset + 1),
            "active_ci": ratio_ci(daily_rows, 5, 6, 77, bootstrap, seed + seed_offset + 2),
        }

    all_metrics = metrics(group_counts, all_rows, 0)
    monday_metrics = metrics(monday_counts, monday_rows, 10)
    weekdays_counts = tuple(
        conn.execute(
            """
            SELECT COUNT(DISTINCT session_date), COUNT(*) / 78,
                   SUM(fills) FILTER (WHERE window_index=0),
                   SUM(notional_usdc) FILTER (WHERE window_index=0),
                   SUM(fills) FILTER (WHERE window_index>0),
                   SUM(notional_usdc) FILTER (WHERE window_index>0),
                   COUNT(*) FILTER (WHERE window_index=0 AND fills>0),
                   COUNT(*) FILTER (WHERE window_index>0 AND fills>0)
            FROM panel WHERE DAYOFWEEK(session_date) BETWEEN 2 AND 5
            """
        ).fetchone()
    )
    weekdays_metrics = metrics(weekdays_counts, weekday_rows, 20)
    minute_fill_ratio = one_minute[0] / (one_minute[2] / 389)
    minute_notional_ratio = float(one_minute[1]) / (float(one_minute[3]) / 389)
    active_sessions = group_counts[0]
    source_date_count = conn.execute("SELECT COUNT(DISTINCT session_date) FROM source_events").fetchone()[0]
    lines = [
        "# XYZ liquidation activity around the U.S. cash open",
        "",
        "## Result",
        "",
        f"Across {int(all_metrics['market_days']):,} active market-days on {active_sessions:,} NYSE sessions, XYZ-venue perpetual liquidations are concentrated at the 9:30 a.m. New York cash open. The first five minutes contain **{all_metrics['open_fills']:,} fills**, compared with **{fmt(all_metrics['mean_other_fills'])} fills per five-minute window** across the other 77 core-session windows ({fmt(all_metrics['fill_ratio'])}×). The five-minute open contains **${fmt(all_metrics['open_notional'] / 1_000_000)}M** absolute executed notional versus **${fmt(all_metrics['mean_other_notional'] / 1_000_000)}M** per other window ({fmt(all_metrics['notional_ratio'])}×).",
        "",
        f"The opening minute alone is {fmt(minute_fill_ratio)}× the average fill count of the other 389 core-session minutes and {fmt(minute_notional_ratio)}× their average notional. The signal is stronger on Mondays: the first five minutes have {fmt(monday_metrics['fill_ratio'])}× the other-window fill count and {fmt(monday_metrics['notional_ratio'])}× the other-window notional. This supports an opening-time concentration in the XYZ venue data; it does not establish why the concentration occurs or predict a price gap.",
        "",
        "## Comparison",
        "",
        "The baseline is each active market-day's other 77 five-minute windows from 9:35 a.m. through 4:00 p.m. ET. The activity-incidence ratio compares market-days with any fill in the opening window against the average number of active market-windows in those other 77 bins.",
        "",
        "| Session group | Active market-days | Open fills | Other-window mean fills | Fill enrichment (95% date-bootstrap CI) | Open notional | Other-window mean notional | Notional enrichment (95% date-bootstrap CI) | Active-market-window enrichment (95% CI) |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]

    def ci(value: tuple[float, float]) -> str:
        return f"{fmt(value[0])}–{fmt(value[1])}×"

    for name, result in [
        ("All NYSE sessions", all_metrics),
        ("Mondays", monday_metrics),
        ("Tuesday–Friday", weekdays_metrics),
    ]:
        lines.append(
            f"| {name} | {int(result['market_days']):,} | {result['open_fills']:,} | {fmt(result['mean_other_fills'])} | {fmt(result['fill_ratio'])}× ({ci(result['fill_ci'])}) | ${fmt(result['open_notional'] / 1_000_000)}M | ${fmt(result['mean_other_notional'] / 1_000_000)}M | {fmt(result['notional_ratio'])}× ({ci(result['notional_ci'])}) | {fmt(result['active_ratio'])}× ({ci(result['active_ci'])}) |"
        )

    lines.extend(
        [
            "",
            "### First 30 minutes by five-minute bin",
            "",
            "| ET window | All-session fills | All-session notional | Monday fills | Monday notional |",
            "| --- | ---: | ---: | ---: | ---: |",
        ]
    )
    all_by_window = {row[0]: row for row in first_windows}
    monday_by_window = {row[0]: row for row in monday_first_windows}
    for index in range(6):
        all_row = all_by_window.get(index, (index, 0, 0))
        monday_row = monday_by_window.get(index, (index, 0, 0))
        start_minute = 9 * 60 + 30 + index * 5
        end_minute = start_minute + 5
        interval = lambda minute: f"{minute // 60:02d}:{minute % 60:02d}"
        lines.append(
            f"| {interval(start_minute)}–{interval(end_minute)} | {all_row[1]:,} | ${fmt(float(all_row[2]) / 1_000_000)}M | {monday_row[1]:,} | ${fmt(float(monday_row[2]) / 1_000_000)}M |"
        )

    lines.extend(
        [
            "",
            "## Data and method",
            "",
            f"- Source: Hydromancer Reservoir liquidation Parquet, revision `{revision}`; `{source_file_count}` local files match the pinned SHA-256 inventory; `{event_count:,}` XYZ-venue perpetual fills across `{market_count}` market identifiers and quote currency `{quote_symbols}`.",
            f"- Local New York date coverage: {minimum} through {maximum}; the source has events on {source_date_count:,} distinct local dates. Analysis range: {start} through {end}.",
            f"- NYSE schedule: Monday–Friday, excluding full-day closures and early-close dates in the pinned period; the compared core session is 9:30 a.m.–4:00 p.m. ET. Calendar dates follow the [NYSE 2025 calendar](https://www.nyse.com/publicdocs/ICE_NYSE_2025_Yearly_Trading_Calendar.pdf) and [NYSE hours and 2026 holidays](https://www.nyse.com/trade/hours-calendars).",
            "- UTC timestamps are converted with the IANA `America/New_York` timezone, so the 9:30 a.m. window follows daylight-saving transitions. Open window is `[09:30, 09:35)` ET; each comparison bin is five minutes.",
            "- Fill count is the number of source liquidation rows. Notional is `SUM(ABS(price × size))`, retained as USDC; it is not PnL or trader loss. Each fill is counted separately, even when fills share a transaction hash.",
            f"- Confidence intervals are percentile bootstrap intervals over session dates ({bootstrap:,} resamples, seed {seed}); all markets on a date stay together in each resample.",
            "",
            "## Scope limits",
            "",
            "The source identifies venue and asset class but does not provide a reliable stock/commodity/index instrument-kind field. The query therefore uses all `dex='xyz' AND asset_class='perp'` rows (not a hand-picked U.S.-equity ticker list). This includes stock-like, ETF, index, commodity, and other XYZ contracts. Results describe fill timing, not liquidation episodes, weekend return/reopen gaps, trader losses, or causal effects. The NYSE open is a reference clock for these 24/7 contracts, not a venue-defined session.",
            "",
            "## Reproduce",
            "",
            "Download the liquidation partitions named in the checked-in source inventory, then regenerate the report:",
            "",
            "```sh",
            "cargo run -p reservoir -- download --profile full --datasets liquidations --yes",
            "python3 -m pip install -r requirements-data.txt",
            "python3 scripts/research_xyz_open.py --input 'data/raw/liquidations/liquidations_*.parquet' --output docs/XYZ_OPEN_ANALYSIS.md",
            "```",
            "",
        ]
    )
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", default=str(DEFAULT_INPUT), help="DuckDB-compatible file glob")
    parser.add_argument("--start", type=parse_date, help="inclusive local New York date")
    parser.add_argument("--end", type=parse_date, help="inclusive local New York date")
    parser.add_argument("--bootstrap", type=int, default=5000, help="date-cluster bootstrap resamples")
    parser.add_argument("--seed", type=int, default=317, help="deterministic bootstrap seed")
    parser.add_argument("--output", type=Path, help="write Markdown to this path instead of stdout")
    args = parser.parse_args()
    if args.bootstrap < 100:
        parser.error("--bootstrap must be at least 100")
    report = analyze(args.input, args.start, args.end, args.bootstrap, args.seed)
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(report, encoding="utf-8")
    else:
        sys.stdout.write(report)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
