import { readFile } from "node:fs/promises";
import { resolve } from "node:path";

export const runtime = "nodejs";
export const dynamic = "force-dynamic";

export async function GET() {
  const dataRoot = process.env.DATA_DIR
    ? resolve(process.env.DATA_DIR)
    : resolve(process.cwd(), "../../data");
  try {
    const payload = await readFile(
      resolve(dataRoot, "aggregates/sample-overview.json"),
      "utf8",
    );
    return new Response(payload, {
      headers: {
        "Content-Type": "application/json; charset=utf-8",
        "Cache-Control": "no-store",
      },
    });
  } catch {
    return Response.json(
      {
        error:
          "No processed sample is available. Run make data-sample and make data-process.",
      },
      { status: 503 },
    );
  }
}
