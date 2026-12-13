"use client";
import { Pause, Play, RotateCcw, SkipBack, SkipForward } from "lucide-react";
import Link from "next/link";
import { useParams } from "next/navigation";
import { useEffect, useMemo, useState } from "react";
import "../feature.css";

type Market = {
  market_id: string;
  coin: string;
  venue: string;
  asset_class: string;
  fills: number;
  notional_usdc: string;
  transactions: number;
};
type Candle = {
  timestamp_utc: string;
  open: string;
  high: string;
  low: string;
  close: string;
  volume: string;
};
type Book = {
  timestamp_utc: string;
  best_bid: string;
  best_ask: string;
  bid_depth_top20_usdc: string;
  ask_depth_top20_usdc: string;
};
type Data = {
  top_markets: Market[];
  markets: Array<Market & { long_fills: number; short_fills: number; long_notional_usdc: string | null; short_notional_usdc: string | null }>;
  venue_totals: Array<{ venue: string; fills: number; notional_usdc: string; markets: number; long_fills: number; short_fills: number; long_notional_usdc: string | null; short_notional_usdc: string | null; backstop_fills: number }>;
  venue_liquidations_by_minute: Array<{ venue: string; timestamp_utc: string; notional_usdc: string; fills: number; long_notional_usdc: string | null; short_notional_usdc: string | null }>;
  observatory: { common_coverage: { days: number; start_utc: string; end_exclusive_utc: string } };
  btc_candles_1m: Candle[];
  btc_orderbook_features_1m: Book[];
  date_utc: string;
};
type EventMinute = {
  timestamp_utc: string;
  long_notional_usdc: string | null;
  short_notional_usdc: string | null;
  unknown_notional_usdc: string | null;
  fills: number;
};
type Replay = {
  episode: {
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
  events_by_minute: EventMinute[];
  candles: Candle[];
  book_observations: Book[];
  warning: string;
};
const fmt = (n: number) =>
  new Intl.NumberFormat("en-US", { maximumFractionDigits: 2 }).format(n);
const money = (n: number) =>
  new Intl.NumberFormat("en-US", {
    style: "currency",
    currency: "USD",
    notation: "compact",
    maximumFractionDigits: 2,
  }).format(n);

export default function Detail() {
  const { tool, id } = useParams<{ tool: string; id: string }>();
  const key = decodeURIComponent(id);
  const [data, setData] = useState<Data | null>(null);
  const [replay, setReplay] = useState<Replay | null>(null);
  const [replayError, setReplayError] = useState(false);
  const [cursor, setCursor] = useState(0);
  const [playing, setPlaying] = useState(false);
  useEffect(() => {
    fetch("/api/v1/overview")
      .then((r) => (r.ok ? r.json() : null))
      .then(setData)
      .catch(() => {});
  }, []);
  useEffect(() => {
    if (tool !== "cascades") return;
    const controller = new AbortController();
    fetch(`/api/v1/cascades/${encodeURIComponent(key)}/replay`, {
      signal: controller.signal,
    })
      .then((r) => (r.ok ? r.json() : Promise.reject()))
      .then((value: Replay) => {
        setReplay(value);
        setReplayError(false);
        setCursor(0);
      })
      .catch((err) => {
        if (err?.name !== "AbortError") setReplayError(true);
      });
    return () => controller.abort();
  }, [tool, key]);
  useEffect(() => {
    if (!playing) return;
    const end = (replay?.events_by_minute.length ?? 1) - 1;
    if (cursor >= end) return;
    const timer = window.setTimeout(() => {
      const next = Math.min(cursor + 1, end);
      setCursor(next);
      if (next >= end) setPlaying(false);
    }, 550);
    return () => window.clearTimeout(timer);
  }, [playing, replay, cursor]);
  const market = data?.markets.find((m) => m.market_id === key);
  const venue = data?.venue_totals.find((v) => v.venue === key);
  const btc = key === "BTC" || key === "hyperliquid|perp|BTC";
  const visibleEvents = useMemo(
    () => replay?.events_by_minute.slice(0, cursor + 1) ?? [],
    [replay, cursor],
  );
  const currentEvent =
    replay?.events_by_minute[
      Math.min(cursor, Math.max(0, (replay?.events_by_minute.length ?? 1) - 1))
    ];
  const eventTime = currentEvent ? Date.parse(currentEvent.timestamp_utc) : 0;
  const visibleCandles =
    replay?.candles.filter((c) => {
      const t = Date.parse(c.timestamp_utc);
      return (
        t >= (replay?.episode.start_ms ?? 0) - 60 * 60 * 1000 && t <= eventTime
      );
    }) ?? [];
  const currentCandle = visibleCandles.at(-1);
  const visibleBooks =
    replay?.book_observations.filter(
      (b) => Date.parse(b.timestamp_utc) <= eventTime,
    ) ?? [];
  const currentBook = visibleBooks.at(-1);
  const cumulative = useMemo(
    () =>
      visibleEvents.reduce(
        (a, e) =>
          a +
          Number(e.long_notional_usdc ?? 0) +
          Number(e.short_notional_usdc ?? 0) +
          Number(e.unknown_notional_usdc ?? 0),
        0,
      ),
    [visibleEvents],
  );
  const prices = visibleCandles.map((c) => Number(c.close));
  const startPrice = prices[0] ?? 0;
  const returnPct =
    prices.length && startPrice ? (prices.at(-1)! / startPrice - 1) * 100 : 0;
  const title =
    market?.coin ??
    venue?.venue ??
    (btc
      ? "BTC perpetual sample"
      : tool === "cascades"
        ? "Cascade replay"
        : "Requested record");
  return (
    <main className="featureShell">
      <header className="featureTop">
        <Link href="/">
          RESERVOIR <small>MARKET INTELLIGENCE</small>
        </Link>
        <span>
          <Link href={`/${tool}`}>{tool}</Link>　/　{title}
        </span>
        <Link href="/data">Source data</Link>
      </header>
      <div className="featureContent">
        <div className="featureIntro">
          <div>
            <span className="sectionEyebrow">
              {tool === "markets"
                ? "MARKET INVESTIGATION"
                : tool === "venues"
                  ? "VENUE INVESTIGATION"
                  : tool === "cascades"
                    ? "OBSERVED HISTORICAL REPLAY"
                    : "REFERENCE MARKET"}
            </span>
            <h1>{title}</h1>
            <p>
              {data
                ? `${data.date_utc} UTC · ${market?.venue ?? venue?.venue ?? "Hyperliquid"} · ${market?.asset_class ?? "perp"}`
                : "Loading local sample"}
            </p>
          </div>
          {tool === "cascades" && replay && (
            <span className="featureBadge">
              <i />
              Prior-only MAD candidate · {replay.episode.active_minutes}{" "}
              elevated minutes
            </span>
          )}
        </div>
        {tool === "markets" && market && (
          <section className="featurePanel">
            <header>
              <div>
                <h2>Observed liquidation activity</h2>
                <p>
                  Ranked sample-day market summary · identity {market.market_id}
                </p>
              </div>
            </header>
            <div className="featureStats">
              <div className="featureStat">
                <span>Fills</span>
                <b>{market.fills.toLocaleString()}</b>
              </div>
              <div className="featureStat">
                <span>Transactions</span>
                <b>{market.transactions.toLocaleString()}</b>
              </div>
              <div className="featureStat">
                <span>Executed notional · USDC</span>
                <b>{money(Number(market.notional_usdc))}</b>
              </div>
            </div>
            <p className="featureNotice">
              This payload includes every market group in the sample day. The
              detail view shows the market&rsquo;s liquidation totals; its
              BTC candle and book panels remain reference-series views and do
              not represent this market&rsquo;s own price or depth.
            </p>
          </section>
        )}
        {tool === "markets" && !market && (
          <section className="featurePanel">
            <header>
              <div>
                <h2>Not in the loaded sample</h2>
                <p>The requested market is absent from the sample payload.</p>
              </div>
            </header>
            <Link className="backLink" href="/markets">
              Return to market directory
            </Link>
          </section>
        )}
        {tool === "venues" && data && venue && (
          <section className="featurePanel">
            <header>
              <div>
                <h2>Market groups in the selected sample</h2>
                <p>
                  {venue.fills.toLocaleString()} fills ·{" "}
                  {money(Number(venue.notional_usdc))} quoted notional
                </p>
              </div>
            </header>
            <div className="venueDetailMetrics">
              <div><span>Market groups</span><b>{venue.markets}</b></div>
              <div><span>Mean fill notional</span><b>{money(Number(venue.notional_usdc) / Math.max(1, venue.fills))}</b></div>
              <div><span>Common-period notional</span><b>{money(Number(venue.notional_usdc) / data.observatory.common_coverage.days)}</b></div>
              <div><span>Backstop fills</span><b>{venue.backstop_fills}</b></div>
            </div>
            <VenueDetailTimeline venue={key} rows={data.venue_liquidations_by_minute} />
            <div className="marketDirectory">
              {data?.markets
                .filter((m) => m.venue === key)
                .sort((a, b) => Number(b.notional_usdc) - Number(a.notional_usdc))
                .map((m) => (
                  <Link
                    className="directoryRow"
                    href={`/markets/${encodeURIComponent(m.market_id)}`}
                    key={m.market_id}
                  >
                    <span className="marketRank">↗</span>
                    <span>
                      <b>{m.coin}</b>
                      <small>
                        {m.venue} · {m.asset_class}
                      </small>
                    </span>
                    <span>{m.fills.toLocaleString()} fills</span>
                    <strong>{money(Number(m.notional_usdc))}</strong>
                  </Link>
                ))}
            </div>
            <p className="featureNotice">Market groups are ranked over the shared {data.observatory.common_coverage.days}-day UTC period. Missing rows mean no liquidation fill in this sample period, not an unlisted market. These figures are not adjusted for exposure.</p>
          </section>
        )}
        {tool === "cascades" && (
          <>
            {replayError && (
              <section className="featurePanel">
                <div className="featureNotice">
                  This candidate is unavailable in the loaded sample or the Axum
                  service is offline. Run <code>make api</code> and return to
                  the <Link href="/cascades">candidate catalog</Link>.
                </div>
              </section>
            )}
            {replay && (
              <>
                <div className="featureStats">
                  <div className="featureStat">
                    <span>Replay cursor · UTC</span>
                    <b>
                      {currentEvent?.timestamp_utc
                        .replace("T", " ")
                        .slice(0, 16) ?? "—"}
                    </b>
                  </div>
                  <div className="featureStat">
                    <span>Cumulative observed notional</span>
                    <b>{money(cumulative)}</b>
                  </div>
                  <div className="featureStat">
                    <span>BTC close return in view</span>
                    <b>{`${returnPct >= 0 ? "+" : ""}${fmt(returnPct)}%`}</b>
                  </div>
                </div>
                <section className="featurePanel replayPanel">
                  <header>
                    <div>
                      <h2>Price response and liquidation activity</h2>
                      <p>
                        Only source observations at or before the playback
                        cursor are rendered.
                      </p>
                    </div>
                    <span className="featureBadge">
                      <i />
                      {cursor + 1} / {replay.events_by_minute.length} observed
                      event minutes
                    </span>
                  </header>
                  <div className="replayChart">
                    <svg
                      viewBox="0 0 1000 220"
                      preserveAspectRatio="none"
                      role="img"
                      aria-label="BTC candle close series revealed through the current replay cursor"
                    >
                      <line x1="0" y1="190" x2="1000" y2="190" />
                      <line x1="0" y1="110" x2="1000" y2="110" />
                      {prices.length > 1 && <path d={chartPath(prices)} />}
                    </svg>
                    <div className="replayChartMeta">
                      <span>
                        {visibleCandles[0]?.timestamp_utc.slice(11, 16) ?? "—"}{" "}
                        UTC
                      </span>
                      <span>
                        BTC / Hyperliquid · 1m candle closes · trade price, not
                        liquidation mark price
                      </span>
                      <span>
                        {currentCandle
                          ? fmt(Number(currentCandle.close))
                          : "No candle yet"}
                      </span>
                    </div>
                  </div>
                  <div className="replayControls">
                    <button
                      type="button"
                      onClick={() => {
                        setPlaying(false);
                        setCursor(0);
                      }}
                      title="Restart"
                    >
                      <RotateCcw size={15} />
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setPlaying(false);
                        setCursor((i) => Math.max(0, i - 1));
                      }}
                      title="Step backward"
                    >
                      <SkipBack size={15} />
                    </button>
                    <button
                      type="button"
                      className="playButton"
                      onClick={() => {
                        if (cursor >= replay.events_by_minute.length - 1)
                          setCursor(0);
                        setPlaying((v) => !v);
                      }}
                      title={playing ? "Pause" : "Play"}
                    >
                      {playing ? <Pause size={15} /> : <Play size={15} />}
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setPlaying(false);
                        setCursor((i) =>
                          Math.min(replay.events_by_minute.length - 1, i + 1),
                        );
                      }}
                      title="Step forward"
                    >
                      <SkipForward size={15} />
                    </button>
                    <input
                      aria-label="Replay timeline"
                      type="range"
                      min="0"
                      max={Math.max(0, replay.events_by_minute.length - 1)}
                      value={Math.min(
                        cursor,
                        Math.max(0, replay.events_by_minute.length - 1),
                      )}
                      onChange={(e) => {
                        setPlaying(false);
                        setCursor(Number(e.target.value));
                      }}
                    />
                    <span>
                      {replay.episode.start_ms
                        ? new Date(replay.episode.start_ms)
                            .toISOString()
                            .slice(11, 16)
                        : "—"}{" "}
                      —{" "}
                      {new Date(replay.episode.end_ms)
                        .toISOString()
                        .slice(11, 16)}{" "}
                      UTC
                    </span>
                  </div>
                </section>
                <section className="featurePanel">
                  <header>
                    <div>
                      <h2>Observed liquidity at cursor</h2>
                      <p>
                        Latest sampled BTC order book at or before the selected
                        event minute; no intervening states are inferred.
                      </p>
                    </div>
                  </header>
                  <div className="featureStats">
                    <div className="featureStat">
                      <span>Snapshot UTC</span>
                      <b>
                        {currentBook?.timestamp_utc.slice(11, 16) ??
                          "No prior snapshot"}
                      </b>
                    </div>
                    <div className="featureStat">
                      <span>Best bid / ask</span>
                      <b>
                        {currentBook
                          ? `${fmt(Number(currentBook.best_bid))} / ${fmt(Number(currentBook.best_ask))}`
                          : "—"}
                      </b>
                    </div>
                    <div className="featureStat">
                      <span>Top-20 combined depth</span>
                      <b>
                        {currentBook
                          ? money(
                              Number(currentBook.bid_depth_top20_usdc) +
                                Number(currentBook.ask_depth_top20_usdc),
                            )
                          : "—"}
                      </b>
                    </div>
                  </div>
                </section>
                <section className="featurePanel">
                  <header>
                    <div>
                      <h2>Event feed through cursor</h2>
                      <p>
                        Minute aggregates; fill-level records are not included
                        in this replay payload.
                      </p>
                    </div>
                  </header>
                  <div className="dataTable">
                    <div className="tableHead">
                      <span>Time UTC</span>
                      <span>Position-side long</span>
                      <span>Position-side short</span>
                      <span>Other / unknown</span>
                      <span>Fills</span>
                    </div>
                    {visibleEvents
                      .slice(-12)
                      .reverse()
                      .map((e) => (
                        <div className="tableRow" key={e.timestamp_utc}>
                          <span>{e.timestamp_utc.slice(11, 19)}</span>
                          <span>
                            {money(Number(e.long_notional_usdc ?? 0))}
                          </span>
                          <span>
                            {money(Number(e.short_notional_usdc ?? 0))}
                          </span>
                          <span>
                            {money(Number(e.unknown_notional_usdc ?? 0))}
                          </span>
                          <b>{e.fills}</b>
                        </div>
                      ))}
                  </div>
                </section>
                <p className="featureNotice">
                  {replay.warning} Episode candidates are clusters of observed
                  activity; temporal order does not demonstrate cause or
                  contagion. Candle prices are trade prices. Order-book values
                  are discrete minute snapshots.
                </p>
              </>
            )}
          </>
        )}
        {data && btc && (
          <section className="featurePanel">
            <header>
              <div>
                <h2>
                  Observed BTC candles · {data.btc_candles_1m.length} minutes
                </h2>
                <p>Local 1 minute source observations for {data.date_utc}</p>
              </div>
            </header>
            <div className="dataTable">
              <div className="tableHead">
                <span>Time UTC</span>
                <span>Open</span>
                <span>High</span>
                <span>Low</span>
                <span>Close</span>
              </div>
              {data.btc_candles_1m
                .filter((_, i) => i % 60 === 0)
                .map((c) => (
                  <div className="tableRow" key={c.timestamp_utc}>
                    <span>{c.timestamp_utc.slice(11, 16)}</span>
                    <span>{Number(c.open).toLocaleString()}</span>
                    <span>{Number(c.high).toLocaleString()}</span>
                    <span>{Number(c.low).toLocaleString()}</span>
                    <b>{Number(c.close).toLocaleString()}</b>
                  </div>
                ))}
            </div>
          </section>
        )}
        <Link className="backLink" href={`/${tool}`}>
          ← Back to {tool}
        </Link>
        <footer className="featureFooter">
          Hydromancer Reservoir · CC BY 4.0 · All times UTC
        </footer>
      </div>
    </main>
  );
}

function VenueDetailTimeline({ venue, rows }: { venue: string; rows: Data["venue_liquidations_by_minute"] }) {
  const hours = Array.from({ length: 24 }, (_, hour) => ({ hour, long: 0, short: 0 }));
  for (const row of rows) {
    if (row.venue !== venue) continue;
    const hour = Number(row.timestamp_utc.slice(11, 13));
    hours[hour].long += Number(row.long_notional_usdc ?? 0);
    hours[hour].short += Number(row.short_notional_usdc ?? 0);
  }
  const max = Math.max(1, ...hours.map((hour) => hour.long + hour.short));
  return <div className="venueDetailChart"><h3>Long and short liquidation flow by UTC hour</h3><svg viewBox="0 0 720 140" role="img" aria-label={`${venue} liquidation flow by hour`}>
    {hours.map((hour) => { const x = hour.hour * 30; const longHeight = hour.long / max * 105; const shortHeight = hour.short / max * 105; return <g key={hour.hour}><rect x={x + 3} y={126 - longHeight} width="11" height={longHeight} fill="#ff626d"><title>{String(hour.hour).padStart(2, "0")}:00 · long positions closed · {money(hour.long)}</title></rect><rect x={x + 3} y={126 - longHeight - shortHeight} width="11" height={shortHeight} fill="#35d5b2"><title>{String(hour.hour).padStart(2, "0")}:00 · short positions closed · {money(hour.short)}</title></rect></g>; })}
    <line x1="0" y1="126.5" x2="720" y2="126.5" stroke="#303b49" />
  </svg><div className="venueDetailTicks"><span>00:00</span><span>06:00</span><span>12:00</span><span>18:00</span><span>24:00 UTC</span></div></div>;
}

function chartPath(values: number[]) {
  const lo = Math.min(...values);
  const hi = Math.max(...values);
  const spread = hi - lo || 1;
  return values
    .map(
      (v, i) =>
        `${i ? "L" : "M"} ${((i / Math.max(1, values.length - 1)) * 1000).toFixed(2)} ${(195 - ((v - lo) / spread) * 170).toFixed(2)}`,
    )
    .join(" ");
}
