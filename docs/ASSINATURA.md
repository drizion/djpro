# Assinatura de código dos instaladores

Os instaladores do DJPro para Windows (e, no futuro, outros sistemas) são assinados para que o
Windows reconheça quem os publicou. Este arquivo é a política pública exigida pelo SignPath
Foundation e também o roteiro do pedido.

## Política de assinatura

- **O que é assinado**: somente os instaladores gerados pelo workflow `Release`
  (`.github/workflows/release.yml`) a partir de uma tag `vX.Y.Z` do repositório
  `github.com/drizion/djpro`, compilados do código-fonte público. Nada compilado fora do GitHub
  Actions é assinado.
- **Quem faz o quê**

  | Papel | Pessoa |
  |---|---|
  | Autor e mantenedor (Committer) | Gabriel da Silva de Vargas (`@drizion`) |
  | Revisor (Reviewer) | Gabriel da Silva de Vargas (`@drizion`) |
  | Aprovador das assinaturas (Approver) | Gabriel da Silva de Vargas (`@drizion`) |

  Enquanto o projeto tiver um só mantenedor, os três papéis são da mesma pessoa. Quando entrarem
  outros mantenedores, contribuições de terceiros passam por revisão antes da tag e só o aprovador
  libera a assinatura.
- **Privacidade**: veja [PRIVACIDADE.md](PRIVACIDADE.md).
- **Atualizações pelo app** são verificadas por uma assinatura própria do Tauri (chave em
  `app/src-tauri/tauri.conf.json`), independente do certificado do Windows.

## Roteiro do pedido ao SignPath Foundation

Requisitos do programa (confira em <https://signpath.org/terms> antes de enviar, pois mudam):

- [x] Licença open source aprovada pela OSI: **GPL-3.0-or-later** (`LICENSE`).
- [x] Código público no GitHub, compilado por CI (`release.yml`).
- [x] Política de assinatura e papéis publicados (este arquivo).
- [x] Política de privacidade, incluindo atualização e relatórios de erro (`PRIVACIDADE.md`).
- [x] Descrição e documentação do projeto (`README.md`, `docs/`).
- [ ] Projeto com uso real: pelo menos uma release pública e algum histórico de uso. Publique a
      `v0.1.4` primeiro.
- [ ] Texto de atribuição no README (já existe, em comentário HTML; ative depois da aprovação).
- [ ] Enviar o formulário em <https://signpath.org/apply>.

**Atenção:** o SignPath avalia se o projeto é realmente open source e não comercial. Uma edição paga
do autor, mantida à parte, pode ser questionada: descreva-a com honestidade no formulário.

## Depois da aprovação

1. No SignPath, criar o projeto e vincular o repositório; instalar o app **SignPath** no GitHub.
2. No `release.yml`, no job `build` do Windows, enviar o instalador para assinar com
   `signpath/github-action-submit-signing-request` (o resultado volta assinado) antes de anexar à
   release. O `.sig` do atualizador precisa ser gerado **depois** da assinatura de código, porque a
   assinatura do Tauri cobre o arquivo final; por isso o `.exe` assinado deve voltar ao fluxo antes do
   `tauri signer sign`.
3. Tirar do comentário, no README, a linha de atribuição ao SignPath.
