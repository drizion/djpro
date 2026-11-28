# DJPro

Gerenciador de biblioteca de músicas para DJs: escaneia pastas, organiza metadados, converte para formatos compatíveis com o equipamento (ex.: MP3 320 para XDJ), exporta em estruturas de pastas configuráveis e sincroniza com o Rekordbox.

> Status: scaffold inicial (Fase 0). Ver o roadmap na [especificação](docs/ESPECIFICACAO.md#20-roadmap).

## Requisitos

- Rust estável (1.85+)
- Node 24+ e pnpm
- Dependências do Tauri 2 para o seu sistema: <https://v2.tauri.app/start/prerequisites/>

## Rodando

```sh
pnpm --dir app/ui install
pnpm --dir app/ui tauri dev        # aplicativo
cargo run -p djpro-cli -- --help   # linha de comando
```

## Estrutura

```
crates/        núcleo em Rust (domínio, banco, i18n, módulos, integrações, CLI)
app/src-tauri  aplicativo Tauri (ponte entre núcleo e UI)
app/ui         interface em Svelte 5
locales/       traduções Fluent (.ftl), compartilhadas por Rust e UI
docs/          especificação e arquitetura
```

Detalhes e padrões de código: [docs/ARQUITETURA.md](docs/ARQUITETURA.md).
