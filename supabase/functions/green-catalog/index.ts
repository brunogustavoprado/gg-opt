const CORS_HEADERS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Headers": "authorization, x-client-info, apikey, content-type",
  "Access-Control-Allow-Methods": "GET, OPTIONS",
};

const BROWSER_UA =
  "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

Deno.serve(async (req: Request) => {
  if (req.method === "OPTIONS") {
    return new Response(null, { status: 204, headers: CORS_HEADERS });
  }

  const catalogUrl = Deno.env.get("GREEN_CATALOG_URL")?.trim() ?? "";
  if (!catalogUrl || !catalogUrl.startsWith("https://")) {
    return new Response(
      JSON.stringify({
        error: "Secret GREEN_CATALOG_URL não configurado (ou inválido) no Supabase Edge Functions.",
      }),
      {
        status: 500,
        headers: { ...CORS_HEADERS, "Content-Type": "application/json; charset=utf-8" },
      },
    );
  }

  try {
    const upstream = await fetch(catalogUrl, {
      method: "GET",
      redirect: "follow",
      headers: {
        "User-Agent": BROWSER_UA,
        Accept: "application/json, text/plain, */*",
        "Accept-Language": "pt-BR,pt;q=0.9,en-US;q=0.8,en;q=0.7",
      },
    });

    if (!upstream.ok) {
      return new Response(
        JSON.stringify({
          error: `Servidor de catálogo retornou HTTP ${upstream.status}.`,
        }),
        {
          status: 502,
          headers: { ...CORS_HEADERS, "Content-Type": "application/json; charset=utf-8" },
        },
      );
    }

    const body = await upstream.text();
    return new Response(body, {
      status: 200,
      headers: {
        ...CORS_HEADERS,
        "Content-Type": "application/json; charset=utf-8",
        "Cache-Control": "public, max-age=300",
      },
    });
  } catch (err) {
    return new Response(
      JSON.stringify({
        error: `Falha ao buscar catálogo no servidor: ${err instanceof Error ? err.message : String(err)}`,
      }),
      {
        status: 502,
        headers: { ...CORS_HEADERS, "Content-Type": "application/json; charset=utf-8" },
      },
    );
  }
});
