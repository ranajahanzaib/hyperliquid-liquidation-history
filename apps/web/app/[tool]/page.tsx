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
  venue_totals: Array<{ venue: string; fills: number; notional_usdc: string }>;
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
        <Panel
          title="Observed liquidation activity by venue"
          note="Counts and absolute executed fill notional use the selected UTC sample day; they are not exposure-adjusted risk estimates."
        >
          <div className="venueRows">
            {data.venue_totals.map((v) => (
              <div className="venueRow" key={v.venue}>
                <b>{v.venue}</b>
                <div className="venueBar">
                  <i
                    style={{
                      width: `${Math.max(2, (Number(v.notional_usdc) / Number(data.venue_totals[0]?.notional_usdc ?? 1)) * 100)}%`,
                    }}
                  />
                </div>
                <span>{fmt(v.fills)} fills</span>
                <strong>{usd(v.notional_usdc)}</strong>
              </div>
            ))}
          </div>
        </Panel>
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
        <Panel
          title="Source coverage and lineage"
          note="Coverage ranges reflect the published source inventory; local records are limited to the sample date listed above."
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
              Other dates are unavailable locally. Missing candle and book
              coverage is never filled with fabricated values.
            </span>
          </div>
        </Panel>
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
