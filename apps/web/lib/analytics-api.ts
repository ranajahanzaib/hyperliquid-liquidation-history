export async function proxyAnalytics(path: string) {
  const base = process.env.ANALYTICS_API_URL ?? "http://127.0.0.1:8080";
  let upstream: Response;
  try {
    upstream = await fetch(new URL(path, base), { cache: "no-store" });
  } catch {
    return Response.json(
      {
        error: "analytics_api_unavailable",
        message: "Start the local Axum API with make api.",
      },
      { status: 503 },
    );
  }
  return new Response(upstream.body, {
    status: upstream.status,
    headers: {
      "Content-Type":
        upstream.headers.get("Content-Type") ??
        "application/json; charset=utf-8",
      "Cache-Control": "no-store",
    },
  });
}
