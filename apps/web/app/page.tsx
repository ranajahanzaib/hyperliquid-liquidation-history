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
import { useEffect, useState } from "react";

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
  venue_totals: Array<{ venue: string; fills: number; notional_usdc: string }>;
  btc_liquidations_by_minute: Point[];
  btc_candles_1m: Candle[];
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
const fullUsd = (value: string | number) =>
  new Intl.NumberFormat("en-US", {
    style: "currency",
    currency: "USD",
    maximumFractionDigits: 2,
  }).format(Number(value));

export default function Home() {
  const [drawer, setDrawer] = useState(false);
  const [theme, setTheme] = useState(false);
  const [data, setData] = useState<Overview | null>(null);
  const [cascadeCount, setCascadeCount] = useState<number | null>(null);
  useEffect(() => {
    const controller = new AbortController();
    fetch("/api/v1/overview", { signal: controller.signal })
      .then((r) => (r.ok ? r.json() : Promise.reject()))
      .then((d) => {
        if (d?.summary) setData(d as Overview);
      })
      .catch(() => {});
    fetch("/api/v1/cascades", { signal: controller.signal })
      .then((r) => (r.ok ? r.json() : Promise.reject()))
      .then((c) => {
        if (Array.isArray(c?.episodes)) setCascadeCount(c.episodes.length);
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
          <button className="navItem muted" onClick={() => setTheme(!theme)}>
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
              onClick={() => setTheme(!theme)}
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
            </div>
            <Link className="textButton" href="/data">
              Coverage details <span>→</span>
            </Link>
          </div>
          <section className="metricGrid">
            <Metric
              title="LIQUIDATION NOTIONAL"
              value={data ? usd(data.summary.executed_fill_notional_usdc) : "—"}
              unit={data ? "USDC" : "USD"}
              detail={
                data
                  ? "Absolute executed fill notional · selected UTC day"
                  : "Requires local liquidation data"
              }
              icon={<ArrowDownRight size={15} />}
              accent="red"
            />
            <Metric
              title="FORCED FILLS"
              value={data ? number(data.summary.fills) : "—"}
              unit="fills"
              detail={
                data
                  ? `${number(data.summary.markets)} markets · ${data.summary.venues} venues`
                  : "No records loaded"
              }
              icon={<Activity size={15} />}
              accent="neutral"
            />
            <Metric
              title="CASCADE EPISODES"
              value={cascadeCount === null ? "—" : number(cascadeCount)}
              unit="candidates"
              detail={
                cascadeCount === null
                  ? "Detector unavailable"
                  : "Observed clusters · open replay to inspect"
              }
              icon={<Waves size={15} />}
              accent="amber"
            />
            <Metric
              title="BTC TOP-20 DEPTH"
              value={data ? usd(avgDepth) : "—"}
              unit={data ? "USDC" : "USD"}
              detail={
                data
                  ? `Mean bid + ask depth · spread ${avgSpread.toFixed(2)} bps`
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
                </div>
              </div>
              {sample ? (
                <SampleChart data={data} />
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
                  {data.top_markets.slice(0, 7).map((m, i) => (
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
                {data.venue_totals.map((v) => (
                  <div className="venueRow" key={v.venue}>
                    <b>{v.venue}</b>
                    <div className="venueBar">
                      <i
                        style={{
                          width: `${Math.max(2, (Number(v.notional_usdc) / Number(data.venue_totals[0].notional_usdc)) * 100)}%`,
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
function SampleChart({ data }: { data: Overview }) {
  const candles = data.btc_candles_1m;
  const first = Number(candles[0]?.close ?? 0);
  const returns = candles.map((c) =>
    first ? (Number(c.close) / first - 1) * 100 : 0,
  );
  const maxAbs = Math.max(0.1, ...returns.map(Math.abs));
  const y = (v: number) => 105 - (v / maxAbs) * 78;
  const path = candles
    .map(
      (c, i) =>
        `${i ? "L" : "M"} ${((i / Math.max(1, candles.length - 1)) * 1000).toFixed(2)} ${y(returns[i]).toFixed(2)}`,
    )
    .join(" ");
  const notionalMax = Math.max(
    1,
    ...data.btc_liquidations_by_minute.map(
      (p) =>
        Number(p.long_notional_usdc ?? 0) + Number(p.short_notional_usdc ?? 0),
    ),
  );
  return (
    <div className="realChart">
      <div className="chartGridlines">
        <i />
        <i />
        <i />
        <i />
        <i />
      </div>
      <div className="realAxisY">
        <span>+{maxAbs.toFixed(2)}%</span>
        <span>0%</span>
        <span>−{maxAbs.toFixed(2)}%</span>
      </div>
      <svg
        viewBox="0 0 1000 200"
        preserveAspectRatio="none"
        role="img"
        aria-label={`BTC one-minute candle returns and liquidation fills for ${data.date_utc} UTC`}
      >
        <g className="liquidationBars">
          {data.btc_liquidations_by_minute.map((p) => {
            const minute = Math.max(
              0,
              Math.min(
                1439,
                (Date.parse(p.timestamp_utc) -
                  Date.parse(`${data.date_utc}T00:00:00Z`)) /
                  60000,
              ),
            );
            const x = (minute / 1439) * 1000;
            const long = Number(p.long_notional_usdc ?? 0),
              short = Number(p.short_notional_usdc ?? 0),
              scale = 48 / notionalMax;
            return (
              <g key={p.timestamp_utc}>
                <rect
                  x={x}
                  y={190 - long * scale}
                  width=".62"
                  height={Math.max(0.3, long * scale)}
                  fill="#ff626d"
                >
                  <title>
                    {p.timestamp_utc} · long position closures · {fullUsd(long)}{" "}
                    · {p.long_fills ?? 0} fills
                  </title>
                </rect>
                <rect
                  x={x}
                  y={190 - long * scale - short * scale}
                  width=".62"
                  height={Math.max(0.3, short * scale)}
                  fill="#35d5b2"
                >
                  <title>
                    {p.timestamp_utc} · short position closures ·{" "}
                    {fullUsd(short)} · {p.short_fills ?? 0} fills
                  </title>
                </rect>
              </g>
            );
          })}
        </g>
        <path
          d={path}
          fill="none"
          stroke="#a7c7ff"
          strokeWidth="1.4"
          vectorEffect="non-scaling-stroke"
        >
          <title>BTC close normalized to the first observed close</title>
        </path>
        <line
          x1="0"
          y1="190"
          x2="1000"
          y2="190"
          stroke="#3a4653"
          strokeWidth=".7"
        />
      </svg>
      <div className="axisX">
        {["00:00", "04:00", "08:00", "12:00", "16:00", "20:00", "24:00"].map(
          (t) => (
            <span key={t}>{t}</span>
          ),
        )}
      </div>
      <div className="chartFootNote">
        Line: BTC close return since first candle · bars: BTC liquidation
        notional by position side · UTC
      </div>
    </div>
  );
}
function coverageStyle(start: string, end: string): React.CSSProperties {
  const min = Date.parse("2025-07-28T00:00:00Z"),
    max = Date.parse("2026-11-17T00:00:00Z");
  const left = ((Date.parse(`${start}T00:00:00Z`) - min) / (max - min)) * 100;
  const right = ((Date.parse(`${end}T00:00:00Z`) - min) / (max - min)) * 100;
  return { left: `${left}%`, width: `${right - left}%` };
}
