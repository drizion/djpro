# Como contribuir com o DJPro

Obrigado por querer ajudar! O DJPro é software livre (GPL-3.0-or-later). Leia antes de começar:

1. **CLA.** Só aceitamos código de quem concordou com o [CLA](CLA.md). Ele mantém você como autor
   da sua parte e permite que o projeto continue sob a GPL e, se o autor quiser, tenha também uma
   edição paga. Ao abrir o pull request, marque **"Li e aceito o CLA"**.
2. **Regras do projeto.** [CLAUDE.md](CLAUDE.md) resume as regras que não podem ser quebradas
   (idioma, textos só em `locales/`, não destrutivo, histórico em toda mutação, cores pelo tema).
   Produto em [docs/ESPECIFICACAO.md](docs/ESPECIFICACAO.md), código em
   [docs/ARQUITETURA.md](docs/ARQUITETURA.md).
3. **Antes de enviar**, rode:

   ```
   cargo fmt --all --check
   cargo clippy --workspace --all-targets
   cargo test --workspace
   pnpm --dir app/ui check
   pnpm --dir app/ui test
   pnpm --dir app/ui lint:i18n
   ```

4. **Mudanças grandes**: abra uma issue antes, para não gastar seu tempo com algo que não encaixa.
5. **Dependências novas** precisam de licença compatível com a GPL-3.0 (`cargo deny check`).
6. **Segurança**: não abra issue pública para vulnerabilidades; escreva ao mantenedor pelo perfil do
   GitHub.
