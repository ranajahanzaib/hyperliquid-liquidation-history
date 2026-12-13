"use client";

import { tableFeatures, useTable, type ColumnDef } from "@tanstack/react-table";

export type MarketTableRow = {
  market_id: string;
  venue: string;
  coin: string;
  fills: number;
  notional_usdc: string;
};

const features = tableFeatures({});
const columns: ColumnDef<typeof features, MarketTableRow>[] = [
  { accessorKey: "coin", header: "Market" },
  { accessorKey: "venue", header: "Venue" },
  { accessorKey: "fills", header: "Fills", cell: (context) => Number(context.getValue()).toLocaleString() },
  { accessorKey: "notional_usdc", header: "Executed notional (USDC)", cell: (context) => new Intl.NumberFormat("en-US", { style: "currency", currency: "USD", maximumFractionDigits: 0 }).format(Number(context.getValue())) },
];

export function MarketDataTable({ rows }: { rows: MarketTableRow[] }) {
  const table = useTable({ features, columns, data: rows });
  return <div className="marketDataTableWrap"><table className="marketDataTable">
    <caption>Market values represented in the liquidation market share chart</caption>
    <thead>{table.getHeaderGroups().map((group) => <tr key={group.id}>{group.headers.map((header) => <th key={header.id} scope="col">{header.isPlaceholder ? null : <table.FlexRender header={header} />}</th>)}</tr>)}</thead>
    <tbody>{table.getRowModel().rows.map((row) => <tr key={row.id}>{row.getAllCells().map((cell) => <td key={cell.id}><table.FlexRender cell={cell} /></td>)}</tr>)}</tbody>
    <tfoot><tr><td colSpan={4}>{rows.length.toLocaleString()} observed markets · notional is executed fill notional</td></tr></tfoot>
  </table></div>;
}
