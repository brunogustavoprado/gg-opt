const CORS_HEADERS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Headers": "authorization, x-client-info, apikey, content-type",
  "Access-Control-Allow-Methods": "GET, OPTIONS",
};

interface StorageObject {
  name: string;
}

Deno.serve(async (req: Request) => {
  if (req.method === "OPTIONS") {
    return new Response(null, { status: 204, headers: CORS_HEADERS });
  }

  const supaUrl = Deno.env.get("SUPABASE_URL")?.trim() ?? "";
  const serviceKey = Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")?.trim() ?? "";
  if (!supaUrl || !serviceKey) {
    return new Response(
      JSON.stringify({ error: "Ambiente de Storage indisponível." }),
      { status: 500, headers: { ...CORS_HEADERS, "Content-Type": "application/json; charset=utf-8" } },
    );
  }

  const authHeaders = {
    apikey: serviceKey,
    Authorization: `Bearer ${serviceKey}`,
  };

  try {
    // 1. Lista automaticamente TODOS os arquivos .json dentro do bucket privado "catalog"
    const listRes = await fetch(`${supaUrl}/storage/v1/object/list/catalog`, {
      method: "POST",
      headers: { ...authHeaders, "Content-Type": "application/json" },
      body: JSON.stringify({ prefix: "", limit: 100, offset: 0 }),
    });

    if (!listRes.ok) {
      return new Response(
        JSON.stringify({ error: `Falha ao listar bucket 'catalog' (HTTP ${listRes.status}).` }),
        { status: 502, headers: { ...CORS_HEADERS, "Content-Type": "application/json; charset=utf-8" } },
      );
    }

    const objects: StorageObject[] = await listRes.json();
    const jsonFiles = objects
      .map((o) => o.name)
      .filter((n) => typeof n === "string" && n.toLowerCase().endsWith(".json"))
      .sort();

    if (jsonFiles.length === 0) {
      return new Response(
        JSON.stringify({ error: "Nenhum arquivo .json encontrado no bucket 'catalog'." }),
        { status: 404, headers: { ...CORS_HEADERS, "Content-Type": "application/json; charset=utf-8" } },
      );
    }

    // 2. Baixa todos os JSONs em paralelo e junta TUDO sem sobrescrever nem remover nomes repetidos
    const mergedDownloads: Record<string, unknown>[] = [];
    const results = await Promise.all(
      jsonFiles.map(async (fileName) => {
        const res = await fetch(
          `${supaUrl}/storage/v1/object/authenticated/catalog/${encodeURIComponent(fileName)}`,
          { method: "GET", headers: { ...authHeaders, Accept: "application/json" } },
        );
        if (!res.ok) return null;
        const text = await res.text();
        try {
          return { fileName, data: JSON.parse(text.replace(/^\uFEFF/, "")) };
        } catch {
          return null;
        }
      }),
    );

    for (const r of results) {
      if (!r || !r.data) continue;
      const d = r.data;
      const providerName =
        typeof d.name === "string" && d.name.trim()
          ? d.name.trim()
          : r.fileName.replace(/\.json$/i, "");
      const list: unknown[] = Array.isArray(d)
        ? d
        : Array.isArray(d.downloads)
        ? d.downloads
        : Array.isArray(d.games)
        ? d.games
        : [];

      for (const item of list) {
        if (!item || typeof item !== "object") continue;
        const entry = { ...(item as Record<string, unknown>) };
        // Preserva o provedor (ex: "Green1", "Green2") em cada item sem sobrescrever duplicados
        if (!entry.author && !entry.developer) {
          entry.author = providerName;
        }
        mergedDownloads.push(entry);
      }
    }

    return new Response(
      JSON.stringify({ name: "GG-OPT Catalog", downloads: mergedDownloads }),
      {
        status: 200,
        headers: {
          ...CORS_HEADERS,
          "Content-Type": "application/json; charset=utf-8",
          "Cache-Control": "public, max-age=180",
        },
      },
    );
  } catch (err) {
    return new Response(
      JSON.stringify({
        error: `Erro ao mesclar catálogos: ${err instanceof Error ? err.message : String(err)}`,
      }),
      { status: 502, headers: { ...CORS_HEADERS, "Content-Type": "application/json; charset=utf-8" } },
    );
  }
});
