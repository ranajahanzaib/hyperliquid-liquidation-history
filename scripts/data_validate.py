#!/usr/bin/env python3
"""Validate local sample Parquet schemas, coverage and basic market-data invariants with DuckDB."""
import datetime as dt
import json
import pathlib
import tempfile

import duckdb

ROOT = pathlib.Path(__file__).resolve().parents[1]

def main():
    inventory = json.loads((ROOT / "data/manifests/source-inventory.json").read_text())
    ingestion = json.loads((ROOT / "data/manifests/ingestion-manifest.json").read_text())
    day = dt.date.fromisoformat(ingestion["files"][0]["source_path"].rsplit("_", 1)[-1].removesuffix(".parquet"))
    paths = {f["source_path"].split("/",1)[0]: ROOT / f["path"] for f in ingestion["files"]}
    if ingestion["source_revision"] != inventory["revision"]:
        raise SystemExit("ingestion manifest revision does not match source inventory")
    required = {"liquidations", "candles_1m", "orderbooks_perps"}
    if set(paths) != required:
        raise SystemExit(f"sample must contain exactly {sorted(required)}")
    connection = duckdb.connect()
    connection.execute("SET TimeZone='UTC'")
    tables = {}
    for name,path in paths.items():
        if not path.exists():
            raise SystemExit(f"missing sample file: {path}")
        sql_path = path.as_posix().replace("'", "''")
        description = connection.execute(f"DESCRIBE SELECT * FROM read_parquet('{sql_path}')").fetchall()
        count = connection.execute(f"SELECT count(*) FROM read_parquet('{sql_path}')").fetchone()[0]
        tables[name] = {"rows":count,"schema":[{"name":r[0],"type":r[1],"nullable":r[2]} for r in description]}
    liq = paths["liquidations"].as_posix().replace("'", "''")
    can = paths["candles_1m"].as_posix().replace("'", "''")
    book = paths["orderbooks_perps"].as_posix().replace("'", "''")
    day_s = day.isoformat()
    liq_stats = connection.execute("""SELECT count(*),sum(abs(price*size)),count(DISTINCT coin),count(DISTINCT dex),
      count(*) FILTER(WHERE liquidation_method='backstop'), count(*) FILTER(WHERE price IS NULL OR size IS NULL OR direction IS NULL)
      FROM read_parquet(?) WHERE CAST(timestamp AS DATE)=?""",[liq,day_s]).fetchone()
    candle_bad = connection.execute("""SELECT count(*) FROM read_parquet(?) WHERE CAST(minute AS DATE)=?
      AND (low>least(open,close) OR high<greatest(open,close) OR low>high)""",[can,day_s]).fetchone()[0]
    candle_count = connection.execute("SELECT count(*) FROM read_parquet(?) WHERE CAST(minute AS DATE)=? AND asset_class='perp'",[can,day_s]).fetchone()[0]
    book_bad = connection.execute("""SELECT count(*) FILTER(WHERE bids IS NULL OR asks IS NULL OR array_length(bids)=0 OR array_length(asks)=0),
      count(*) FILTER(WHERE try_cast(bids[1].px AS DECIMAL(28,8))>=try_cast(asks[1].px AS DECIMAL(28,8)))
      FROM read_parquet(?) WHERE CAST(time AS DATE)=?""",[book,day_s]).fetchone()
    if liq_stats[5] != 0 or candle_bad != 0 or book_bad != (0,0):
        raise SystemExit(f"sample validation failed: null_core={liq_stats[5]}, bad_ohlc={candle_bad}, bad_books={book_bad}")
    report={"source_revision":inventory["revision"],"sample_day_utc":day_s,"generated_at_utc":dt.datetime.now(dt.timezone.utc).isoformat(),"engine":f"DuckDB {duckdb.__version__}","liquidations":{"fills":liq_stats[0],"absolute_fill_notional_quote_units":str(liq_stats[1]),"markets":liq_stats[2],"venues":liq_stats[3],"backstop_fills":liq_stats[4]},"candles":{"all_asset_class_rows":tables['candles_1m']['rows'],"perpetual_rows":candle_count,"invalid_ohlc_rows":candle_bad},"orderbooks":{"snapshots":tables['orderbooks_perps']['rows'],"invalid_or_empty_sides":book_bad[0],"crossed_best_quotes":book_bad[1]},"schemas":{name:value['schema'] for name,value in tables.items()}}
    output=ROOT/'data/manifests/validation-report.json';output.parent.mkdir(parents=True,exist_ok=True)
    with tempfile.NamedTemporaryFile(mode='w',encoding='utf-8',dir=output.parent,delete=False) as fp:
        json.dump(report,fp,indent=2);fp.write("\n");temp=pathlib.Path(fp.name)
    temp.replace(output)
    print(f"Validated {day_s} UTC: {liq_stats[0]:,} fills; {candle_count:,} perp candles; {tables['orderbooks_perps']['rows']:,} book snapshots; 0 OHLC or crossed-book errors.")
    print(f"Report: {output.relative_to(ROOT)}")

if __name__=='__main__':
    main()
