# DJPro — instruções para agentes

Gerenciador de biblioteca de músicas para DJs. Rust (núcleo) + Tauri 2 + Svelte 5.

- Produto: `docs/ESPECIFICACAO.md` (fonte da verdade do que construir; cite a seção, ex.: "spec §7.4").
- Código: `docs/ARQUITETURA.md` (camadas, padrões, decisões). Leia antes de criar crate, tabela ou comando IPC.
- Protótipo visual: arquivo Penpot "Protótipo — telas" (telas 01–14). Siga cores, espaçamentos e textos dele.

## Comandos

```
cargo test --workspace                 # testes Rust (sem o app, por padrão só crates/*)
cargo clippy --workspace --all-targets # precisa ficar sem warnings
cargo run -p djpro-cli -- --help       # CLI headless
pnpm --dir app/ui dev                  # UI no navegador; abra /?mock para backend simulado
cargo run -p djpro-cli -- scan <arquivo.djpro>   # escaneia pelo terminal
pnpm --dir app/ui tauri dev            # app completo
pnpm --dir app/ui check                # svelte-check
pnpm --dir app/ui test                 # vitest
pnpm --dir app/ui lint:i18n            # chaves de tradução
```

## Regras que não podem ser quebradas

- Idioma do produto e do código-fonte (comentários, docs, mensagens): **português**. Identificadores em inglês.
- Nenhum texto visível ao usuário fora de `locales/*/*.ftl`.
- Não destrutivo: nunca alterar/apagar arquivo do usuário sem registrar no histórico (`file_op`) e sem caminho de desfazer. Apagar = lixeira do SO.
- Toda mutação de dados registra uma ação no histórico na mesma transação.
- `djpro-core` não depende de nenhum crate interno nem de Tauri.
- Migrações de banco publicadas são imutáveis.
- Cores só via variáveis do tema na UI.
