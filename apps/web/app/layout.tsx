import type { Metadata } from "next";
import { Suspense } from "react";
import GlobalCommandBar from "@/components/global-command-bar";
import { Providers } from "@/components/providers";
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
      <body>
        <Providers>
          <Suspense fallback={<div className="globalCommandBar" aria-hidden="true" />}>
            <GlobalCommandBar />
          </Suspense>
          {children}
        </Providers>
      </body>
    </html>
  );
}
