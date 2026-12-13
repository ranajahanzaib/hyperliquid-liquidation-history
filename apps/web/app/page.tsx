"use client";
import {
  Activity,
  ArrowDownRight,
  BookOpen,
  ChartNoAxesCombined,
  ChevronDown,
  Database,
  Layers3,
  ListFilter,
  Menu,
  Settings2,
  ShieldCheck,
  Store,
  Waves,
  X,
} from "lucide-react";
import Link from "next/link";
import { hierarchy, treemap, treemapSquarify } from "d3";
import { createChart, createSeriesMarkers, HistogramSeries, LineSeries, type UTCTimestamp } from "lightweight-charts";
import { MarketDataTable } from "@/components/market-data-table";
import { FullscreenButton } from "@/components/fullscreen-button";
import { useEffect, useRef, useState } from "react";

type Point = {
  timestamp_utc: string;
  long_notional_usdc?: string | null;
  short_notional_usdc?: string | null;
  long_fills?: number;
  short_fills?: number;
  fills?: number;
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
type EventEpisode = { peak_ms: number; start_ms: number; end_ms: number; total_notional: number };
type Overview = {
  date_utc: string;
  source_revision: string;
  summary: {
    fills: number;
    executed_fill_notional_usdc: string;
    markets: number;
    venues: number;
    backstop_fills: number;
    long_position_fills: number;
    short_position_fills: number;
    unknown_side_fills: number;
  };
  top_markets: Array<{
    market_id: string;
    venue: string;
    coin: string;
    fills: number;
    notional_usdc: string;
    transactions: number;
  }>;
  markets: Array<{
    market_id: string; venue: string; asset_class: string; coin: string;
    fills: number; notional_usdc: string; transactions: number;
    long_fills: number; short_fills: number;
    long_notional_usdc: string | null; short_notional_usdc: string | null;
  }>;
  market_liquidations_by_minute: Array<{ market_id: string; timestamp_utc: string; long_notional_usdc: string | null; short_notional_usdc: string | null; unknown_notional_usdc: string | null; fills: number }>;
  daily_liquidation_activity: Array<{ market_id: string; date_utc: string; fills: number; notional_usdc: string }>;
  largest_fills: Array<{ venue: string; asset_class: string; coin: string; timestamp_utc: string; position_side: string | null; price: string; size: string; notional_usdc: string }>;
  liquidation_size_distribution: Array<{ market_id: string; bucket: number; min_notional_usdc: string; max_notional_usdc: string; fills: number }>;
  venue_totals: Array<{ venue: string; fills: number; notional_usdc: string }>;
  btc_liquidations_by_minute: Point[];
  btc_candles_1m: Candle[];
  market_candles_15m: Array<{ market_id: string; timestamp_utc: string; close: string }>;
  btc_orderbook_features_1m: Book[];
};
const nav = [
  ["Overview", "/", Activity],
  ["Explorer", "/explorer", ListFilter],
  ["Markets", "/markets", Activity],
  ["Venues", "/venues", Store],
  ["Cascades", "/cascades", Waves],
  ["Liquidity", "/liquidity", Layers3],
  ["Heatmap", "/heatmap", ChartNoAxesCombined],
  ["Research", "/research", BookOpen],
  ["Data", "/data", Database],
  ["Methodology", "/methodology", ShieldCheck],
] as const;
const dayTicks = [
  "00:00",
  "04:00",
  "08:00",
  "12:00",
  "16:00",
  "20:00",
  "24:00",
];
const datasets = [
  {
    name: "Liquidations",
    start: "2025-07-28",
    end: "2026-11-17",
    coverage: "Jul 28, 2025 — Nov 17, 2026",
    note: "Fill level · 7.86m records",
    tone: "red",
  },
  {
    name: "1 minute candles",
    start: "2025-11-18",
    end: "2026-11-17",
    coverage: "Nov 18, 2025 — Nov 17, 2026",
    note: "112.7m rows · all instrument classes in source",
    tone: "blue",
  },
  {
    name: "Perpetual order books",
    start: "2025-12-15",
    end: "2026-11-17",
    coverage: "Dec 15, 2025 — Nov 17, 2026",
    note: "1m snapshots · top 20 levels per side",
    tone: "teal",
  },
];
const number = (n: number) =>
  new Intl.NumberFormat("en-US", { maximumFractionDigits: 0 }).format(n);
const usd = (value: string | number) =>
  new Intl.NumberFormat("en-US", {
    style: "currency",
    currency: "USD",
    notation: "compact",
    maximumFractionDigits: 2,
  }).format(Number(value));
export default function Home() {
  const [drawer, setDrawer] = useState(false);
  const [theme, setTheme] = useState(false);
  const [data, setData] = useState<Overview | null>(null);
  const [venueFilter, setVenueFilter] = useState("all");
  const [marketFilter, setMarketFilter] = useState("all");
  const [globalSearch, setGlobalSearch] = useState("");
  const [dateFrom, setDateFrom] = useState("");
  const [dateTo, setDateTo] = useState("");
  useEffect(() => {
    const sync = () => {
      const params = new URLSearchParams(window.location.search);
      setVenueFilter(params.get("venue") ?? "all");
      setMarketFilter(params.get("market") ?? "all");
      setGlobalSearch(params.get("q") ?? "");
      setDateFrom(params.get("from") ?? "");
      setDateTo(params.get("to") ?? "");
      setTheme(document.documentElement.classList.contains("light"));
    };
    const onTheme = (event: Event) => setTheme(Boolean((event as CustomEvent<boolean>).detail));
    sync();
    window.addEventListener("reservoir-params", sync);
    window.addEventListener("reservoir-theme", onTheme);
    return () => {
      window.removeEventListener("reservoir-params", sync);
      window.removeEventListener("reservoir-theme", onTheme);
    };
  }, []);
  useEffect(() => {
    const controller = new AbortController();
    fetch("/api/v1/overview", { signal: controller.signal })
      .then((r) => (r.ok ? r.json() : Promise.reject()))
      .then((d) => {
        if (d?.summary) setData(d as Overview);
      })
      .catch(() => {});
    return () => controller.abort();
  }, []);
  const selectedDate = data
    ? new Date(`${data.date_utc}T00:00:00Z`).toLocaleDateString("en-US", {
        month: "short",
        day: "2-digit",
        year: "numeric",
        timeZone: "UTC",
      })
    : null;
  const sample = data !== null;
  const dateInLoadedSample = !data || (!dateFrom || data.date_utc >= dateFrom) && (!dateTo || data.date_utc <= dateTo);
  const filteredMarkets = (data?.markets ?? []).filter((market) =>
    dateInLoadedSample &&
    (venueFilter === "all" || market.venue === venueFilter) &&
    (marketFilter === "all" || market.market_id === marketFilter) &&
    (!globalSearch.trim() || `${market.coin} ${market.market_id} ${market.venue}`.toLowerCase().includes(globalSearch.trim().toLowerCase())),
  );
  const filteredIds = new Set(filteredMarkets.map((market) => market.market_id));
  const filteredNotional = filteredMarkets.reduce((sum, market) => sum + Number(market.notional_usdc), 0);
  const filteredFills = filteredMarkets.reduce((sum, market) => sum + market.fills, 0);
  const filteredVenues = new Set(filteredMarkets.map((market) => market.venue)).size;
  const cascadeEvents = data ? detectFilteredCascades(data, filteredIds) : [];
  const largestEpisode = cascadeEvents.reduce<EventEpisode | null>((largest, event) => !largest || event.total_notional > largest.total_notional ? event : largest, null);
  const referenceDepthAvailable = (marketFilter === "all" || marketFilter === "hyperliquid|perp|BTC") && (venueFilter === "all" || venueFilter === "hyperliquid");
  const filteredVenueTotals = filteredMarkets.reduce((totals, market) => {
    const total = totals.get(market.venue) ?? { venue: market.venue, fills: 0, notional_usdc: 0 };
    total.fills += market.fills;
    total.notional_usdc += Number(market.notional_usdc);
    totals.set(market.venue, total);
    return totals;
  }, new Map<string, { venue: string; fills: number; notional_usdc: number }>());
  const updateQuery = (changes: Record<string, string | null>) => {
    const url = new URL(window.location.href);
    for (const [key, value] of Object.entries(changes)) {
      if (value) url.searchParams.set(key, value);
      else url.searchParams.delete(key);
    }
    window.history.replaceState(null, "", `${url.pathname}${url.search}${url.hash}`);
    window.dispatchEvent(new Event("reservoir-params"));
  };
  const toggleTheme = () => setTheme((current) => {
    const next = !current;
    document.documentElement.classList.toggle("light", next);
    document.documentElement.classList.toggle("dark", !next);
    localStorage.setItem("reservoir-theme", next ? "light" : "dark");
    window.dispatchEvent(new CustomEvent("reservoir-theme", { detail: next }));
    return next;
  });
  const books = data?.btc_orderbook_features_1m ?? [];
  const avgDepth = books.length
    ? books.reduce(
        (a, b) =>
          a + Number(b.bid_depth_top20_usdc) + Number(b.ask_depth_top20_usdc),
        0,
      ) / books.length
    : 0;
  const avgSpread = books.length
    ? books.reduce(
        (a, b) =>
          a +
          ((Number(b.best_ask) - Number(b.best_bid)) /
            ((Number(b.best_ask) + Number(b.best_bid)) / 2)) *
            10000,
        0,
      ) / books.length
    : 0;
  return (
    <main className={theme ? "app light" : "app"}>
      <aside className={drawer ? "sidebar open" : "sidebar"}>
        <div className="brand">
          <span className="brandmark">
            <Waves size={18} />
          </span>
          <div>
            <b>RESERVOIR</b>
            <small>MARKET INTELLIGENCE</small>
          </div>
          <button
            className="closeNav"
            onClick={() => setDrawer(false)}
            aria-label="Close navigation"
          >
            <X size={16} />
          </button>
        </div>
        <div className="workspace">
          <span className="venueIcon">H</span>
          <span>
            <b>Hyperliquid</b>
            <small>Historical research</small>
          </span>
          <ChevronDown size={14} />
        </div>
        <div className="navLabel">WORKSPACE</div>
        <nav>
          {nav.map(([label, href, Icon]) => (
            <a
              key={label}
              href={href}
              className="navItem"
              onClick={() => setDrawer(false)}
            >
              <Icon size={16} />
              <span>{label}</span>
            </a>
          ))}
        </nav>
        <div className="sidebarBottom">
          <div className="dataTag">
            <span className="tagIcon">
              <Database size={15} />
            </span>
            <span>
              <b>{sample ? "Sample data loaded" : "Local dataset"}</b>
              <small>
                {sample ? `${selectedDate} · UTC` : "Not configured"}
              </small>
            </span>
            <span className={sample ? "statusDot ready" : "statusDot"} />
          </div>
          <a className="navItem muted" href="#methodology">
            <ShieldCheck size={16} />
            <span>Methodology</span>
          </a>
          <button className="navItem muted" onClick={toggleTheme}>
            <Settings2 size={16} />
            <span>{theme ? "Dark appearance" : "Appearance"}</span>
          </button>
          <div className="user">
            <span className="avatar">R</span>
            <span>
              <b>Research workspace</b>
              <small>Local session</small>
            </span>
            <ChevronDown size={14} />
          </div>
        </div>
      </aside>
      <div className="mainColumn">
        <header className="topbar">
          <button
            className="mobileMenu iconButton"
            onClick={() => setDrawer(true)}
            aria-label="Open navigation"
          >
            <Menu size={18} />
          </button>
          <div className="breadcrumb">
            <span>Research</span>
            <span className="slash">/</span>
            <b>Overview</b>
          </div>
          <div className="topActions">
            <button
              className="iconButton"
              onClick={toggleTheme}
              title="Toggle appearance"
            >
              <Settings2 size={17} />
            </button>
            <button
              className="exportButton"
              onClick={() =>
                document
                  .getElementById("coverage")
                  ?.scrollIntoView({ behavior: "smooth" })
              }
            >
              <Database size={15} /> Source data
            </button>
          </div>
        </header>
        <div className="content" id="overview">
          <div className="pageHead">
            <div>
              <div className="eyebrow">
                <span className="eyebrowLine" /> HISTORICAL MICROSTRUCTURE
              </div>
              <h1>Liquidation intelligence</h1>
              <p className="subhead">
                Investigate forced flows, price response and observed market
                depth across Hyperliquid venues.
              </p>
            </div>
            <div className="headMeta">
              <span
                className={sample ? "datasetBadge readyBadge" : "datasetBadge"}
              >
                <span className="amberDot" />
                {sample
                  ? "LOCAL SAMPLE · " + data.date_utc
                  : "DATASET NOT CONNECTED"}
              </span>
              <span className="asof">
                {sample
                  ? "Pinned source revision " + data.source_revision.slice(0, 8)
                  : "Local analysis environment"}
              </span>
            </div>
          </div>
          <div className="filterbar">
            <div className="filterLeft">
              <div className="calendarChip">
                <span className="miniLabel">SAMPLE WINDOW · UTC</span>
                <b>{sample ? selectedDate : "No local sample loaded"}</b>
              </div>
              <label className="overviewFilter">Venue
                <select value={venueFilter} onChange={(event) => { setVenueFilter(event.target.value); setMarketFilter("all"); updateQuery({ venue: event.target.value === "all" ? null : event.target.value, market: null }); }}>
                  <option value="all">All venues</option>
                  {(data?.venue_totals ?? []).map((venue) => <option key={venue.venue} value={venue.venue}>{venue.venue}</option>)}
                </select>
              </label>
              <label className="overviewFilter">Market
                <select value={marketFilter} onChange={(event) => { setMarketFilter(event.target.value); updateQuery({ market: event.target.value === "all" ? null : event.target.value }); }}>
                  <option value="all">All markets</option>
                  {filteredMarkets.map((market) => <option key={market.market_id} value={market.market_id}>{market.coin} · {market.venue}</option>)}
                </select>
              </label>
            </div>
            <Link className="textButton" href="/data">
              Coverage details <span>→</span>
            </Link>
          </div>
          <section className="metricGrid">
            <Metric
              title="LIQUIDATION NOTIONAL"
              value={data ? usd(filteredNotional) : "—"}
              unit={data ? "USDC" : "USD"}
              detail={
                data
                  ? "Absolute executed fill notional · filtered sample day"
                  : "Requires local liquidation data"
              }
              icon={<ArrowDownRight size={15} />}
              accent="red"
            />
            <Metric
              title="FORCED FILLS"
              value={data ? number(filteredFills) : "—"}
              unit="fills"
              detail={
                data
                  ? `${number(filteredMarkets.length)} markets · ${filteredVenues} venues`
                  : "No records loaded"
              }
              icon={<Activity size={15} />}
              accent="neutral"
            />
            <Metric
              title="LARGEST CASCADE CANDIDATE"
              value={largestEpisode ? usd(largestEpisode.total_notional) : "None"}
              unit="observed notional"
              detail={
                largestEpisode ? `Peak ${new Date(largestEpisode.peak_ms).toISOString().slice(11, 16)} UTC · ${cascadeEvents.length} candidates · current filters` : "No detected candidates under the current filters"
              }
              icon={<Waves size={15} />}
              accent="amber"
            />
            <Metric
              title="BTC TOP-20 DEPTH"
              value={data && referenceDepthAvailable ? usd(avgDepth) : "—"}
              unit={data ? "USDC" : "USD"}
              detail={
                data
                  ? referenceDepthAvailable ? `BTC reference · mean depth · ${avgSpread.toFixed(2)} bps spread` : "BTC reference is outside the selected market filter"
                  : "Books begin Dec 15, 2025"
              }
              icon={<Layers3 size={15} />}
              accent="teal"
            />
          </section>
          <div className="analysisGrid">
            <section className="panel timelinePanel" id="stress">
              <div className="panelHeader">
                <div>
                  <div className="sectionEyebrow">
                    MARKET STRESS / TIME SERIES
                  </div>
                  <h2>
                    {sample
                      ? "BTC perpetual · price & liquidations"
                      : "Liquidations & price response"}
                  </h2>
                </div>
                <div className="panelTools">
                  <span className="legendItem">
                    <i className="legendPrice" />
                    Price %
                  </span>
                  <span className="legendItem">
                    <i className="legendLong" />
                    Long liquidations
                  </span>
                  <span className="legendItem">
                    <i className="legendShort" />
                    Short liquidations
                  </span>
                  <FullscreenButton />
                </div>
              </div>
              {sample ? (
                <LightweightStressChart data={data} marketIds={filteredIds} marketFilter={marketFilter} venueFilter={venueFilter} episodes={cascadeEvents} />
              ) : (
                <div className="emptyChart">
                  <div className="chartGridlines">
                    <i />
                    <i />
                    <i />
                    <i />
                    <i />
                  </div>
                  <div className="emptyCenter">
                    <div className="chartGlyph">
                      <Activity size={22} />
                    </div>
                    <b>Connect historical data to begin</b>
                    <span>
                      This view needs liquidation fills and 1m candles for your
                      selected window.
                    </span>
                    <button
                      onClick={() =>
                        document
                          .getElementById("coverage")
                          ?.scrollIntoView({ behavior: "smooth" })
                      }
                    >
                      Configure a sample dataset <span>→</span>
                    </button>
                  </div>
                  <div className="axisY">
                    <span>+—%</span>
                    <span>0%</span>
                    <span>−—%</span>
                  </div>
                  <div className="axisX">
                    {dayTicks.map((tick, i) => (
                      <span key={`day-${i}`}>{tick}</span>
                    ))}
                  </div>
                </div>
              )}
              <div className="chartFoot">
                <span>
                  {sample
                    ? `BTC / Hyperliquid · 1m candles · ${data.date_utc} UTC`
                    : "Price: 1 minute candles · UTC"}
                </span>
                <span>
                  {sample
                    ? "Liquidation bars: BTC only · exact values in hover tooltips"
                    : "No observations loaded"}
                </span>
              </div>
            </section>
            <section className="panel eventsPanel" id="markets">
              <div className="panelHeader">
                <div>
                  <div className="sectionEyebrow">SELECTED UTC DAY</div>
                  <h2>
                    {sample
                      ? "Largest liquidation markets"
                      : "Largest stress windows"}
                  </h2>
                </div>
                <span className="textButton">
                  {sample ? data.date_utc : "No data"}
                </span>
              </div>
              {sample ? (
                <div className="marketRows">
                  {filteredMarkets.slice(0, 7).map((m, i) => (
                    <div className="marketRow" key={m.market_id}>
                      <span className="marketRank">
                        {String(i + 1).padStart(2, "0")}
                      </span>
                      <div className="marketTicker">
                        <b>{m.coin}</b>
                        <small>
                          {m.venue} · {m.transactions.toLocaleString()} tx
                        </small>
                      </div>
                      <div className="marketValue">
                        <b>{usd(m.notional_usdc)}</b>
                        <small>{number(m.fills)} fills</small>
                      </div>
                    </div>
                  ))}
                  <div className="marketSource">
                    Ranking by absolute executed fill notional · quotes in USDC
                  </div>
                </div>
              ) : (
                <div className="eventEmpty">
                  <div className="eventIcon">
                    <Activity size={16} />
                  </div>
                  <b>No episodes to rank</b>
                  <span>
                    Cascade detection requires processed fills and matched
                    coverage.
                  </span>
                  <div className="emptyRule" />
                  <div className="eventFoot">
                    <span>Threshold</span>
                    <b>Not configured</b>
                  </div>
                </div>
              )}
            </section>
          </div>
          {sample && (
            <section className="panel liquidityPanel" id="liquidity">
              <div className="panelHeader">
                <div>
                  <div className="sectionEyebrow">
                    OBSERVED ORDER BOOK · BTC / HYPERLIQUID
                  </div>
                  <h2>Minute sampled top-20 depth</h2>
                  <p>
                    Snapshot statistics for {data.date_utc} UTC · does not
                    reconstruct a continuous book
                  </p>
                </div>
                <span className="coverageState teal">
                  <i />
                  1,440 observed snapshots
                </span>
              </div>
              <div className="liquidityStats">
                <DepthStat
                  label="Mean best bid"
                  value={avg(
                    books.map((b) => Number(b.best_bid)),
                  ).toLocaleString("en-US", { maximumFractionDigits: 2 })}
                  unit="USDC"
                />
                <DepthStat
                  label="Mean best ask"
                  value={avg(
                    books.map((b) => Number(b.best_ask)),
                  ).toLocaleString("en-US", { maximumFractionDigits: 2 })}
                  unit="USDC"
                />
                <DepthStat
                  label="Mean spread"
                  value={`${avgSpread.toFixed(2)} bps`}
                  unit="top of book"
                />
                <DepthStat
                  label="Mean combined depth"
                  value={usd(avgDepth)}
                  unit="USDC · 20 levels / side"
                />
              </div>
            </section>
          )}
          {sample && (
            <section className="panel venuePanel" id="venues">
              <div className="panelHeader">
                <div>
                  <div className="sectionEyebrow">VENUE COMPARISON</div>
                  <h2>Liquidation flow by venue</h2>
                  <p>Separate venue identities · no ticker-only joins</p>
                </div>
              </div>
              <div className="venueRows">
                {[...filteredVenueTotals.values()].sort((a, b) => b.notional_usdc - a.notional_usdc).map((v) => (
                  <div className="venueRow" key={v.venue}>
                    <b>{v.venue}</b>
                    <div className="venueBar">
                      <i
                        style={{
                          width: `${Math.max(2, (Number(v.notional_usdc) / Math.max(1, ...[...filteredVenueTotals.values()].map((row) => row.notional_usdc))) * 100)}%`,
                        }}
                      />
                    </div>
                    <span>{number(v.fills)} fills</span>
                    <strong>{usd(v.notional_usdc)}</strong>
                  </div>
                ))}
              </div>
            </section>
          )}
          {sample && (
            <div className="overviewVisualGrid">
              <section className="panel overviewVisual" id="treemap">
                <div className="panelHeader"><div><div className="sectionEyebrow">MARKET SHARE</div><h2>Liquidation notional by market</h2><p>Area represents absolute executed fill notional · filtered sample day</p></div><FullscreenButton /></div>
                <MarketTreemap markets={filteredMarkets} />
                <details className="accessibleTableDetails"><summary>View market values as a table</summary><MarketDataTable rows={filteredMarkets} /></details>
              </section>
              <section className="panel overviewVisual">
                <div className="panelHeader"><div><div className="sectionEyebrow">DAILY ACTIVITY</div><h2>{new Date(`${data.date_utc.slice(0, 7)}-01T00:00:00Z`).toLocaleDateString("en-US", { month: "long", year: "numeric", timeZone: "UTC" })} calendar</h2><p>Liquidation activity in the published monthly source file</p></div><FullscreenButton /></div>
                <ActivityCalendar month={data.date_utc.slice(0, 7)} days={aggregateDays(data.daily_liquidation_activity.filter((row) => filteredIds.has(row.market_id)))} />
              </section>
              <section className="panel overviewVisual">
                <div className="panelHeader"><div><div className="sectionEyebrow">POSITION COMPOSITION</div><h2>Long and short closures</h2><p>Counts and notional for selected markets</p></div><FullscreenButton /></div>
                <SideComposition markets={filteredMarkets} />
              </section>
              <section className="panel overviewVisual">
                <div className="panelHeader"><div><div className="sectionEyebrow">FILL SIZE</div><h2>Liquidation size distribution</h2><p>Within-market deciles, filtered by selection</p></div><FullscreenButton /></div>
                <SizeDistribution rows={data.liquidation_size_distribution.filter((row) => filteredIds.has(row.market_id))} />
              </section>
              <section className="panel overviewVisual largestPanel">
                <div className="panelHeader"><div><div className="sectionEyebrow">LARGEST OBSERVATIONS</div><h2>Largest recorded fills</h2><p>Ranked by absolute execution price × size · UTC</p></div></div>
                <div className="largestFillRows">{data.largest_fills.filter((fill) => venueFilter === "all" || fill.venue === venueFilter).filter((fill) => marketFilter === "all" || `${fill.venue}|${fill.asset_class}|${fill.coin}` === marketFilter).slice(0, 8).map((fill, index) => (
                  <div className="largestFillRow" key={`${fill.timestamp_utc}-${fill.venue}-${index}`}><span>{String(index + 1).padStart(2, "0")}</span><b>{fill.coin}<small>{fill.venue} · {fill.position_side ?? "side unavailable"} · {fill.timestamp_utc.slice(11, 16)}</small></b><em>{usd(fill.notional_usdc)}</em></div>
                ))}</div>
              </section>
            </div>
          )}
          <section className="panel coveragePanel" id="coverage">
            <div className="panelHeader coverageHeader">
              <div>
                <div className="sectionEyebrow">SOURCE AVAILABILITY</div>
                <h2>Coverage observatory</h2>
                <p>
                  Hydromancer Reservoir archive · published snapshot through 17
                  Nov 2026
                </p>
              </div>
              <a
                className="sourceLink"
                href="https://huggingface.co/datasets/Hydromancer/hyperliquid-reservoir"
                target="_blank"
                rel="noreferrer"
              >
                Inspect source <span>↗</span>
              </a>
            </div>
            <div className="coverageRows">
              {datasets.map((d, i) => (
                <div className="coverageRow" key={d.name}>
                  <span className="dataIndex">0{i + 1}</span>
                  <div className="dataName">
                    <b>{d.name}</b>
                    <small>{d.note}</small>
                  </div>
                  <div className="coverageTrack">
                    <div
                      className={`trackLine ${d.tone}`}
                      style={coverageStyle(d.start, d.end)}
                    />
                    <div className="trackLabels">
                      <span>{d.coverage.split(" — ")[0]}</span>
                      <span>{d.coverage.split(" — ")[1]}</span>
                    </div>
                  </div>
                  <span
                    className={`coverageState ${sample && i < 3 ? "loaded" : d.tone}`}
                  >
                    <i />
                    {sample
                      ? i === 0
                        ? "Monthly file loaded"
                        : `Sample day loaded`
                      : "Available at source"}
                  </span>
                </div>
              ))}
            </div>
            <div className="coverageNote">
              <ShieldCheck size={15} />
              <span>
                {sample
                  ? `Sample processed for ${data.date_utc} UTC · ${number(data.summary.fills)} liquidation fills; prices and books overlap that day. Other periods are not locally available.`
                  : "Source coverage differs by dataset. Missing intervals remain unknown; source availability does not imply local records are loaded."}
              </span>
            </div>
          </section>
          <section className="methodNote" id="methodology">
            <b>Interpretation notes</b>
            <span>
              Executed fill notional is price × size in quote units; it is not
              trader losses or realized PnL. Position side is read from
              documented `direction` semantics. Book observations are one-minute
              samples. No causal or execution claims are inferred.
            </span>
          </section>
          <footer className="footer">
            <span>
              Hydromancer Reservoir data · CC BY 4.0 attribution required
            </span>
            <span>
              Observed snapshots ≠ continuous order book{" "}
              <span className="footerSep">·</span> All times UTC
            </span>
          </footer>
        </div>
      </div>
    </main>
  );
}
function Metric({
  title,
  value,
  unit,
  detail,
  icon,
  accent,
}: {
  title: string;
  value: string;
  unit: string;
  detail: string;
  icon: React.ReactNode;
  accent: string;
}) {
  return (
    <div className="metric">
      <div className="metricTop">
        <span>{title}</span>
        <i className={`metricIcon ${accent}`}>{icon}</i>
      </div>
      <div className="metricValue">
        {value}
        <small>{unit}</small>
      </div>
      <div className="metricDetail">{detail}</div>
    </div>
  );
}
function DepthStat({
  label,
  value,
  unit,
}: {
  label: string;
  value: string;
  unit: string;
}) {
  return (
    <div className="depthStat">
      <span>{label}</span>
      <b>{value}</b>
      <small>{unit}</small>
    </div>
  );
}
function avg(values: number[]) {
  return values.length ? values.reduce((a, b) => a + b, 0) / values.length : 0;
}
function detectFilteredCascades(data: Overview, marketIds: Set<string>): EventEpisode[] {
  const dayStart = Date.parse(`${data.date_utc}T00:00:00Z`);
  const minutes = Array.from({ length: 1440 }, () => 0);
  for (const row of data.market_liquidations_by_minute) {
    if (!marketIds.has(row.market_id)) continue;
    const index = Math.floor((Date.parse(row.timestamp_utc) - dayStart) / 60000);
    if (index >= 0 && index < minutes.length) minutes[index] += Number(row.long_notional_usdc ?? 0) + Number(row.short_notional_usdc ?? 0) + Number(row.unknown_notional_usdc ?? 0);
  }
  const active: number[] = [];
  const quantile = (values: number[], probability: number) => values[Math.round((values.length - 1) * probability)] ?? 0;
  for (let index = 20; index < minutes.length; index += 1) {
    const history = minutes.slice(Math.max(0, index - 60), index).sort((a, b) => a - b);
    const median = quantile(history, 0.5);
    const deviations = history.map((value) => Math.abs(value - median)).sort((a, b) => a - b);
    const threshold = Math.max(median + 6 * 1.4826 * quantile(deviations, 0.5), 100_000);
    if (minutes[index] > threshold) active.push(index);
  }
  const groups: number[][] = [];
  for (const minute of active) {
    const current = groups.at(-1);
    if (!current || minute - current.at(-1)! > 3) groups.push([minute]);
    else current.push(minute);
  }
  return groups.filter((group) => group.length >= 3).map((group) => {
    const peakMinute = group.reduce((peak, minute) => minutes[minute] > minutes[peak] ? minute : peak, group[0]);
    return { start_ms: dayStart + group[0] * 60_000, end_ms: dayStart + (group.at(-1)! + 1) * 60_000, peak_ms: dayStart + peakMinute * 60_000, total_notional: group.reduce((sum, minute) => sum + minutes[minute], 0) };
  });
}
function LightweightStressChart({ data, marketIds, marketFilter, venueFilter, episodes }: { data: Overview; marketIds: Set<string>; marketFilter: string; venueFilter: string; episodes: EventEpisode[] }) {
  const host = useRef<HTMLDivElement>(null);
  const [startMinute, setStartMinute] = useState(0);
  const [endMinute, setEndMinute] = useState(1439);
  const selectedIds = [...marketIds].sort().join(",");
  const priceMarketId = marketFilter !== "all" ? marketFilter : venueFilter === "all" || venueFilter === "hyperliquid" ? "hyperliquid|perp|BTC" : null;
  useEffect(() => {
    const element = host.current;
    if (!element) return;
    const chart = createChart(element, {
      width: element.clientWidth, height: 286,
      layout: { background: { color: "transparent" }, textColor: "#8b98a9", fontFamily: "Inter, system-ui, sans-serif" },
      grid: { vertLines: { color: "rgba(80, 95, 112, .14)" }, horzLines: { color: "rgba(80, 95, 112, .24)" } },
      rightPriceScale: { borderColor: "#303b49", scaleMargins: { top: 0.12, bottom: 0.24 } },
      leftPriceScale: { visible: false, scaleMargins: { top: 0.68, bottom: 0.04 } },
      timeScale: { borderColor: "#303b49", timeVisible: true, secondsVisible: false, rightOffset: 2 },
      crosshair: { vertLine: { color: "#75859a", labelBackgroundColor: "#253040" }, horzLine: { color: "#75859a", labelBackgroundColor: "#253040" } },
    });
    const price = chart.addSeries(LineSeries, { color: "#a7c7ff", lineWidth: 2, priceScaleId: "right", title: "BTC return (%)", lastValueVisible: false, priceLineVisible: false });
    const long = chart.addSeries(HistogramSeries, { color: "rgba(255, 98, 109, .78)", priceScaleId: "left", title: "Long positions closed", lastValueVisible: false, priceLineVisible: false, base: 0 });
    const short = chart.addSeries(HistogramSeries, { color: "rgba(53, 213, 178, .78)", priceScaleId: "left", title: "Short positions closed", lastValueVisible: false, priceLineVisible: false, base: 0 });
    const tooltip = document.createElement("div");
    tooltip.className = "chartCrosshairTooltip";
    tooltip.hidden = true;
    element.parentElement?.append(tooltip);
    const showTooltip = (event: Parameters<typeof chart.subscribeCrosshairMove>[0] extends (arg: infer T) => unknown ? T : never) => {
      if (!event.point || !event.time) { tooltip.hidden = true; return; }
      const timestamp = new Date(Number(event.time) * 1000).toISOString().replace("T", " ").slice(0, 19) + " UTC";
      const priceValue = event.seriesData.get(price) as { value?: number } | undefined;
      const longValue = event.seriesData.get(long) as { value?: number } | undefined;
      const shortValue = event.seriesData.get(short) as { value?: number } | undefined;
      const exactNotional = (value: number) => `${new Intl.NumberFormat("en-US", { maximumFractionDigits: 2 }).format(value)} USDC`;
      tooltip.textContent = `${timestamp}\nPrice return: ${priceValue?.value === undefined ? "No candle observed" : `${priceValue.value.toFixed(3)}%`}\nLong closures: ${longValue?.value === undefined ? "No liquidation observation" : exactNotional(longValue.value)}\nShort closures: ${shortValue?.value === undefined ? "No liquidation observation" : exactNotional(Math.abs(shortValue.value))}\nObservation status: local sample`;
      tooltip.hidden = false;
    };
    chart.subscribeCrosshairMove(showTooltip);
    const selectedPrices = priceMarketId === "hyperliquid|perp|BTC" ? data.btc_candles_1m : priceMarketId ? data.market_candles_15m.filter((candle) => candle.market_id === priceMarketId) : [];
    const firstClose = Number(selectedPrices[0]?.close ?? 0);
    price.setData(selectedPrices.map((candle) => ({ time: Math.floor(Date.parse(candle.timestamp_utc) / 1000) as UTCTimestamp, value: firstClose ? (Number(candle.close) / firstClose - 1) * 100 : 0 })));
    const selected = new Set(selectedIds.split(",").filter(Boolean));
    const minuteMap = new Map<string, { long: number; short: number }>();
    for (const row of data.market_liquidations_by_minute) {
      if (!selected.has(row.market_id)) continue;
      const minute = Math.floor(Date.parse(row.timestamp_utc) / 60000) * 60000;
      const bucket = minuteMap.get(String(minute)) ?? { long: 0, short: 0 };
      bucket.long += Number(row.long_notional_usdc ?? 0);
      bucket.short += Number(row.short_notional_usdc ?? 0);
      minuteMap.set(String(minute), bucket);
    }
    long.setData([...minuteMap.entries()].map(([minute, value]) => ({ time: Math.floor(Number(minute) / 1000) as UTCTimestamp, value: value.long })));
    short.setData([...minuteMap.entries()].map(([minute, value]) => ({ time: Math.floor(Number(minute) / 1000) as UTCTimestamp, value: -value.short })));
    const markers = episodes.flatMap((episode) => [
      { time: Math.floor(episode.start_ms / 1000) as UTCTimestamp, position: "belowBar" as const, color: "#c39232", shape: "arrowUp" as const, text: "Start" },
      { time: Math.floor(episode.peak_ms / 1000) as UTCTimestamp, position: "aboveBar" as const, color: "#f5b942", shape: "circle" as const, text: "Cascade peak" },
      { time: Math.floor((episode.end_ms - 60_000) / 1000) as UTCTimestamp, position: "belowBar" as const, color: "#c39232", shape: "arrowDown" as const, text: "End" },
    ]).sort((a, b) => Number(a.time) - Number(b.time));
    if (markers.length) createSeriesMarkers(long, markers);
    const dayStart = Date.parse(`${data.date_utc}T00:00:00Z`);
    const from = Math.floor((dayStart + startMinute * 60000) / 1000) as UTCTimestamp;
    const to = Math.floor((dayStart + endMinute * 60000) / 1000) as UTCTimestamp;
    chart.timeScale().setVisibleRange({ from, to });
    const resize = new ResizeObserver(() => chart.applyOptions({ width: element.clientWidth, height: element.clientHeight }));
    resize.observe(element);
    return () => { resize.disconnect(); chart.unsubscribeCrosshairMove(showTooltip); tooltip.remove(); chart.remove(); };
  }, [data, selectedIds, priceMarketId, episodes, startMinute, endMinute]);
  const label = (minute: number) => `${String(Math.floor(minute / 60)).padStart(2, "0")}:${String(minute % 60).padStart(2, "0")}`;
  return <div className="lightweightChartWrap"><div className="chartRange"><label>From <input aria-label="Chart range start" type="range" min="0" max="1425" step="15" value={startMinute} onChange={(event) => setStartMinute(Math.min(Number(event.target.value), endMinute - 15))} /><b>{label(startMinute)}</b></label><label>To <input aria-label="Chart range end" type="range" min="15" max="1439" step="15" value={endMinute} onChange={(event) => setEndMinute(Math.max(Number(event.target.value), startMinute + 15))} /><b>{label(endMinute)}</b></label></div><div className="chartLegend"><span><i className="legendPrice" /> {priceMarketId ? `${priceMarketId.split("|").at(-1)} return` : "Price unavailable for this venue"}</span><span><i className="legendLong" /> Long closures</span><span><i className="legendShort" /> Short closures</span><span><i className="legendCascade" /> Cascade candidate</span></div><div className="chartCanvas" ref={host} role="img" aria-label={`Filtered liquidation activity and market price chart for ${data.date_utc} UTC`} /><p className="chartFootNote">Price is normalized to the first observed close for the selected market when available. Liquidation bars and cascade markers follow the selected filters. Other market prices use fifteen-minute candles; BTC uses one-minute candles. All times UTC.</p></div>;
}

function aggregateDays(rows: Overview["daily_liquidation_activity"]) {
  const byDay = new Map<string, { date_utc: string; fills: number; notional_usdc: number }>();
  for (const row of rows) {
    const day = byDay.get(row.date_utc) ?? { date_utc: row.date_utc, fills: 0, notional_usdc: 0 };
    day.fills += row.fills;
    day.notional_usdc += Number(row.notional_usdc);
    byDay.set(row.date_utc, day);
  }
  return [...byDay.values()];
}
function MarketTreemap({ markets }: { markets: Overview["markets"] }) {
  type Datum = { market?: Overview["markets"][number]; value?: number; children?: Datum[] };
  const root = treemap<Datum>().tile(treemapSquarify).size([720, 260]).paddingInner(3)(
    hierarchy<Datum>({ children: markets.map((market) => ({ market, value: Number(market.notional_usdc) })) })
      .sum((node) => node.value ?? 0)
      .sort((a, b) => (b.value ?? 0) - (a.value ?? 0)),
  );
  const leaves = root.leaves();
  if (!leaves.length) return <p className="chartEmpty">No markets match these filters.</p>;
  return <svg className="marketTreemap" viewBox="0 0 720 260" role="img" aria-label="Market liquidation notional treemap">{leaves.map((leaf, i) => {
    const market = leaf.data.market!;
    const width = (leaf.x1 ?? 0) - (leaf.x0 ?? 0), height = (leaf.y1 ?? 0) - (leaf.y0 ?? 0);
    return <g key={market.market_id}><rect x={leaf.x0} y={leaf.y0} width={width} height={height} rx="5" className={`treemapTile tile${i % 5}`}><title>{market.coin} · {market.venue} · {usd(market.notional_usdc)} · {number(market.fills)} fills</title></rect>{width > 58 && height > 34 && <text x={(leaf.x0 ?? 0) + 9} y={(leaf.y0 ?? 0) + 20}>{market.coin}</text>}{width > 82 && height > 52 && <text className="treemapValue" x={(leaf.x0 ?? 0) + 9} y={(leaf.y0 ?? 0) + 39}>{usd(market.notional_usdc)}</text>}</g>;
  })}</svg>;
}
function ActivityCalendar({ month, days }: { month: string; days: Array<{ date_utc: string; fills: number; notional_usdc: number }> }) {
  const daily = new Map(days.map((day) => [day.date_utc, day]));
  const maximum = Math.max(1, ...days.map((day) => day.notional_usdc));
  const [year, monthNumber] = month.split("-").map(Number);
  const count = new Date(Date.UTC(year, monthNumber, 0)).getUTCDate();
  const offset = (new Date(Date.UTC(year, monthNumber - 1, 1)).getUTCDay() + 6) % 7;
  const cells = Array.from({ length: offset + count }, (_, index) => {
    const dayNumber = index - offset + 1;
    const date = dayNumber > 0 ? `${month}-${String(dayNumber).padStart(2, "0")}` : "";
    return { date, day: date ? daily.get(date) : undefined };
  });
  return <div className="activityCalendar"><div className="calendarWeekdays">{["M", "T", "W", "T", "F", "S", "S"].map((label, i) => <span key={`${label}-${i}`}>{label}</span>)}</div><div className="calendarCells">{cells.map(({ date, day }, i) => <div key={date || `blank-${i}`} className={date ? "calendarCell" : "calendarCell calendarBlank"} style={day ? { opacity: 0.25 + 0.75 * day.notional_usdc / maximum } : undefined} title={!date ? undefined : day ? `${date} · ${number(day.fills)} fills · ${usd(day.notional_usdc)}` : `${date} · no liquidation rows in the monthly source file`}>{date ? Number(date.slice(-2)) : ""}</div>)}</div><p>Blank activity means the monthly liquidation file has no rows for that date. This describes liquidation events, not general trading activity.</p></div>;
}
function SideComposition({ markets }: { markets: Overview["markets"] }) {
  const longs = markets.reduce((sum, market) => sum + Number(market.long_notional_usdc ?? 0), 0);
  const shorts = markets.reduce((sum, market) => sum + Number(market.short_notional_usdc ?? 0), 0);
  const fillsLong = markets.reduce((sum, market) => sum + market.long_fills, 0);
  const fillsShort = markets.reduce((sum, market) => sum + market.short_fills, 0);
  const total = longs + shorts;
  return <div className="sideComposition"><div className="compositionBar"><i style={{ width: `${total ? longs / total * 100 : 0}%` }} /><i style={{ width: `${total ? shorts / total * 100 : 0}%` }} /></div><div className="compositionLegend"><span><i className="longDot" />Long positions closed <b>{usd(longs)}</b><small>{number(fillsLong)} fills</small></span><span><i className="shortDot" />Short positions closed <b>{usd(shorts)}</b><small>{number(fillsShort)} fills</small></span></div><p className="compositionNote">Unknown position-side fills are excluded from this split.</p></div>;
}
function SizeDistribution({ rows }: { rows: Overview["liquidation_size_distribution"] }) {
  const buckets = Array.from({ length: 10 }, (_, index) => rows.filter((row) => row.bucket === index + 1).reduce((sum, row) => sum + row.fills, 0));
  const max = Math.max(1, ...buckets);
  return buckets.some(Boolean) ? <div className="sizeDistribution">{buckets.map((fills, i) => <div key={i} title={`Within-market size decile ${i + 1}: ${number(fills)} fills`}><i style={{ height: `${Math.max(2, fills / max * 100)}%` }} /><span>D{i + 1}</span></div>)}</div> : <p className="chartEmpty">No fill sizes match these filters.</p>;
}
function coverageStyle(start: string, end: string): React.CSSProperties {
  const min = Date.parse("2025-07-28T00:00:00Z"),
    max = Date.parse("2026-11-17T00:00:00Z");
  const left = ((Date.parse(`${start}T00:00:00Z`) - min) / (max - min)) * 100;
  const right = ((Date.parse(`${end}T00:00:00Z`) - min) / (max - min)) * 100;
  return { left: `${left}%`, width: `${right - left}%` };
}
