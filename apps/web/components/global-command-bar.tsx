"use client";

import { Command, CommandDialog, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList, CommandSeparator } from "@/components/ui/command";
import { useQuery } from "@tanstack/react-query";
import Link from "next/link";
import { usePathname, useRouter, useSearchParams } from "next/navigation";
import { useCallback, useEffect, useMemo, useState } from "react";
import { Activity, Database, Moon, Search, Sun } from "lucide-react";

type Overview = {
  date_utc: string;
  summary: { fills: number; markets: number; venues: number };
  markets: Array<{ market_id: string; coin: string; venue: string; fills: number; notional_usdc: string }>;
  venue_totals: Array<{ venue: string; fills: number }>;
};

const pages = [
  ["Overview", "/", "Historical liquidation overview"],
  ["Explorer", "/explorer", "Search liquidation records"],
  ["Markets", "/markets", "Market investigation directory"],
  ["Venues", "/venues", "Compare venue data"],
  ["Cascades", "/cascades", "Review cascade candidates"],
  ["Liquidity", "/liquidity", "Order book depth"],
  ["Heatmap", "/heatmap", "Historical activity"],
  ["Research", "/research", "Event studies"],
  ["Data coverage", "/data", "Coverage and provenance"],
] as const;

function setParams(changes: Record<string, string | null>) {
  const url = new URL(window.location.href);
  for (const [key, value] of Object.entries(changes)) {
    if (value) url.searchParams.set(key, value);
    else url.searchParams.delete(key);
  }
  window.history.replaceState(null, "", `${url.pathname}${url.search}${url.hash}`);
  window.dispatchEvent(new Event("reservoir-params"));
}

export default function GlobalCommandBar() {
  const params = useSearchParams();
  const pathname = usePathname();
  const router = useRouter();
  const { data } = useQuery<Overview>({
    queryKey: ["overview"],
    queryFn: async () => {
      const response = await fetch("/api/v1/overview");
      if (!response.ok) throw new Error("Overview data is unavailable");
      return response.json();
    },
    retry: false,
  });
  const [open, setOpen] = useState(false);
  const [light, setLight] = useState(false);
  const from = params.get("from") ?? data?.date_utc ?? "";
  const to = params.get("to") ?? data?.date_utc ?? "";
  const venue = params.get("venue") ?? "all";
  const market = params.get("market") ?? "all";
  const query = params.get("q") ?? "";
  const searchParams = useMemo(() => new URLSearchParams(params.toString()), [params]);

  useEffect(() => {
    const saved = localStorage.getItem("reservoir-theme");
    const isLight = saved ? saved === "light" : window.matchMedia("(prefers-color-scheme: light)").matches;
    document.documentElement.classList.toggle("light", isLight);
    document.documentElement.classList.toggle("dark", !isLight);
    window.dispatchEvent(new CustomEvent("reservoir-theme", { detail: isLight }));
  }, []);
  useEffect(() => {
    const onTheme = (event: Event) => setLight(Boolean((event as CustomEvent<boolean>).detail));
    window.addEventListener("reservoir-theme", onTheme);
    return () => window.removeEventListener("reservoir-theme", onTheme);
  }, []);
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setOpen((current) => !current);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const toggleTheme = useCallback(() => {
    setLight((current) => {
      const next = !current;
      document.documentElement.classList.toggle("light", next);
      document.documentElement.classList.toggle("dark", !next);
      localStorage.setItem("reservoir-theme", next ? "light" : "dark");
      window.dispatchEvent(new CustomEvent("reservoir-theme", { detail: next }));
      return next;
    });
  }, []);
  const visibleMarkets = (data?.markets ?? []).filter((item) => {
    const needle = query.trim().toLowerCase();
    return (!needle || `${item.coin} ${item.market_id} ${item.venue}`.toLowerCase().includes(needle)) &&
      (venue === "all" || item.venue === venue) && (market === "all" || item.market_id === market);
  });
  const localDateMatches = !data || (!from || data.date_utc >= from) && (!to || data.date_utc <= to);

  return <>
    <header className="globalCommandBar" aria-label="Global analysis controls">
      <div className="globalCommandBrand"><Activity size={15} /><span>ANALYSIS</span><code>{pathname === "/" ? "OVERVIEW" : pathname.split("/").filter(Boolean).join(" / ").toUpperCase()}</code></div>
      <div className="globalCommandControls">
        <label><span>Date from</span><input aria-label="Analysis date from" type="date" value={from} onChange={(event) => setParams({ from: event.target.value || null, ...(to && event.target.value > to ? { to: event.target.value } : {}) })} /></label>
        <label><span>Date to</span><input aria-label="Analysis date to" type="date" value={to} min={from || undefined} onChange={(event) => setParams({ to: event.target.value || null })} /></label>
        <label><span>Venue</span><select aria-label="Global venue filter" value={venue} onChange={(event) => setParams({ venue: event.target.value === "all" ? null : event.target.value, market: null })}><option value="all">All venues</option>{(data?.venue_totals ?? []).map((item) => <option key={item.venue} value={item.venue}>{item.venue}</option>)}</select></label>
        <label className="globalMarketControl"><span>Market</span><select aria-label="Global market filter" value={market} onChange={(event) => setParams({ market: event.target.value === "all" ? null : event.target.value })}><option value="all">All markets</option>{(data?.markets ?? []).filter((item) => venue === "all" || item.venue === venue).map((item) => <option key={item.market_id} value={item.market_id}>{item.coin} · {item.venue}</option>)}</select></label>
        <label className="globalSearchControl"><Search size={14} /><input aria-label="Global market search" placeholder="Search markets" value={query} onChange={(event) => setParams({ q: event.target.value || null })} /><button type="button" className="shortcutKey" onClick={() => setOpen(true)} aria-label="Open command palette"><kbd>⌘ K</kbd></button></label>
        <Link className="coverageIndicator" href="/data" title="Open source coverage and provenance"><i className={data ? "coverageOnline" : "coverageUnknown"} /><span>{data ? `${data.summary.markets} markets · sample` : "Coverage"}</span><Database size={13} /></Link>
        <button className="themeToggle" type="button" onClick={toggleTheme} aria-label={`Switch to ${light ? "dark" : "light"} theme`} title={`Switch to ${light ? "dark" : "light"} theme`}>{light ? <Moon size={15} /> : <Sun size={15} />}</button>
        <button className="resetFilters" type="button" onClick={() => setParams({ from: null, to: null, venue: null, market: null, q: null })}>Reset</button>
      </div>
    </header>
    {data && !localDateMatches && <div className="globalRangeNotice" role="status">No locally loaded overview observations fall within {from || "any start date"} to {to || "any end date"}. The available sample is {data.date_utc} UTC.</div>}
    <CommandDialog open={open} onOpenChange={setOpen} title="Search Reservoir" description="Navigate to a workspace or find a market.">
      <Command>
        <CommandInput placeholder="Search pages and markets…" />
        <CommandList>
          <CommandEmpty>No pages or markets found.</CommandEmpty>
          <CommandGroup heading="Workspaces">{pages.map(([label, href, detail]) => <CommandItem key={href} value={`${label} ${detail}`} onSelect={() => { setOpen(false); router.push(href); }}><Activity size={15} />{label}<span className="commandHint">{detail}</span></CommandItem>)}</CommandGroup>
          <CommandSeparator />
          <CommandGroup heading="Markets">{(data?.markets ?? []).map((item) => <CommandItem key={item.market_id} value={`${item.coin} ${item.market_id} ${item.venue}`} onSelect={() => { setParams({ market: item.market_id, venue: item.venue }); setOpen(false); router.push(`/markets/${encodeURIComponent(item.market_id)}`); }}><Search size={15} />{item.coin}<span className="commandHint">{item.venue} · {item.fills.toLocaleString()} fills</span></CommandItem>)}</CommandGroup>
        </CommandList>
      </Command>
    </CommandDialog>
    <span className="sr-only" aria-live="polite">{visibleMarkets.length} markets match the active controls{searchParams.size ? " in this shareable URL" : ""}</span>
  </>;
}
