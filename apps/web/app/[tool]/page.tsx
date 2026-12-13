"use client";
import { ArrowLeft, Database, ExternalLink } from "lucide-react";
import Link from "next/link";
import { useParams } from "next/navigation";
import { useEffect, useMemo, useState } from "react";
import "./feature.css";

type Row = {
  venue: string;
  asset_class: string;
  coin: string;
  market_id: string;
  fills: number;
  notional_usdc: string;
  transactions: number;
};
type Minute = {
  timestamp_utc: string;
  long_notional_usdc: string | null;
  short_notional_usdc: string | null;
  unknown_notional_usdc: string | null;
  fills: number;
};
type Episode = {
  start_ms: number;
  end_ms: number;
  peak_ms: number;
  active_minutes: number;
  total_notional: number;
  long_notional: number;
  short_notional: number;
  peak_notional: number;
  threshold_at_peak: number;
  detector: string;
};
type Data = {
  date_utc: string;
  source_revision: string;
  summary: {
    fills: number;
    markets: number;
    venues: number;
    executed_fill_notional_usdc: string;
  };
  top_markets: Row[];
  markets: Array<Row & {
    long_fills: number; short_fills: number;
    long_notional_usdc: string | null; short_notional_usdc: string | null;
  }>;
  venue_totals: Array<{
    venue: string; fills: number; notional_usdc: string; markets: number;
    long_fills: number; short_fills: number;
    long_notional_usdc: string | null; short_notional_usdc: string | null;
    backstop_fills: number;
  }>;
  venue_liquidations_by_minute: Array<{ venue: string; timestamp_utc: string; notional_usdc: string; fills: number; long_notional_usdc: string | null; short_notional_usdc: string | null }>;
  observatory: {
    common_coverage: { start_utc: string; end_exclusive_utc: string; days: number };
    calendar: Array<{ date_utc: string; datasets: Record<string, "observed" | "zero_activity" | "missing" | "unavailable" | "partial"> }>;
    quality: Record<string, number | null>;
  };
  liquidations_by_minute: Minute[];
  btc_candles_1m: Array<{ timestamp_utc: string; close: string }>;
  btc_orderbook_features_1m: Array<{
    timestamp_utc: string;
    best_bid: string;
    best_ask: string;
    bid_depth_top20_usdc: string;
    ask_depth_top20_usdc: string;
  }>;
};
const labels: Record<string, string> = {
  explorer: "Liquidation explorer",
  markets: "Market directory",
  venues: "Venue comparison",
  liquidity: "Liquidity laboratory",
  heatmap: "Historical activity heatmap",
  data: "Coverage and provenance",
  methodology: "Methodology",
  cascades: "Cascade candidates",
  correlations: "Cross-market relationships",
  research: "Event study laboratory",
};
const fmt = (n: number) =>
  new Intl.NumberFormat("en-US", { maximumFractionDigits: 2 }).format(n);
const usd = (n: string | number) =>
  new Intl.NumberFormat("en-US", {
    style: "currency",
    currency: "USD",
    notation: "compact",
    maximumFractionDigits: 2,
  }).format(Number(n));
export default function ToolPage() {
  const { tool } = useParams<{ tool: string }>();
  const [data, setData] = useState<Data | null>(null);
  const [error, setError] = useState(false);
  const [episodes, setEpisodes] = useState<Episode[] | null>(null);
  const [cascadeError, setCascadeError] = useState(false);
  useEffect(() => {
    const c = new AbortController();
    fetch("/api/v1/overview", { signal: c.signal })
      .then((r) => (r.ok ? r.json() : Promise.reject()))
      .then((d) => {
        setData(d);
        setError(false);
      })
      .catch((err) => {
        if (err?.name !== "AbortError") setError(true);
      });
    return () => c.abort();
  }, []);
  useEffect(() => {
    if (tool !== "cascades") return;
    const c = new AbortController();
    fetch("/api/v1/cascades", { signal: c.signal })
      .then((r) => (r.ok ? r.json() : Promise.reject()))
      .then((d) => {
        setEpisodes(d.episodes ?? []);
        setCascadeError(false);
      })
      .catch((err) => {
        if (err?.name !== "AbortError") setCascadeError(true);
      });
    return () => c.abort();
  }, [tool]);
  const hourly = useMemo(() => {
    const bins = Array.from({ length: 24 }, (_, hour) => ({
      hour,
      total: 0,
      fills: 0,
      long: 0,
      short: 0,
    }));
    for (const r of data?.liquidations_by_minute ?? []) {
      const h = Number(r.timestamp_utc.slice(11, 13));
      if (bins[h]) {
        bins[h].total +=
          Number(r.long_notional_usdc ?? 0) +
          Number(r.short_notional_usdc ?? 0) +
          Number(r.unknown_notional_usdc ?? 0);
        bins[h].fills += r.fills;
        bins[h].long += Number(r.long_notional_usdc ?? 0);
        bins[h].short += Number(r.short_notional_usdc ?? 0);
      }
    }
    return bins;
  }, [data]);
  if (error)
    return (
      <Shell title={labels[tool] ?? "Research workspace"}>
        <p className="featureNotice">
          The local sample API is unavailable. Run{" "}
          <code>make data-process</code> and restart the app.
        </p>
      </Shell>
    );
  if (!data)
    return (
      <Shell title={labels[tool] ?? "Research workspace"}>
        <p className="featureNotice">Loading verified sample data…</p>
      </Shell>
    );
  const title = labels[tool] ?? "Research workspace";
  return (
    <Shell title={title}>
      <div className="featureIntro">
        <div>
          <span className="sectionEyebrow">
            HYDROMANCER RESERVOIR · LOCAL SAMPLE
          </span>
          <h1>{title}</h1>
          <p>
            Observed Hyperliquid data · {data.date_utc} UTC · source revision{" "}
            {data.source_revision.slice(0, 8)}
          </p>
        </div>
        <span className="featureBadge">
          <i />
          Sample loaded
        </span>
      </div>
      {tool === "explorer" && (
        <>
          <div className="featureStats">
            <Stat label="Recorded fills" value={fmt(data.summary.fills)} />
            <Stat label="Market groups" value={fmt(data.summary.markets)} />
            <Stat
              label="Observed notional"
              value={usd(data.summary.executed_fill_notional_usdc)}
            />
          </div>
          <Panel
            title="Markets ranked by observed liquidation notional"
            note="This sample view groups fills by market; raw fill pagination and filters are not yet exposed by the API."
          >
            <div className="dataTable">
              <div className="tableHead">
                <span>Market</span>
                <span>Venue</span>
                <span>Fills</span>
                <span>Transactions</span>
                <span>Notional · USDC</span>
              </div>
              {data.top_markets.map((r, i) => (
                <div className="tableRow" key={r.market_id}>
                  <span className="ticker">
                    {String(i + 1).padStart(2, "0")}　{r.coin}
                  </span>
                  <span>
                    {r.venue} · {r.asset_class}
                  </span>
                  <span>{fmt(r.fills)}</span>
                  <span>{fmt(r.transactions)}</span>
                  <b>{usd(r.notional_usdc)}</b>
                </div>
              ))}
            </div>
          </Panel>
        </>
      )}
      {tool === "markets" && (
        <Panel
          title="Market registry · observed in selected day"
          note="Identity includes venue and asset class. The API returns the twelve largest market groups in this one-day sample."
        >
          <div className="marketDirectory">
            {data.top_markets.map((r, i) => (
              <Link
                className="directoryRow"
                href={`/markets/${encodeURIComponent(r.market_id)}`}
                key={r.market_id}
              >
                <span className="marketRank">
                  {String(i + 1).padStart(2, "0")}
                </span>
                <span>
                  <b>{r.coin}</b>
                  <small>
                    {r.venue} · {r.asset_class}
                  </small>
                </span>
                <span>{fmt(r.fills)} fills</span>
                <strong>{usd(r.notional_usdc)}</strong>
              </Link>
            ))}
          </div>
        </Panel>
      )}
      {tool === "venues" && (
        <>
          <Panel
            title="Venue comparison · common sample day"
            note={`All venues use the same complete UTC interval: ${data.observatory.common_coverage.start_utc.slice(0, 10)} · normalized notional is per ${data.observatory.common_coverage.days}-day common period. Small multiples use a separate scale per venue; absolute volume is not an exposure-adjusted risk measure.`}
          >
            <div className="venueSmallMultiples">
              {data.venue_totals.map((venue) => (
                <Link href={`/venues/${encodeURIComponent(venue.venue)}`} className="venueSmallLink" key={venue.venue}>
                  <VenueSmallMultiple venue={venue.venue} rows={data.venue_liquidations_by_minute} />
                </Link>
              ))}
            </div>
            <div className="venueCompareWrap">
              <table className="venueCompareTable">
                <caption>Observed liquidation metrics over the shared UTC sample day</caption>
                <thead><tr><th scope="col">Venue</th><th scope="col">Markets</th><th scope="col">Fills</th><th scope="col">Notional</th><th scope="col">Per common day</th><th scope="col">Mean fill</th><th scope="col">Long / short</th><th scope="col">Backstop fills</th></tr></thead>
                <tbody>{data.venue_totals.map((venue) => (
                  <tr key={venue.venue}><th scope="row"><Link href={`/venues/${encodeURIComponent(venue.venue)}`}>{venue.venue}</Link></th><td>{fmt(venue.markets)}</td><td>{fmt(venue.fills)}</td><td>{usd(venue.notional_usdc)}</td><td>{usd(Number(venue.notional_usdc) / data.observatory.common_coverage.days)}</td><td>{usd(Number(venue.notional_usdc) / Math.max(1, venue.fills))}</td><td>{usd(venue.long_notional_usdc ?? 0)} / {usd(venue.short_notional_usdc ?? 0)}</td><td>{fmt(venue.backstop_fills)}</td></tr>
                ))}</tbody>
              </table>
            </div>
          </Panel>
          <Panel title="Market-by-venue matrix" note="Rows combine matching coin and asset class across venues. Zero means no liquidation fill was recorded in this complete sample day; it does not indicate whether the venue listed the market.">
            <MarketVenueMatrix markets={data.markets} venues={data.venue_totals.map((venue) => venue.venue)} />
          </Panel>
        </>
      )}
      {tool === "heatmap" && (
        <Panel
          title="Liquidation notional by UTC hour"
          note="Each cell sums observed minute buckets. Missing rows are shown as no recorded fills in the loaded complete UTC day."
        >
          <div className="hourGrid">
            {hourly.map((h) => (
              <div
                className="hourCell"
                key={h.hour}
                title={`${String(h.hour).padStart(2, "0")}:00 UTC · ${usd(h.total)} · ${fmt(h.fills)} fills`}
                style={
                  {
                    "--heat": `${Math.max(0.04, h.total / Math.max(1, ...hourly.map((x) => x.total)))}`,
                  } as React.CSSProperties
                }
              >
                <b>{String(h.hour).padStart(2, "0")}</b>
                <span>{usd(h.total)}</span>
              </div>
            ))}
          </div>
          <div className="chartLegend">
            Darker cells indicate higher observed notional · USDC
          </div>
        </Panel>
      )}
      {tool === "liquidity" && (
        <>
          <div className="featureStats">
            <Stat
              label="Observed snapshots"
              value={fmt(data.btc_orderbook_features_1m.length)}
            />
            <Stat
              label="Mean combined depth"
              value={usd(
                String(
                  mean(
                    data.btc_orderbook_features_1m.map(
                      (b) =>
                        Number(b.bid_depth_top20_usdc) +
                        Number(b.ask_depth_top20_usdc),
                    ),
                  ),
                ),
              )}
            />
            <Stat
              label="Mean spread"
              value={`${fmt(mean(data.btc_orderbook_features_1m.map((b) => ((Number(b.best_ask) - Number(b.best_bid)) / ((Number(b.best_ask) + Number(b.best_bid)) / 2)) * 10000)))} bps`}
            />
          </div>
          <Panel
            title="BTC observed depth snapshots"
            note="Minute sampled, up to 20 levels per side. No interpolation is performed between snapshots."
          >
            <div className="dataTable">
              <div className="tableHead">
                <span>Time UTC</span>
                <span>Best bid</span>
                <span>Best ask</span>
                <span>Bid depth</span>
                <span>Ask depth</span>
              </div>
              {data.btc_orderbook_features_1m
                .filter((_, i) => i % 60 === 0)
                .map((b) => (
                  <div className="tableRow" key={b.timestamp_utc}>
                    <span>{b.timestamp_utc.slice(11, 16)}</span>
                    <span>{fmt(Number(b.best_bid))}</span>
                    <span>{fmt(Number(b.best_ask))}</span>
                    <span>{usd(b.bid_depth_top20_usdc)}</span>
                    <b>{usd(b.ask_depth_top20_usdc)}</b>
                  </div>
                ))}
            </div>
          </Panel>
        </>
      )}
      {tool === "data" && (
        <>
          <Panel title="Data Coverage Observatory" note="Each day distinguishes locally observed data, verified zero liquidation activity, source inventory gaps, unavailable archive history, and source data not included in the local sample.">
            <CoverageObservatory calendar={data.observatory.calendar} />
          </Panel>
          <Panel title="Snapshot quality" note="Counts are computed from the loaded source files. Duplicate keys are dataset-specific: exact duplicate liquidation rows, repeated candle market-minute keys, and repeated order-book market timestamps.">
            <QualitySummary quality={data.observatory.quality} />
          </Panel>
          <Panel
            title="Source coverage and lineage"
            note="Coverage ranges are read from the pinned source inventory and dataset analysis; local state comes from the ingestion manifest."
          >
          <div className="coverageFact">
            <b>Source</b>
            <a
              href="https://huggingface.co/datasets/Hydromancer/hyperliquid-reservoir"
              target="_blank"
              rel="noreferrer"
            >
              Hydromancer Reservoir <ExternalLink size={13} />
            </a>
          </div>
          <div className="coverageFact">
            <b>License</b>
            <span>CC BY 4.0 · Hydromancer attribution required</span>
          </div>
          <div className="coverageFact">
            <b>Revision</b>
            <code>{data.source_revision}</code>
          </div>
          <div className="coverageFact">
            <b>Local sample</b>
            <span>
              {data.date_utc} UTC · {fmt(data.summary.fills)} liquidation fills
              · {fmt(data.btc_candles_1m.length)} BTC 1m candles ·{" "}
              {fmt(data.btc_orderbook_features_1m.length)} BTC book snapshots
            </span>
          </div>
          <div className="coverageFact">
            <b>Limits</b>
            <span>
              Candle and book observations are loaded for the selected UTC
              day. Liquidations come from the locally loaded monthly file;
              other months are available at source but are not loaded locally.
            </span>
          </div>
          </Panel>
        </>
      )}
      {tool === "methodology" && (
        <Panel
          title="Definitions used in this sample"
          note="Every displayed value is derived from the pinned local source files."
        >
          <div className="methodRows">
            <Fact title="Executed fill notional">
              Sum of absolute execution price × executed size, quoted in USDC
              for this sample. It is not trader losses or realized PnL.
            </Fact>
            <Fact title="Position side">
              Reservoir direction semantics classify the liquidated position
              being closed. Execution side is a separate field.
            </Fact>
            <Fact title="BTC returns">
              One-minute candle close divided by the first observed close for
              the sample day, expressed as a percentage.
            </Fact>
            <Fact title="Observed depth">
              Sum of price × quantity over the sampled top 20 bid and ask
              levels. This is not continuous liquidity and levels may not cover
              every price band.
            </Fact>
            <Fact title="Coverage">
              Only observations present in the published subset are analyzed.
              Candle trade prices are not liquidation mark prices.
            </Fact>
          </div>
        </Panel>
      )}
      {tool === "cascades" && (
        <Panel
          title={
            episodes === null
              ? "Cascade candidates"
              : `${episodes.length} candidate episodes`
          }
          note="Prior-only rolling median/MAD detector · absolute activity floor · descriptive clusters, not causal propagation. A one-day sample cannot provide a stable long-run baseline."
        >
          {cascadeError && (
            <div className="featureNotice">
              The Axum analytics API is unavailable. Start it with{" "}
              <code>make api</code> to detect candidates using the loaded
              sample.
            </div>
          )}
          {episodes === null && !cascadeError && (
            <div className="featureNotice">
              Running the bounded prior-only detector on 1,440 UTC minute
              intervals…
            </div>
          )}
          {episodes?.length === 0 && (
            <div className="featureNotice">
              No intervals met the configured threshold in the loaded sample.
              This is a negative result for this configuration and date only.
            </div>
          )}
          {episodes?.map((e, i) => (
            <Link
              className="directoryRow"
              href={`/cascades/${e.start_ms}`}
              key={e.start_ms}
            >
              <span className="marketRank">
                {String(i + 1).padStart(2, "0")}
              </span>
              <span>
                <b>
                  {new Date(e.start_ms)
                    .toISOString()
                    .replace("T", " ")
                    .slice(0, 16)}{" "}
                  UTC
                </b>
                <small>
                  {e.active_minutes} elevated minutes · peak{" "}
                  {new Date(e.peak_ms).toISOString().slice(11, 16)} UTC
                </small>
              </span>
              <span>
                Long {usd(e.long_notional)} · Short {usd(e.short_notional)}
              </span>
              <strong>{usd(e.total_notional)}</strong>
            </Link>
          ))}
        </Panel>
      )}
      {tool === "correlations" && (
        <Panel
          title="Cross-market statistics need more than this sample view"
          note="No correlation coefficient is reported from the current one-day top-market summary."
        >
          <div className="featureNotice">
            The current payload contains only minute-wide liquidation totals and
            one reference market’s candle series. It does not contain
            synchronized price series for multiple markets, so a market
            correlation or lead-lag result cannot be calculated here.
          </div>
        </Panel>
      )}
      {tool === "research" && (
        <Panel
          title="Event-study inputs"
          note="Descriptive analysis only; no causal or trading claims."
        >
          <div className="featureNotice">
            The sample has one UTC day and no event-level API or precomputed
            event-study results. Configure and run a reproducible study after
            broader data ingestion is implemented; this page does not infer one
            from insufficient observations.
          </div>
        </Panel>
      )}
      <Link className="backLink" href="/">
        <ArrowLeft size={14} /> Back to overview
      </Link>
    </Shell>
  );
}
function mean(x: number[]) {
  return x.length ? x.reduce((a, b) => a + b, 0) / x.length : 0;
}
function VenueSmallMultiple({ venue, rows }: { venue: string; rows: Data["venue_liquidations_by_minute"] }) {
  const hours = Array.from({ length: 24 }, (_, hour) => ({ hour, long: 0, short: 0 }));
  for (const row of rows) {
    if (row.venue !== venue) continue;
    const hour = Number(row.timestamp_utc.slice(11, 13));
    hours[hour].long += Number(row.long_notional_usdc ?? 0);
    hours[hour].short += Number(row.short_notional_usdc ?? 0);
  }
  const max = Math.max(1, ...hours.map((hour) => hour.long + hour.short));
  return <div className="venueSmall"><b>{venue}</b><svg viewBox="0 0 240 76" role="img" aria-label={`${venue} long and short liquidation notional by UTC hour`}>{hours.map((hour) => {
    const x = hour.hour * 10;
    const longHeight = hour.long / max * 54;
    const shortHeight = hour.short / max * 54;
    return <g key={hour.hour}><rect x={x + 1} y={64 - longHeight} width="7" height={longHeight} fill="#ff626d"><title>{String(hour.hour).padStart(2, "0")}:00 UTC · long positions · {usd(hour.long)}</title></rect><rect x={x + 1} y={64 - longHeight - shortHeight} width="7" height={shortHeight} fill="#35d5b2"><title>{String(hour.hour).padStart(2, "0")}:00 UTC · short positions · {usd(hour.short)}</title></rect></g>;
  })}<line x1="0" y1="64.5" x2="240" y2="64.5" stroke="#303b49" /></svg><div><span>00</span><span>06</span><span>12</span><span>18</span><span>24 UTC</span></div></div>;
}
function MarketVenueMatrix({ markets, venues }: { markets: Data["markets"]; venues: string[] }) {
  const instruments = new Map<string, { coin: string; asset_class: string; perVenue: Map<string, Data["markets"][number]> }>();
  for (const market of markets) {
    const key = `${market.asset_class}|${market.coin}`;
    const entry = instruments.get(key) ?? { coin: market.coin, asset_class: market.asset_class, perVenue: new Map() };
    entry.perVenue.set(market.venue, market);
    instruments.set(key, entry);
  }
  const rows = [...instruments.entries()].map(([key, value]) => ({ key, ...value, total: [...value.perVenue.values()].reduce((sum, market) => sum + Number(market.notional_usdc), 0) })).sort((a, b) => b.total - a.total);
  const max = Math.max(1, ...markets.map((market) => Number(market.notional_usdc)));
  return <div className="venueMatrixWrap"><table className="venueMatrix"><caption>Executed liquidation notional by instrument and venue, {markets.length} market identities</caption><thead><tr><th scope="col">Instrument</th>{venues.map((venue) => <th scope="col" key={venue}>{venue}</th>)}</tr></thead><tbody>{rows.map((row) => <tr key={row.key}><th scope="row"><b>{row.coin}</b><small>{row.asset_class} · all venue identities</small></th>{venues.map((venue) => {
    const market = row.perVenue.get(venue);
    const notional = Number(market?.notional_usdc ?? 0);
    return <td key={venue} style={{ "--matrix-heat": `${market ? 0.12 + 0.72 * notional / max : 0}` } as React.CSSProperties} title={market ? `${row.coin} · ${venue} · ${fmt(market.fills)} fills · ${usd(notional)}` : `${row.coin} · ${venue} · no liquidation fills in this complete sample day`}><b>{usd(notional)}</b><small>{fmt(market?.fills ?? 0)} fills</small></td>;
  })}</tr>)}</tbody></table></div>;
}
const coverageStates = [
  ["observed", "Observed locally"],
  ["zero_activity", "Confirmed zero liquidations"],
  ["missing", "Missing source file"],
  ["unavailable", "Outside source history"],
  ["partial", "Available at source, not loaded"],
] as const;
function CoverageObservatory({ calendar }: { calendar: Data["observatory"]["calendar"] }) {
  const datasets = [
    ["liquidations", "Liquidations"],
    ["candles_1m", "1m candles"],
    ["orderbooks_perps", "Perpetual order books"],
  ];
  const counts = Object.fromEntries(coverageStates.map(([state]) => [state, calendar.reduce((sum, day) => sum + Object.values(day.datasets).filter((value) => value === state).length, 0)]));
  const months = calendar.map((day, index) => ({ month: day.date_utc.slice(0, 7), index })).filter(({ month }, index, all) => index === 0 || month !== all[index - 1]?.month);
  return <div className="coverageObservatory"><div className="coverageTimelineScroller" style={{ "--coverage-days": calendar.length } as React.CSSProperties}><div className="coverageDateAxis">{months.map(({ month, index }) => <span key={month} style={{ left: `${index * 8}px` }}>{month}</span>)}</div>{datasets.map(([key, label]) => <div className="coverageTimelineRow" key={key}><b>{label}</b><div className="coverageTimeline" role="img" aria-label={`${label} coverage across ${calendar[0]?.date_utc} to ${calendar.at(-1)?.date_utc}`}>{calendar.map((day) => <i key={day.date_utc} className={`coverageDay coverage-${day.datasets[key]}`} title={`${label} · ${day.date_utc} · ${day.datasets[key]}`} />)}</div></div>)}</div><div className="coverageLegend">{coverageStates.map(([state, label]) => <span key={state}><i className={`coverageDay coverage-${state}`} />{label} <b>{counts[state] ?? 0}</b></span>)}</div><p className="coverageExplanation">Source-file presence comes from the pinned inventory. “Observed locally” means the ingestion manifest includes the file. Zero activity is assigned only to a day inside a locally loaded liquidation month with no recorded fills. “Available at source, not loaded” marks partial local archive coverage; it does not claim missing records at the source.</p></div>;
}
function QualitySummary({ quality }: { quality: Data["observatory"]["quality"] }) {
  const metrics: Array<[string, string]> = [
    ["Duplicate liquidation rows", "duplicate_liquidation_rows"],
    ["Repeated candle market-minute keys", "duplicate_candle_minutes"],
    ["Repeated order-book snapshots", "duplicate_orderbook_snapshots"],
    ["Duplicate files skipped", "duplicate_skipped_files"],
    ["Quarantined files", "quarantined_files"],
    ["Invalid OHLC rows", "invalid_ohlc_rows"],
    ["Invalid or empty book sides", "invalid_or_empty_orderbook_sides"],
    ["Crossed book quotes", "crossed_orderbook_quotes"],
  ];
  return <div className="qualityGrid">{metrics.map(([label, key]) => <div className="qualityMetric" key={key}><span>{label}</span><b>{quality[key] === null || quality[key] === undefined ? "Not measured" : fmt(quality[key] as number)}</b></div>)}</div>;
}
function Shell({
  title,
  children,
}: {
  title: string;
  children: React.ReactNode;
}) {
  return (
    <main className="featureShell">
      <header className="featureTop">
        <Link href="/">
          RESERVOIR <small>MARKET INTELLIGENCE</small>
        </Link>
        <span>Research　/　{title}</span>
        <Link href="/data">
          <Database size={14} /> Source data
        </Link>
      </header>
      <div className="featureContent">
        {children}
        <footer className="featureFooter">
          Hydromancer Reservoir · CC BY 4.0 · All times UTC · Observed snapshot
          data
        </footer>
      </div>
    </main>
  );
}
function Panel({
  title,
  note,
  children,
}: {
  title: string;
  note: string;
  children: React.ReactNode;
}) {
  return (
    <section className="featurePanel">
      <header>
        <div>
          <h2>{title}</h2>
          <p>{note}</p>
        </div>
      </header>
      {children}
    </section>
  );
}
function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="featureStat">
      <span>{label}</span>
      <b>{value}</b>
    </div>
  );
}
function Fact({ title, children }: { title: string; children: string }) {
  return (
    <div className="methodRow">
      <b>{title}</b>
      <span>{children}</span>
    </div>
  );
}
