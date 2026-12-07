# DJPro — instruções para agentes

Gerenciador de biblioteca de músicas para DJs. Rust (núcleo) + Tauri 2 + Svelte 5.

- Produto: `docs/ESPECIFICACAO.md` (fonte da verdade do que construir; cite a seção, ex.: "spec §7.4").
- Código: `docs/ARQUITETURA.md` (camadas, padrões, decisões). Leia antes de criar crate, tabela ou comando IPC.
- Protótipo visual: artefato "DJPro — protótipo de telas" (https://claude.ai/artifact/GzhHXMhr5p3mCAVJPY3x89, telas 01–29; o Penpot não é mais usado). Siga cores, espaçamentos e textos dele.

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

## Fluxo de trabalho: branch e Pull Request (obrigatório)

Nada vai direto para `main`. Todo trabalho novo, inclusive nova versão (release), segue este fluxo:

1. **Branch nova a partir da `main` atualizada** (`git fetch` e `git checkout -b <tipo>/<assunto> origin/main`), com nome curto em minúsculas: `feat/...`, `fix/...`, `docs/...`, `release/vX.Y.Z`.
2. **Commits** pequenos e com mensagem em português, como já é feito. O trabalho só é commitado quando o usuário pedir ou quando este fluxo o exigir para abrir o PR.
3. **Pull Request** para `main`, aberto para o usuário revisar. Quem faz o merge é o usuário; nunca faça merge nem ative auto-merge por conta própria.
4. **Descrição completa do PR**, em português:
   - *Resumo*: o que mudou e por quê, em linguagem de produto.
   - *Como funciona*: comportamento novo passo a passo, com exemplos de uso.
   - *Imagens*: capturas de tela do que foi adicionado ou alterado (antes e depois, quando houver). Use a UI em `/?mock` ou o app real; mostre também estados vazios e de erro relevantes. Mudança sem parte visível (backend, CI) mostra no lugar a saída de um comando ou um trecho do log.
   - *Detalhes técnicos*: arquivos e decisões importantes, riscos e o que ficou de fora.
   - *Como testar*: passos para o revisor reproduzir.
   - *Verificações*: resultado de `cargo fmt --check`, `cargo clippy`, `cargo test`, `pnpm check`, `pnpm test` e `pnpm lint:i18n`.
5. **Imagens** vão para a branch órfã `pr-assets` (nunca para `main` nem para a branch do PR, para não pesar o histórico), em `pr-assets/<branch>/nome.png`, e entram na descrição por URL `https://raw.githubusercontent.com/drizion/djpro/pr-assets/<branch>/nome.png`. Exemplo de criação da branch: `git worktree add ../djpro-assets pr-assets` (ou `git checkout --orphan pr-assets` num clone à parte).
6. **Release**: o PR `release/vX.Y.Z` sobe a versão (`Cargo.toml`, `tauri.conf.json`, `Cargo.lock`), lista as novidades com imagens e exemplos e só depois do merge o usuário cria a tag `vX.Y.Z`. Toda versão nova precisa estar documentada num PR assim.
7. Depois de abrir o PR, vincule-o à sessão e **ligue o Auto-fix** nele (autorizado de forma permanente pelo usuário, sem precisar perguntar): o app avisa sobre falhas de CI, conflitos e comentários, então não é preciso consultar o CI. Nunca ative auto-merge.
