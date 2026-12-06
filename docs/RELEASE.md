# Como publicar uma versão do DJPro

Este roteiro cobre a primeira release e as seguintes. O que o app faz sozinho depois da
instalação (avisar de versão nova, baixar e instalar) depende dos passos de **preparação**.

## 1. Preparação (uma vez só)

### 1.1 Chave que assina as atualizações

O app só instala uma atualização cuja assinatura bate com a **chave pública** guardada em
`app/src-tauri/tauri.conf.json` (`plugins.updater.pubkey`). A **chave privada** assina cada release no
GitHub Actions. Quem tiver a privada consegue publicar atualizações para todos os usuários, então ela
nunca entra no repositório.

A chave atual foi gerada em `C:\Users\dri\.djpro-signing\updater.key` (privada, sem senha) e
`updater.key.pub` (pública, a que está no `tauri.conf.json`). Para criar outra:

```powershell
pnpm --dir app/ui tauri signer generate -w $HOME\.djpro-signing\updater.key
```

Depois cole o conteúdo de `updater.key.pub` em `plugins.updater.pubkey`.

> **Se a privada for perdida**, nenhum app já instalado aceita atualizações novas: seria preciso
> publicar um instalador completo com uma chave nova e pedir que todos o reinstalem. Guarde uma cópia
> num gerenciador de senhas. Trocar a chave tem o mesmo efeito.

### 1.2 Segredos no GitHub

*Settings → Secrets and variables → Actions → New repository secret*:

| Segredo | Valor | Obrigatório |
|---|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | conteúdo inteiro de `updater.key` | sim (a release falha sem ele) |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | senha da chave, se houver (a atual não tem) | só com senha |
| `DJPRO_SENTRY_DSN` | DSN do projeto no Sentry (item 1.3) | não: sem ele o app sai sem relatórios de erro |
| `DJPRO_STATS_URL` | URL que recebe a contagem anônima de uso (item 1.4) | não: sem ele o app sai sem a opção de contagem |

Pela linha de comando, sem expor o valor no terminal:

```powershell
gh secret set TAURI_SIGNING_PRIVATE_KEY < $HOME\.djpro-signing\updater.key
```

### 1.3 Relatórios de erro (Sentry, plano gratuito)

1. Crie uma conta em sentry.io (plano **Developer**, gratuito) e um projeto da plataforma **Rust**.
2. Copie o **DSN** (*Settings → Client Keys*) para o segredo `DJPRO_SENTRY_DSN`.
3. Em *Settings → Security & Privacy* do projeto, ligue **Prevent Storing of IP Addresses**: a
   política de privacidade (`docs/PRIVACIDADE.md`) afirma que o IP não é guardado.
4. Em *Alerts*, crie um alerta de e-mail para "novo problema" se quiser ser avisado.

Cada relatório traz a versão do app (`release`), o sistema operacional e a versão, a arquitetura e a
versão do WebView (tags `os`, `arch`, `webview`, `app_version`), o que permite filtrar por plataforma.
O plano gratuito aceita cerca de 5 mil eventos por mês; o app limita 40 eventos por execução e não
repete a mesma mensagem. Detalhes de privacidade em `docs/ARQUITETURA.md` (Telemetria).

### 1.4 Contagem anônima de uso (opcional)

Sem este passo o app não pergunta nem envia nada sobre uso. Para ligar:

1. Monte um servidor que receba um `POST` JSON `{id, version, os, arch}` e guarde uma linha por
   instalação por dia **sem registrar o IP**. `docs/exemplos/contador-worker.js` traz um exemplo
   para Cloudflare Workers + D1 (plano gratuito), com as consultas SQL de pessoas ativas. A configuração está em
   `docs/exemplos/contador-wrangler.toml`. Para ver os números:

   ```powershell
   npx wrangler d1 execute djpro-uso --remote --command "SELECT day, COUNT(*) AS ativos FROM pings GROUP BY day ORDER BY day DESC"
   ```
2. Coloque a URL do servidor no segredo `DJPRO_STATS_URL`.
3. Builds de desenvolvimento (`tauri dev`) nunca enviam, mesmo com a opção ligada.

O que o app envia e como o DJ liga ou desliga está em `docs/PRIVACIDADE.md` (seção 3).

## 2. Publicar uma versão

1. Suba a versão em `Cargo.toml` (`workspace.package.version`) e em `app/src-tauri/tauri.conf.json`
   (`version`); rode `cargo check` para atualizar o `Cargo.lock`.
2. Commit em `main`, depois:

   ```powershell
   git tag v0.2.0
   git push origin v0.2.0
   ```

3. O workflow **Release** (`.github/workflows/release.yml`) compila cada plataforma, assina os
   arquivos de atualização, anexa tudo a um rascunho e só publica se todas as plataformas passarem.
   Ao final ele atualiza o `latest.json` da release fixa `atualizador`.
4. Refazer uma release com a mesma tag: *Actions → Release → Run workflow*, informando a tag.

### Cache de compilação

O GitHub só deixa uma execução ler os caches da própria ref e da branch padrão. A release roda na
ref do tag, então só aproveita o que foi salvo na `main`. Por isso o workflow **Aquecer cache da
release** (`.github/workflows/cache-release.yml`) compila as dependências na `main` (quando o
`Cargo.lock` ou um `Cargo.toml` muda, toda segunda-feira e sob demanda), e a release só **lê** esse
cache (`save-if: false`). Com ele quente, a release recompila só os crates do DJPro.

- Antes de criar um tag, confira em *Actions → Aquecer cache da release* se a última execução na
  `main` passou depois da última mudança de dependências; senão a release sai lenta (mas sai).
- O GitHub apaga cache sem uso há 7 dias e mantém no máximo 10 GB por repositório (`gh cache list`
  mostra o que existe). A execução semanal existe para o cache não expirar.
- A chave do cache (nome do job `build`, `key: release-<alvo>`, mesmas variáveis de ambiente) tem de
  ser igual nos dois workflows; mudar um sem o outro volta a deixar a release sem cache.

## 3. Como o app se atualiza

- Ao abrir (e a cada 6 horas) o app lê
  `https://github.com/drizion/djpro/releases/download/atualizador/latest.json`. Esse arquivo vem da
  release fixa `atualizador` (e não de `releases/latest`, que o GitHub não mostra para
  pré-lançamentos, como são as versões `0.x`). Versões com sufixo (`-beta.1`) não atualizam ninguém.
- O `latest.json` lista, por sistema e arquitetura, o arquivo certo e a assinatura dele:

  | Sistema (chave do Tauri) | Arquivo baixado |
  |---|---|
  | `windows-x86_64` | `DJPro_X.Y.Z_x64-setup.exe` |
  | `windows-aarch64` | `DJPro_X.Y.Z_arm64-setup.exe` |
  | `darwin-aarch64`, `darwin-x86_64` | `DJPro_X.Y.Z_universal.app.tar.gz` |
  | `linux-x86_64` | `DJPro_X.Y.Z_amd64.AppImage` |

- O app escolhe a entrada do sistema em que roda, baixa, **confere a assinatura** e instala: o
  instalador NSIS no Windows (modo passivo, por usuário), a troca do `.app` no macOS e a troca do
  AppImage no Linux. Depois pede o reinício.
- Instalações por `.deb` ou `.rpm` não se atualizam sozinhas (quem gerencia o pacote é o sistema):
  o aviso oferece abrir a página da versão.
- Testar sem publicar: `pnpm --dir app/ui dev` e abra `/?mock&update` (aviso simulado) ou
  `/?mock&update=manual` (instalação por pacote).

## 4. Limitações conhecidas

- Os instaladores não têm assinatura de código do Windows nem da Apple; o SmartScreen e o Gatekeeper
  continuam avisando na **primeira** instalação (as atualizações pelo app não passam por isso, pois
  são baixadas pelo próprio DJPro).
- A atualização não é testada ponta a ponta no CI: confira com duas versões reais (instale a
  `0.1.x` mais recente e publique a seguinte) antes de anunciar.

## 5. Página de download (djpro.drizion.com)

A página fica em `docs/site` e é publicada no GitHub Pages pelo workflow **Site** (`.github/workflows/site.yml`)
sempre que `docs/site` ou `docs/media` mudam na `main`. Ela lê a versão mais recente das Releases sozinha, então
**lançar uma versão não exige editar a página**.

- **Conferência**: `node --test scripts/verificar-site.test.mjs` (título, descrição, canônica, Open Graph, X,
  JSON-LD, robots, sitemap, ícones e o limite de 300 KB da miniatura). Roda no CI de todo PR que mexe no site.
- **Imagens** (miniatura `og-image.png`, ícones e `favicon.ico`): `node scripts/gerar-imagens-do-site.mjs`.
  O texto da miniatura fica em `scripts/site/og.html`. Precisa de Chrome, Edge ou Chromium instalado
  (ou `CHROME_PATH` apontando para ele).
- **Fontes** (Inter Tight e JetBrains Mono, licença OFL) são servidas pelo próprio site em `docs/site/fonts`.
- **Depois de mudar a miniatura**, as redes guardam a imagem antiga em cache. Para forçar a atualização, use o
  [Depurador de Compartilhamento do Facebook](https://developers.facebook.com/tools/debug/) ("Coletar novamente"),
  que também vale para Instagram e WhatsApp, e o [LinkedIn Post Inspector](https://www.linkedin.com/post-inspector/).
  O X atualiza sozinho em poucas horas.
- **Google e Bing**: cadastre `https://djpro.drizion.com/` no Search Console e no Bing Webmaster Tools e envie
  `https://djpro.drizion.com/sitemap.xml`.
