import type { Metadata } from "next";
import "./globals.css";
export const metadata: Metadata = {
  title: "Reservoir | Liquidation Intelligence",
  description:
    "Historical liquidation and market microstructure research for Hyperliquid and HIP-3 venues.",
};
export default function RootLayout({
  children,
}: {
  children: React.ReactNode;
}) {
  return (
    <html lang="en">
      <body>{children}</body>
    </html>
  );
}
