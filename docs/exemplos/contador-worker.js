// Exemplo de servidor para a contagem anônima de uso (docs/PRIVACIDADE.md, seção 3).
//
// Cloudflare Worker (plano gratuito) + banco D1. Recebe o envio diário do app, guarda um registro
// por instalação por dia e NÃO lê nem guarda o endereço IP.
//
// Montagem (docs/RELEASE.md, "Contagem de uso"):
//   1. `wrangler d1 create djpro-uso` e `wrangler d1 execute djpro-uso --command "<o SQL abaixo>"`.
//   2. Ligue o banco ao Worker com o nome `DB` (wrangler.toml, `d1_databases`).
//   3. Publique o Worker e use a URL dele no segredo `DJPRO_STATS_URL` do GitHub.
//
// SQL de criação:
//   CREATE TABLE pings (
//     day TEXT NOT NULL, id TEXT NOT NULL, version TEXT, os TEXT, arch TEXT,
//     PRIMARY KEY (day, id)
//   );
//
// Pessoas ativas por dia:
//   SELECT day, COUNT(*) AS ativos FROM pings GROUP BY day ORDER BY day DESC;
// Ativos nos últimos 30 dias, por versão:
//   SELECT version, COUNT(DISTINCT id) AS ativos FROM pings
//   WHERE day >= date('now', '-30 day') GROUP BY version ORDER BY ativos DESC;
//
// Este arquivo é um ponto de partida e não foi publicado nem testado contra a Cloudflare.

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
const SHORT = /^[\w.+-]{1,32}$/;

export default {
  async fetch(request, env) {
    if (request.method !== "POST") return new Response("método não permitido", { status: 405 });
    let body;
    try {
      body = await request.json();
    } catch {
      return new Response("json inválido", { status: 400 });
    }
    const { id, version, os, arch } = body ?? {};
    if (!UUID.test(id ?? "") || ![version, os, arch].every((v) => SHORT.test(v ?? ""))) {
      return new Response("campos inválidos", { status: 400 });
    }
    const day = new Date().toISOString().slice(0, 10); // dia UTC, como no app
    await env.DB.prepare(
      "INSERT OR IGNORE INTO pings (day, id, version, os, arch) VALUES (?, ?, ?, ?, ?)",
    )
      .bind(day, id, version, os, arch)
      .run();
    return new Response(null, { status: 204 });
  },
};
