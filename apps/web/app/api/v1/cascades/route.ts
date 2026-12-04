import { proxyAnalytics } from "@/lib/analytics-api";

export const runtime = "nodejs";
export const dynamic = "force-dynamic";

export async function GET(request: Request) {
  const query = new URL(request.url).searchParams.toString();
  return proxyAnalytics(`/api/v1/cascades${query ? `?${query}` : ""}`);
}
