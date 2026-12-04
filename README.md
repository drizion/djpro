# DJPro

Gerenciador de biblioteca de músicas para DJs. Escaneia suas pastas, organiza metadados, detecta BPM, tempo 1 e tom, classifica as faixas num fluxo rápido (Garimpo), converte para formatos compatíveis com o equipamento (ex.: MP3 320 para XDJ), exporta em estruturas de pastas configuráveis e leva tudo para o Rekordbox.

[![CI](https://github.com/drizion/djpro/actions/workflows/ci.yml/badge.svg)](https://github.com/drizion/djpro/actions/workflows/ci.yml)
[![Versão](https://img.shields.io/github/v/release/drizion/djpro?include_prereleases&label=vers%C3%A3o)](https://github.com/drizion/djpro/releases)

**Nada é apagado dos seus arquivos.** Toda alteração fica no histórico e pode ser desfeita; "excluir" manda para a lixeira do sistema.

## Instalar

Baixe o instalador na página de **[Releases](https://github.com/drizion/djpro/releases)**:

| Sistema | Arquivo |
|---|---|
| Windows 10/11 (64 bits) | `DJPro_x.y.z_x64-setup.exe` |
| Windows 11 em ARM | `DJPro_x.y.z_arm64-setup.exe` |
| macOS 12+ (Apple Silicon e Intel) | `DJPro_x.y.z_universal.dmg` |
| Linux | `DJPro_x.y.z_amd64.AppImage`, `.deb` ou `.rpm` |

1. Abra a [última versão](https://github.com/drizion/djpro/releases/latest) (ou a mais recente da lista, enquanto só existirem pré-lançamentos) e baixe o arquivo do seu sistema em **Assets**.
2. Instale. No Windows a instalação é por usuário e não pede administrador.
3. Abra o DJPro, crie uma área de trabalho e escolha uma ou mais pastas de músicas.

> Os instaladores ainda **não são assinados**. No Windows, o SmartScreen pode mostrar "O Windows protegeu o computador": clique em **Mais informações → Executar assim mesmo**. No macOS, na primeira vez clique com o botão direito no app → **Abrir**; se disser que está danificado, rode `xattr -dr com.apple.quarantine /Applications/DJPro.app`.

## O que já funciona

- **Áreas de trabalho** (`.djpro`): várias pastas de músicas por área, com subpastas; pastas podem ser tiradas do fluxo sem perder o que já foi analisado; lista de áreas recentes.
- **Biblioteca**: tabela rápida (milhares de faixas), busca com sintaxe (`bpm:124-128 genero:house nota>=3`), filtros, navegação por gênero (favoritos e "ler mais") e por pasta, painéis redimensionáveis e ocultáveis.
- **Metadados**: edição na tabela e em lote, extrair artista e título do nome do arquivo, gravação nas tags dos arquivos com progresso e botão de parar, histórico completo com desfazer/refazer.
- **Capa**: ver na tabela e no inspetor; trocar por arquivo, colando ou pela imagem da pasta (`cover.jpg`, `folder.jpg`); aplicar a mesma capa em várias faixas; normalizar para CDJ/XDJ (JPEG quadrado até 800 px); busca `sem:capa`. Vai para as tags e para o MP3 convertido, com desfazer.
- **Waveform e cues**: waveform com grade de tempos, tempo 1 e frases, atalho `'` para marcar o primeiro tempo, hot cues, cues de memória e loops (de 1/4 a 64 tempos, de memória ou hot loop, com `L` + duração ou Alt+arrastar) ligados à gravação (valem para o WAV e para o MP3 convertido).
- **BPM**: detecção automática com tempo 1 e início de frase, sugestões que você aceita ou recusa, reanálise "não é esse", BPMs alternativos quando a confiança é baixa e **BPMs favoritos** que ajudam a decidir.
- **Tom**: detecção automática em Camelot (`8A`), com o relativo e a quinta como alternativas de um clique; aceitar uma a uma ou em lote, tudo desfazível.
- **Garimpo**: triagem uma faixa por vez, quase toda pelo teclado, com filtros avançados (vários gêneros, faixas de BPM, notas, pasta e artistas) e modo aleatório.
- **Gêneros**: favoritos com atalho, apelidos, subgêneros e mesclagem.
- **Duplicatas**: idênticas, mesmo áudio, mesma música e "versão?", por assinatura do áudio; resolver manda as cópias para a lixeira; comparar A/B toca as versões alinhadas para ouvir a diferença de qualidade.
- **Parecidas**: no inspetor, as 10 faixas que mais soam como as selecionadas (timbre, BPM e tom compatível na roda Camelot), com o porquê e pesos ajustáveis.
- **Conversão** (preset Compatível XDJ) e **exportação** com construtor visual de pastas e nomes, com prévia ao vivo.
- **Rekordbox**: gerar `rekordbox.xml` e importar a coleção de volta (campos vazios e cues).
- **Levar análises para outra biblioteca** (ex.: do pendrive principal para o de backup): as faixas são reconhecidas pela assinatura do áudio, mesmo com outro nome ou em outra pasta.
- Temas, idioma português (pt-BR) e linha de comando (`djpro`).

## Andamento

Roadmap completo na [especificação](docs/ESPECIFICACAO.md#20-roadmap).

**Fase 0 — Fundação**: concluída.

**Fase 1 — MVP**: concluída.

- [x] Área de trabalho `.djpro` e assistente de primeira execução
- [x] Biblioteca com tabela, busca, filtros, player de prévia e waveform
- [x] Edição inline e em massa, extração do nome do arquivo, gravação de tags
- [x] Histórico global com desfazer/refazer
- [x] Gerenciador de gêneros
- [x] Conversão com preset Compatível XDJ
- [x] Exportação com construtor de pastas e nomes
- [x] Módulos: assinatura, nome do arquivo, waveform, BPM
- [x] Cue points ligados à gravação, com exportação para o Rekordbox
- [x] Central de duplicatas e "Verificar pasta antes de importar"
- [x] Modo Garimpo (desktop)
- [x] Rekordbox via XML (importar e exportar)
- [x] Relocalização de arquivos (núcleo e linha de comando `relink`/`remap-source`)
- [x] Capa dos álbuns (ver, trocar, aplicar em lote)
- [x] Loops na waveform
- [x] Comparar A/B nas duplicatas
- [x] Similaridade básica entre faixas ("Parecidas")
- [x] Assistente visual para reconectar pastas

**Fase 2 — v1.0** (em andamento):
- **Loudness, energia e drop**: LUFS pelo padrão EBU R128, energia de 1 a 10 explicada (volume, pegada, fôlego) e o ponto do drop, onde o Garimpo começa a tocar.
- **Sugestão de gênero**: aprende o seu vocabulário com as faixas que você já classificou (timbre e BPM), diz quanto acerta nelas e nunca repete um gênero recusado.
- **Listas inteligentes**: salve qualquer filtro (busca, gênero, pasta, "Sem BPM"…) com um nome; a lista se atualiza sozinha com as faixas novas.
- **Perfis e exportação incremental**: salve configurações de exportação com nome ("Pendrive XDJ", "Backup HD"); na segunda vez para o mesmo destino, só o que é novo ou mudou é copiado.

- [x] Tom (sugestão em Camelot, com alternativas)
- [x] Energia/drop e loudness (EBU R128)
- [x] Sugestão de gênero (aprende com as faixas que você já classificou)
- [x] Listas inteligentes
- [x] Perfis de exportação
- [ ] Editor de paleta completo
- [x] Exportação incremental

**Fase 3 — Expansão**: Garimpo no celular, Serato, VirtualDJ, Engine DJ e Traktor, módulos de terceiros, novos idiomas.

Instaladores para Windows, macOS e Linux gerados automaticamente a cada versão (tag `vX.Y.Z`), ainda sem assinatura digital.

## Rodar pelo código

Requisitos:

- Rust estável (1.90+)
- Node 24+ e pnpm
- Dependências do Tauri 2 para o seu sistema: <https://v2.tauri.app/start/prerequisites/>

```sh
pnpm --dir app/ui install
pnpm --dir app/ui tauri dev           # aplicativo completo
pnpm --dir app/ui dev                 # só a interface no navegador (abra /?mock para dados simulados)
cargo run -p djpro-cli -- --help      # linha de comando
```

Verificações (as mesmas do CI):

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets
cargo test --workspace
pnpm --dir app/ui check && pnpm --dir app/ui test && pnpm --dir app/ui lint:i18n
```

## Estrutura

```
crates/        núcleo em Rust (domínio, banco, análise, i18n, módulos, integrações, CLI)
app/src-tauri  aplicativo Tauri (ponte entre núcleo e interface)
app/ui         interface em Svelte 5
locales/       traduções Fluent (.ftl), compartilhadas por Rust e interface
docs/          especificação e arquitetura
```

- Produto: [docs/ESPECIFICACAO.md](docs/ESPECIFICACAO.md)
- Código, camadas e decisões: [docs/ARQUITETURA.md](docs/ARQUITETURA.md)
- Regras para quem contribui (e para agentes): [CLAUDE.md](CLAUDE.md)

## Licença

Ainda não definida: o código é de uso privado do autor por enquanto. O codificador de MP3 (LAME) é LGPL-3.0, usado como biblioteca; veja a nota na especificação (§18).
