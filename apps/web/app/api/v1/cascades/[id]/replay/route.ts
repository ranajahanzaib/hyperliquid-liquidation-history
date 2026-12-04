import { proxyAnalytics } from "@/lib/analytics-api";

export const runtime = "nodejs";
export const dynamic = "force-dynamic";

export async function GET(
  _request: Request,
  context: RouteContext<"/api/v1/cascades/[id]/replay">,
) {
  const { id } = await context.params;
  return proxyAnalytics(`/api/v1/cascades/${encodeURIComponent(id)}/replay`);
}
