# DJPro — Especificação de Software

> Gerenciador de biblioteca de músicas para DJs, multiplataforma, escrito em Rust.
> Versão do documento: 0.1 (rascunho inicial) · Data: 2026-11-27 · Idioma do produto: pt-BR

---

## Sumário

1. [Visão do produto](#1-visão-do-produto)
2. [Princípios de design](#2-princípios-de-design)
3. [Plataformas e stack técnica](#3-plataformas-e-stack-técnica)
4. [Arquitetura](#4-arquitetura)
5. [Área de trabalho (arquivo `.djpro`)](#5-área-de-trabalho-arquivo-djpro)
6. [Fluxo de primeira execução](#6-fluxo-de-primeira-execução)
7. [Escaneamento, assinatura, duplicatas e similaridade](#7-escaneamento-assinatura-duplicatas-e-similaridade)
8. [Conversão de áudio](#8-conversão-de-áudio)
9. [Configuração de exportação (organização de pastas e nomes)](#9-configuração-de-exportação)
10. [Gerenciamento de metadados (edição em massa)](#10-gerenciamento-de-metadados)
11. [Gêneros](#11-gêneros)
12. [Modo Garimpo (triagem rápida)](#12-modo-garimpo-triagem-rápida)
13. [Sistema de módulos de automação](#13-sistema-de-módulos-de-automação)
14. [Integrações com softwares de DJ](#14-integrações-com-softwares-de-dj)
15. [Interface: identidade visual, temas e paletas](#15-interface-identidade-visual-temas-e-paletas)
16. [Internacionalização (i18n)](#16-internacionalização-i18n)
17. [Modelo de dados](#17-modelo-de-dados)
18. [Requisitos não funcionais](#18-requisitos-não-funcionais)
19. [Testes e qualidade](#19-testes-e-qualidade)
20. [Roadmap](#20-roadmap)
21. [Decisões em aberto](#21-decisões-em-aberto)

---

## 1. Visão do produto

DJs acumulam milhares de faixas em pastas desorganizadas, com metadados incompletos, formatos incompatíveis com o equipamento (ex.: WAV em XDJ antigos) e sem classificação. O DJPro resolve isso com um fluxo guiado:

```
 Criar área de trabalho → Escolher pasta de músicas → Escanear → Revisar/Classificar → Converter → Exportar organizado → (Sincronizar com Rekordbox)
```

**Público-alvo:** DJs de iniciante a profissional que usam Rekordbox (inicialmente) e equipamentos Pioneer/AlphaTheta (XDJ/CDJ).

**Proposta de valor**

| Problema | Solução no DJPro |
|---|---|
| Metadados bagunçados | Edição em massa rápida + sugestões automáticas (nome do arquivo, detecção) |
| Formatos incompatíveis | Conversão em lote com preset "Compatível XDJ" (MP3 320 kbps) |
| Pastas sem padrão | Construtor visual de estrutura de pastas e nomes com prévia ao vivo |
| Classificar milhares de faixas é lento | Modo Garimpo: ouvir, dar estrelas e gênero em segundos por faixa |
| Ficar preso a um software | Camada de integração com Rekordbox, e depois Serato, VirtualDJ, Engine DJ |

**Fora de escopo (v1):** tocar/mixar ao vivo, streaming, sincronização em nuvem. (Cue points **estão** no escopo: são editados sobre a waveform e ficam ligados à assinatura da faixa — §10.7.)

---

## 2. Princípios de design

1. **Não destrutivo por padrão.** Arquivos originais nunca são alterados sem ação explícita. Conversões e exportações geram cópias. Toda gravação de tag pode ser desfeita (histórico + backup).
2. **Mostrar em vez de explicar.** Telas complexas (exportação, conversão) usam ilustrações, diagramas de pasta e prévias com faixas reais do usuário. Texto curto, rótulos de 1 a 3 palavras, tooltips para detalhes.
3. **Teclado primeiro, mouse bem-vindo.** Toda ação frequente tem atalho. O Modo Garimpo funciona 100% pelo teclado (e por toque/gestos no celular).
4. **Lote é o caso padrão.** Toda edição aceita N faixas selecionadas.
5. **Sugerir, não impor.** Automação gera *sugestões com confiança*; o usuário aceita com um toque. Aplicação automática só acima de um limiar configurável.
6. **Rápido em bibliotecas grandes.** Meta: 100 mil faixas sem travar a interface.
7. **Offline.** Tudo funciona sem internet. Recursos online são módulos opcionais.

---

## 3. Plataformas e stack técnica

### 3.1 Plataformas

| Plataforma | Prioridade | Escopo |
|---|---|---|
| Windows 10/11 (x64, ARM64) | P0 | Completo |
| macOS 12+ (Apple Silicon, Intel) | P0 | Completo |
| Linux (x64; AppImage, .deb, Flatpak) | P0 | Completo |
| Android / iOS (tablets e celulares) | P2 | Modo Garimpo, edição de metadados e gêneros; conversão/exportação limitadas pelo acesso ao sistema de arquivos e bateria |

> "Qualquer dispositivo": o núcleo é Rust portátil e a UI é responsiva. No celular, o foco é a triagem (o fluxo que mais se beneficia de toque e gestos). Operações pesadas sobre pastas do computador continuam no desktop. A área de trabalho pode ser aberta no celular se a pasta estiver acessível (ex.: armazenamento externo, pasta sincronizada).

### 3.2 Stack

| Camada | Tecnologia | Motivo |
|---|---|---|
| Shell da aplicação | **Tauri 2** | Um código para Windows/macOS/Linux/Android/iOS; binário pequeno; núcleo em Rust; associação de arquivos (`.djpro`) nativa |
| Núcleo | **Rust** (workspace com vários crates) | Desempenho, segurança, portabilidade |
| UI | **Svelte 5 + TypeScript**, renderização de waveform em **Canvas/WebGL** | Interfaces densas e animadas com bom desempenho; ecossistema maduro para drag-and-drop e tabelas virtualizadas |
| Banco local | **SQLite** via `rusqlite` (modo WAL) + FTS5 para busca | Rápido, um arquivo, sem servidor |
| Tags | `lofty` | Leitura/escrita de ID3v2, Vorbis, MP4, FLAC, AIFF, WAV (RIFF INFO + ID3) |
| Decodificação | `symphonia` | Decodifica WAV, AIFF, FLAC, MP3, AAC/M4A, OGG em Rust puro |
| Codificação MP3 | `mp3lame-encoder` (LAME estático) | Padrão da indústria para MP3 320 CBR |
| Reamostragem | `rubato` | Conversão de sample rate de alta qualidade |
| Análise DSP | `rustfft`, módulos próprios | BPM, tom, loudness, waveform |
| Inferência ML | `ort` (ONNX Runtime) — opcional por módulo | Detecção de gênero e outros classificadores |
| Varredura de disco | `jwalk` (paralelo) + `notify` (observar mudanças) | Escaneamento rápido e atualização incremental |
| Assinatura | `blake3`, `xxhash-rust`, `rusty-chromaprint` | Hashes rápidos e fingerprint acústica em Rust puro |
| Similaridade | busca vetorial SIMD + `hnsw_rs` para bibliotecas grandes | Busca de faixas parecidas em milissegundos |
| Concorrência | `tokio` (I/O) + `rayon` (CPU) | Fila de tarefas paralela |
| Áudio de prévia | `cpal` (núcleo) | Reprodução com baixa latência e seek instantâneo |
| i18n | **Project Fluent** (`fluent-rs` no núcleo, `@fluent/bundle` na UI) | Plurais e gêneros gramaticais corretos; mesmos arquivos `.ftl` nos dois lados |
| Serialização | `serde` + TOML (arquivo da área de trabalho) / JSON (IPC) | Legível por humanos e versionável |

**Alternativa avaliada:** UI 100% Rust (Dioxus ou Slint). Descartada no MVP pela maturidade menor em tabelas virtualizadas, drag-and-drop complexo e animações; a separação núcleo/UI permite revisitar a decisão sem reescrever o núcleo.

---

## 4. Arquitetura

### 4.1 Visão geral

```
┌──────────────────────────────── UI (Svelte + TS) ────────────────────────────────┐
│  Início · Biblioteca · Garimpo · Conversão · Exportação · Gêneros · Ajustes      │
│  Stores reativas ◄──── eventos (progresso, sugestões, mudanças) ────┐            │
└───────────────┬──────────────────────────────────────────────────────┼───────────┘
                │ comandos Tauri (IPC tipado, gerado via `specta`)     │
┌───────────────▼──────────────────────────────────────────────────────┴───────────┐
│ djpro-app (crate Tauri): comandos, eventos, janela, associação de arquivo        │
├──────────────────────────────────────────────────────────────────────────────────┤
│ djpro-core                                                                        │
│  ├─ workspace   (abrir/salvar .djpro, migrações de config)                        │
│  ├─ library     (repositório de faixas, consultas, filtros, histórico/undo)       │
│  ├─ scanner     (varredura, hash, detecção de duplicatas, watcher)                │
│  ├─ jobs        (fila de tarefas com prioridade, cancelamento, progresso)         │
│  ├─ modules     (registro de módulos de automação + sugestões)                    │
│  ├─ convert     (pipeline decode → resample → encode → tags)                      │
│  ├─ export      (motor de templates de pasta/nome, plano de cópia, execução)      │
│  └─ i18n        (carregamento Fluent, formatação de números/datas)                │
├──────────────────────────────────────────────────────────────────────────────────┤
│ djpro-audio (decode, playback, waveform)   djpro-tags (lofty + normalizações)     │
│ djpro-analysis (BPM, tom, loudness)         djpro-integrations (rekordbox, ...)   │
│ djpro-db (schema SQLite, migrações)                                               │
└──────────────────────────────────────────────────────────────────────────────────┘
```

### 4.2 Organização do repositório

```
djpro/
├─ Cargo.toml                 # workspace
├─ crates/
│  ├─ djpro-core/
│  ├─ djpro-db/
│  ├─ djpro-audio/
│  ├─ djpro-tags/
│  ├─ djpro-analysis/
│  ├─ djpro-modules/          # trait Module + módulos embutidos
│  ├─ djpro-integrations/     # rekordbox/, serato/, virtualdj/, engine/
│  └─ djpro-cli/              # CLI headless (testes, automação, CI)
├─ app/
│  ├─ src-tauri/              # crate djpro-app
│  └─ ui/                     # Svelte
│     ├─ src/lib/components/
│     ├─ src/lib/illustrations/   # SVGs animáveis (pastas, conversão, etc.)
│     └─ src/lib/themes/
├─ locales/
│  └─ pt-BR/*.ftl
└─ docs/
```

O `djpro-cli` garante que toda funcionalidade do núcleo seja usável e testável sem interface (ex.: `djpro scan`, `djpro convert --preset xdj`, `djpro export`).

### 4.3 Fila de tarefas (jobs)

Toda operação longa (escanear, analisar, converter, exportar, gravar tags) é um **Job**:

- Prioridades: `Interativo` (ex.: analisar a faixa visível no Garimpo) > `Primeiro plano` > `Segundo plano`.
- Paralelismo configurável (padrão: núcleos − 1 para CPU; 4 para I/O).
- Cancelável, pausável, com progresso por item e total.
- Persistido no banco: se o app fechar no meio, ao reabrir oferece "Retomar".
- Painel de tarefas na barra inferior (estilo DAW) com ETA.

### 4.4 Histórico de modificações e desfazer

Requisito central: **o DJ pode desfazer qualquer coisa, a qualquer momento, em qualquer tela**, e consultar o histórico completo de cada arquivo se algo der muito errado. O desfazer do dia a dia é imediato (`Ctrl+Z`); a consulta do histórico fica escondida num menu discreto, porque só é usada em emergências.

#### 4.4.1 O que entra no histórico

Toda operação que muda estado é registrada como uma **ação** (um lote atômico, que pode conter milhares de alterações individuais):

| Tipo | Exemplos | Como desfaz |
|---|---|---|
| Metadados | editar título, estrelas, BPM, capa; edição em massa; localizar e substituir; aceitar sugestões de um módulo | Restaura os valores antigos no banco (e nas tags do arquivo, se já tiverem sido gravadas) |
| Gêneros | criar, renomear, mesclar, excluir, mudar favoritos | Restaura o gênero e o vínculo de cada faixa afetada |
| Decisões no Garimpo | nota, gênero, "marcar para remover" | Cada faixa decidida é uma ação |
| Gravação de tags | "Gravar tags (37)" | Regrava as tags anteriores (guardadas antes da gravação) |
| Operações em arquivos | converter, exportar, mover, renomear no lugar, mandar para a lixeira | Usa o diário de arquivos (§4.4.4): apaga arquivos criados, move de volta, restaura da lixeira/backup |
| Cue points e beatgrid | criar, mover, apagar, renomear ou recolorir cue/loop; ajustar beatgrid | Restaura a posição e os dados anteriores |
| Organização | playlists, listas inteligentes, remover faixa da biblioteca | Restaura o registro |
| Configuração da área de trabalho | modelo de exportação, preset de conversão, políticas de módulo | Restaura a configuração anterior do `.djpro` |

Cada ação guarda: id, data/hora, descrição legível (via i18n, ex.: *"Gênero alterado para Tech House em 12 faixas"*), origem (`usuário`, `módulo:bpm`, `integração:rekordbox`, `garimpo`), tela onde ocorreu e a lista de alterações (`entidade, campo, valor antigo, valor novo`).

#### 4.4.2 Desfazer e refazer (uso diário)

- `Ctrl+Z` / `Ctrl+Shift+Z` (`Cmd` no macOS; gesto de "desfazer" no celular) funcionam **em todas as telas**: biblioteca, inspetor, Garimpo, gêneros, exportação, conversão, ajustes.
- Pilha **global por área de trabalho** e **persistente**: fechar e reabrir o app não perde o desfazer.
- Desfazer uma ação feita por um módulo automático ou por um job em lote desfaz o lote inteiro em um passo.
- Ao desfazer, aparece uma notificação discreta: *"Desfeito: BPM detectado em 340 faixas"* `[Refazer]`.
- Ações em arquivos (converter, exportar, mover) que ainda estão rodando são **canceladas** em vez de desfeitas; o que já foi feito é revertido pelo diário.
- Se desfazer não for possível por completo (ex.: o arquivo foi apagado fora do app, o pendrive de destino foi removido), o app explica o que não pôde ser revertido e reverte o resto. Nunca falha em silêncio.
- Desfazer uma ação antiga com ações mais novas por cima: permitido no painel de histórico (§4.4.3), com aviso se um campo foi alterado de novo depois. Nesse caso o usuário escolhe "desfazer só esta ação" ou "voltar tudo até aqui".

#### 4.4.3 Histórico (menu escondido, para emergências)

Não fica na tela principal. Acessos:

- Menu `⋯` (ou **Editar › Histórico…**), atalho `Ctrl+Alt+H` → **Histórico da área de trabalho**: linha do tempo de todas as ações, com busca e filtros por data, tipo, origem e faixa.
- Clique direito em uma faixa › **Histórico do arquivo** → linha do tempo só daquela faixa, incluindo conversões e cópias derivadas (o MP3 gerado a partir do WAV aparece ligado ao original).

```
┌─ Histórico do arquivo ─ Fisher - Losing It.wav ─────────────────┐
│ 27/11 21:42  Garimpo        Nota: ★★★ → ★★★★          [Desfazer]│
│ 27/11 21:42  Garimpo        Gênero: — → Tech House    [Desfazer]│
│ 27/11 20:15  módulo:bpm     BPM: — → 125              [Desfazer]│
│ 27/11 20:10  Conversão      Criado Losing It.mp3      [Desfazer]│
│ 27/11 20:03  Edição em massa Título: "Losing It (Original Mix)"│
│                             → "Losing It"             [Desfazer]│
│ 27/11 20:01  Escaneamento   Importado (tags originais)          │
│                                                                 │
│ [Restaurar tags originais]        [Voltar o arquivo para 27/11 20:10] │
└─────────────────────────────────────────────────────────────────┘
```

Ações disponíveis no painel:

- **Desfazer** uma ação específica (com a regra de conflito de §4.4.2).
- **Voltar até aqui**: reverte todas as ações posteriores a um ponto (da área de trabalho inteira ou só de um arquivo).
- **Restaurar tags originais**: volta o arquivo ao estado em que estava no primeiro escaneamento.
- **Comparar**: mostra lado a lado o estado de um arquivo em dois momentos.
- **Exportar histórico** (CSV/JSON) para auditoria ou suporte.

#### 4.4.4 Diário de operações em arquivos

Para que operações de disco sejam reversíveis:

- Antes de executar, cada operação é gravada no diário (`file_op`) com o estado "planejada"; depois, "concluída". Isso também permite recuperar após um crash no meio de um lote.
- **Nada é apagado de verdade pelo app.** "Excluir" manda para a lixeira do SO (`trash` crate) e registra o caminho; "substituir" move o arquivo antigo para `Nome.djpro.d/backup/` antes.
- Arquivos criados pelo app (conversões, exportações) são registrados com hash; desfazer só os apaga se o hash ainda bater, ou seja, se ninguém os modificou desde então.
- Antes da primeira gravação de tags em um arquivo, o bloco de tags original é salvo (`original_tags`); antes de cada gravação seguinte, o estado anterior fica no `change_log`.

#### 4.4.5 Retenção e espaço

- Histórico de metadados: mantido indefinidamente por padrão (é pequeno: texto no SQLite).
- Backups de arquivos substituídos em `backup/`: mantidos por 30 dias ou até um limite de espaço (padrão 5 GB), configurável em Ajustes › Histórico. O app avisa antes de descartar backups e mostra quanto espaço usam.
- Ações com mais de N dias podem ser **compactadas** (mantém o resultado final e o estado original de cada arquivo, descarta passos intermediários) — sempre opcional.
- **Limitação:** alterações feitas fora do DJPro (em outro programa) não estão no histórico; no próximo escaneamento elas aparecem como uma ação do tipo *"Alteração externa detectada"*, para que pelo menos fique registrado o antes e o depois.

As alterações de metadados ficam no banco até o usuário **gravar nos arquivos** (automático ou manual, configurável) — ver §10.6.

---

## 5. Área de trabalho (arquivo `.djpro`)

### 5.1 Conceito

Uma **área de trabalho** representa um projeto de organização: quais pastas de origem, como converter, como exportar, quais gêneros, qual tema. É salva como um arquivo `Nome.djpro`:

- **Contém apenas configuração** (TOML legível), nunca áudio.
- **Associado ao programa**: duplo clique abre o DJPro com aquela área (associação registrada pelo instalador em cada SO; ícone próprio).
- Portátil: caminhos de pastas guardados de forma **relativa ao arquivo** quando possível, e absolutos como fallback.
- Ao lado, uma pasta oculta de cache **reconstruível**: `Nome.djpro.d/` contendo `library.db` (índice, análises, waveforms, histórico) e `artwork/` (miniaturas). Apagá-la não perde nada essencial além de análises/histórico ainda não gravados — o app avisa e oferece rescan.

> Por que separar? O `.djpro` fica pequeno, versionável e fácil de compartilhar/copiar; o cache pode crescer sem poluir o arquivo de projeto.

### 5.2 Exemplo de conteúdo

```toml
[workspace]
format_version = 1
name = "Sets 2026"
created_at = "2026-11-27T20:00:00-03:00"
locale = "pt-BR"
theme = "estudio-escuro"

[[sources]]
path = "../Musicas"          # relativo ao .djpro
absolute_hint = "D:/Musicas"
recursive = true
include_ext = ["wav","aiff","aif","flac","mp3","m4a","ogg"]
exclude_globs = ["**/_lixo/**"]

[conversion]
preset = "xdj-mp3-320"
apply_to = ["wav", "aiff"]   # padrão: só WAV; AIFF opcional
keep_original = true

[export]
destination = "E:/PIONEER_USB/Musicas"
folder_template = ["{genero}", "{faixa_bpm:10}"]
file_template = "{bpm} - {artista} - {titulo}"
on_conflict = "sufixo"       # sufixo | pular | substituir

[genres]
favorites = ["House", "Tech House", "Techno", "Funk", "Afro House"]

[modules]
bpm = { enabled = true, auto_apply_threshold = 0.90, range = [70, 180] }
genre = { enabled = true, auto_apply_threshold = 1.01 }  # >1 = nunca aplicar sozinho
filename_parser = { enabled = true }

[integrations.rekordbox]
enabled = true
mode = "xml"
xml_path = "../rekordbox.xml"
```

### 5.3 Regras

- Versão de formato + migrações automáticas (com backup `Nome.djpro.bak`).
- Gravação atômica (escreve em temporário e renomeia).
- Lista de "Áreas recentes" na tela inicial (guardada no diretório de config do usuário, não no `.djpro`).
- Se o `.djpro` for aberto em outro computador e as pastas não existirem, uma tela de **"Reconectar pastas"** pede a nova localização, preservando o cache por hash de conteúdo.

---

## 6. Fluxo de primeira execução

Assistente em etapas, com barra de progresso no topo e ilustração grande em cada passo. Pode ser revisitado depois em Ajustes.

```
 ●───────○───────○───────○
 Área   Pasta  Escanear  Próximos passos
```

### 6.1 Tela inicial (sem área aberta)

```
┌──────────────────────────────────────────────────────────────────┐
│                         [logo DJPro]                             │
│                                                                  │
│   ┌──────────────────────┐   ┌──────────────────────┐            │
│   │   [ilustr.: pasta +] │   │  [ilustr.: arquivo]  │            │
│   │  Nova área de        │   │  Abrir área          │            │
│   │  trabalho            │   │  existente           │            │
│   └──────────────────────┘   └──────────────────────┘            │
│                                                                  │
│   Recentes                                                       │
│   ▸ Sets 2026          D:/DJ/Sets 2026.djpro      há 2 dias      │
│   ▸ Casamento Ana      D:/DJ/Casamento.djpro      há 1 semana    │
└──────────────────────────────────────────────────────────────────┘
```

### 6.2 Passo 1 — Criar área de trabalho

- Campo **Nome** + botão **Salvar em…** (diálogo nativo de salvar, extensão `.djpro`).
- Mini ilustração mostrando: `📄 Sets 2026.djpro  ← suas configurações (não guarda músicas)`.

### 6.3 Passo 2 — Escolher a pasta de músicas

- Diálogo nativo de pasta, ou **arrastar uma pasta** para a área tracejada.
- Opção "Incluir subpastas" (ligada por padrão).
- Possível adicionar mais de uma pasta.
- Prévia rápida (antes do scan completo): contagem estimada de arquivos de áudio e tamanho total.

### 6.4 Passo 3 — Escanear

- Animação de varredura (ondas passando por ícones de pasta), contadores ao vivo: arquivos encontrados, por formato, tamanho.
- Pode ser executado em segundo plano: botão "Continuar enquanto escaneia".

### 6.5 Passo 4 — Resultado e próximos passos

```
┌──────────────────────────────────────────────────────────────────┐
│                   2.847 músicas encontradas                      │
│                                                                  │
│   WAV ███████████░░░░░░░  1.204     MP3 ██████████░░░░  1.390    │
│   FLAC ██░░░░░░░░░░░░░░░    188     AIFF █░░░░░░░░░░░░     65    │
│                                                                  │
│   ⚠ 37 sem artista   ⚠ 912 sem gênero   ⚠ 2.100 sem BPM          │
│   ⧉ 14 possíveis duplicatas                                      │
│                                                                  │
│   O que deseja fazer?                                            │
│   ┌────────────────┐ ┌────────────────┐ ┌────────────────┐       │
│   │ [WAV→MP3]      │ │ [♪ ondas]      │ │ [cards]        │       │
│   │ Converter      │ │ Analisar BPM   │ │ Classificar    │       │
│   │ 1.204 WAV →    │ │ 2.100 faixas   │ │ (Garimpo)      │       │
│   │ MP3 320 (XDJ)  │ │                │ │                │       │
│   └────────────────┘ └────────────────┘ └────────────────┘       │
│                        [ Ir para a biblioteca ]                  │
└──────────────────────────────────────────────────────────────────┘
```

- O cartão **Converter** vem pré-selecionado com o preset padrão: *todas as WAV → MP3 320 kbps CBR (compatível com XDJ)*.
- Os avisos (⚠) são clicáveis e abrem a biblioteca já filtrada.

---

## 7. Escaneamento, assinatura, duplicatas e similaridade

### 7.1 Funcionamento

1. Varredura paralela (`jwalk`) das fontes, respeitando extensões e exclusões.
2. Para cada arquivo: tamanho, data de modificação, leitura de tags (`lofty`), duração e propriedades de áudio (sample rate, bit depth, canais, bitrate, codec).
3. **Identidade rápida:** `quick_hash` = hash xxh3 de amostras do arquivo (início/meio/fim + tamanho), calculado na hora, sem decodificar. Serve para o rescan e para encontrar arquivos movidos ou renomeados. A assinatura completa (§7.4) é calculada logo depois, em segundo plano.
4. Extração de capa embutida → miniatura (256 px, WebP) no cache.
5. Persistência em lote no SQLite (transações de 500 itens).
6. Enfileira automaticamente módulos marcados como "ao importar" (ex.: parser de nome de arquivo, waveform).

### 7.2 Atualização incremental

- Rescan compara `(caminho, tamanho, mtime)`; só relê o que mudou.
- Watcher (`notify`) opcional enquanto o app está aberto: arquivos novos aparecem com selo **NOVO**.
- Arquivos removidos ficam como "ausentes" (não apagados do banco) até o usuário limpar.

### 7.3 Saúde da biblioteca

Painel com contadores clicáveis: sem artista, sem título, sem gênero, sem BPM, sem capa, sem nota, duplicatas, arquivos corrompidos (falha ao decodificar), bitrate baixo (< 256 kbps), sample rate incompatível com o equipamento alvo.

### 7.4 Assinatura da faixa

Cada faixa recebe uma **assinatura** em camadas. Cada camada responde uma pergunta diferente, da mais exata para a mais tolerante:

| Camada | O que é | Pergunta que responde | Resiste a |
|---|---|---|---|
| `file_hash` | BLAKE3 de todos os bytes do arquivo | "É exatamente o mesmo arquivo?" | Renomear, mover |
| `audio_hash` | BLAKE3 das amostras PCM decodificadas (ignora tags e capa) | "É o mesmo áudio, só com tags diferentes?" | Editar tags, trocar capa, mudar container sem recodificar (ex.: WAV ↔ AIFF do mesmo PCM) |
| `fingerprint` | Impressão digital acústica da faixa inteira (estilo Chromaprint, `rusty-chromaprint`, mono 11 kHz) | "É a mesma música, mesmo em outro formato ou qualidade?" | Conversão (WAV → MP3), bitrate, sample rate, pequenos cortes de silêncio, pequenas diferenças de volume |
| `embedding` | Vetor numérico do "som" da faixa (§7.6) | "Que faixas soam parecido?" | — (é para similaridade, não para duplicatas) |

Regras:

- As camadas `audio_hash` e `fingerprint` exigem decodificar o áudio. Elas são calculadas **no mesmo passe de decodificação** dos outros módulos (BPM, waveform) para não ler o arquivo duas vezes (§13.2).
- A assinatura é implementada como o módulo `signature` (§13), com versão. Se o algoritmo mudar, dá para recalcular só as faixas da versão antiga.
- **Identidade estável:** o `audio_hash` é o que liga a faixa ao seu histórico (§4.4) e às análises. Se o DJ mover, renomear ou editar as tags de um arquivo fora do app, o DJPro reconhece que é a mesma faixa e não perde notas, gênero, histórico nem análises.
- **Gravação (recording):** arquivos cuja fingerprint coincide no nível "Mesma música" (§7.5) pertencem à mesma **gravação**. Exemplo: o WAV original, o MP3 320 convertido a partir dele e um MP3 baixado de outra loja. A gravação tem uma **linha do tempo canônica**, e cada arquivo guarda o seu deslocamento (`offset`) em relação a ela, calculado pelo alinhamento das fingerprints e refinado por correlação cruzada dos transientes (precisão ≤ 5 ms). O deslocamento compensa o atraso do codificador MP3, silêncio a mais ou a menos no começo e diferenças de sample rate. Cue points, loops e beatgrid ficam ligados à gravação, não ao arquivo (§10.7).
- **Versões diferentes não são a mesma gravação.** Uma *Extended Mix* e uma *Radio Edit* têm estruturas diferentes e cada uma tem os próprios cues. É possível copiar cues de uma versão para a outra: o app leva só os cues que caem nos trechos que coincidem e mostra o resultado para o DJ revisar.
- **Assinatura gravada no arquivo (opcional, desligada por padrão):** salva um identificador curto numa tag própria (`TXXX:DJPRO_ID` em ID3, campo equivalente em outros formatos). Assim, a faixa é reconhecida até em outra área de trabalho ou em outro computador, sem precisar recalcular nada.

### 7.5 Central de duplicatas

Acesso pelo painel de saúde (⧉ *N possíveis duplicatas*), pela navegação lateral e pelo clique direito numa faixa › **Mostrar duplicatas**. A busca cobre **todas as pastas** da área de trabalho, inclusive subpastas e fontes diferentes.

**Níveis de duplicata** (cada grupo mostra o nível com um selo):

| Nível | Critério | Selo | Ação sugerida |
|---|---|---|---|
| Arquivo idêntico | mesmo `file_hash` | 🟥 Idêntico | Manter um, mandar o resto para a lixeira |
| Mesmo áudio | mesmo `audio_hash`, tags diferentes | 🟧 Mesmo áudio | Juntar as tags e manter um |
| Mesma música | `fingerprint` coincide em ≥ 90% da duração | 🟨 Mesma música | Manter a de melhor qualidade |
| Possível versão | fingerprint coincide em parte (ex.: *Radio Edit* × *Extended Mix*) ou artista e título iguais com áudio diferente | ⬜ Versão? | Só avisar; versões costumam ser intencionais |

**Tela de um grupo**

```
┌─ Duplicatas ─ 14 grupos · 31 arquivos · 2,1 GB recuperáveis ──────────────┐
│ 🟨 Mesma música — Fisher · Losing It                                       │
│  ┌───┬────────────────────────────────┬──────────┬───────┬──────┬───────┐ │
│  │ ✓ │ D:/Musicas/House/Losing It.wav │ WAV 1411 │ ★★★★  │ Tech │ ⭐ Mant│ │
│  │   │ D:/Downloads/fisher-losing.mp3 │ MP3 320  │ —     │ —    │ Lixeira│ │
│  │   │ D:/Packs/2019/Losing It.mp3    │ MP3 192  │ ★★    │ House│ Lixeira│ │
│  └───┴────────────────────────────────┴──────────┴───────┴──────┴───────┘ │
│  ▶ comparar áudio (A/B alinhado)   [✓] Juntar metadados na faixa mantida  │
│                           [Ignorar grupo]   [Resolver]                    │
│                                         [Resolver todos com a regra ▾]    │
└───────────────────────────────────────────────────────────────────────────┘
```

- **Qual manter:** o app escolhe sozinho por uma regra configurável. A regra padrão, na ordem, é: melhor qualidade (WAV/AIFF/FLAC > MP3 320 > menor), depois a que está na coleção do Rekordbox, depois a que tem mais metadados, depois a mais antiga. O DJ pode trocar a escolha com um clique.
- **Juntar metadados:** antes de descartar as cópias, nota, gênero, capa e comentários que só existem nelas passam para a faixa mantida. Quando há conflito (duas notas diferentes), o app pergunta.
- **Comparar A/B:** toca as versões alinhadas pela fingerprint, alternando com uma tecla, para ouvir a diferença de qualidade.
- **Resolver em lote:** aplica a regra a todos os grupos de um nível (ex.: todos os "Idênticos") de uma vez, com prévia antes.
- Nada é apagado: as cópias vão para a lixeira do SO, e tudo fica no histórico com desfazer (§4.4). Playlists e vínculos com integrações que apontavam para a cópia passam a apontar para a faixa mantida.
- "Ignorar grupo" grava a decisão, para o grupo não voltar a aparecer.

**Verificar antes de importar:** arrastar uma pasta nova (um pack, os downloads) para **Verificar pasta** compara os arquivos dela com a biblioteca *sem importar*. O resultado é algo como *"120 arquivos: 41 já estão na biblioteca, 6 em qualidade melhor que a sua, 73 novos"*, com a opção de importar só os novos e os de qualidade melhor.

**Na conversão e na exportação:** antes de converter, o app avisa se já existe um MP3 daquela música (evita gerar outra cópia). Na exportação, ele impede que a mesma música entre duas vezes no destino.

### 7.6 Similaridade entre faixas

Objetivo: encontrar faixas que **soam parecido** para ajudar a classificar, montar sets e redescobrir músicas esquecidas na biblioteca.

**Como é calculada**

A similaridade combina dois tipos de informação:

- **Embedding de áudio:** um vetor de 128 a 256 números gerado por um modelo ONNX de áudio, que representa timbre, textura e estilo. É calculado uma vez por faixa e guardado no banco.
- **Características musicais** vindas dos outros módulos: BPM, tom (compatibilidade harmônica pela roda Camelot), energia, loudness e densidade rítmica.

A pontuação final é uma soma ponderada dessas dimensões. O DJ ajusta os pesos com controles deslizantes simples:

```
Parecida em:  Som/timbre  ━━━━━━━━●━━  Ritmo/BPM ━━━━●━━━━━━
              Tom (harmonia) ━━━●━━━━━━  Energia ━━━━━●━━━━━
```

No MVP, antes do modelo de embedding existir, a similaridade usa só as características musicais e estatísticas simples de timbre (MFCC). O resultado é pior, mas já é útil.

**Onde aparece**

- **Inspetor e Garimpo:** um painel *"Parecidas"* com as 10 faixas mais próximas, cada uma com a explicação do porquê (*"timbre 86% · 126 BPM · tom compatível 8A→9A"*), prévia ao passar o mouse e arrastar para uma playlist.
- **Buscar parecidas:** selecionar 1 a N faixas › *Encontrar parecidas*. O resultado vira uma lista que pode ser salva como lista inteligente.
- **Próxima faixa:** a mesma busca, mas filtrando por BPM dentro de ±X% e tom harmonicamente compatível. Ajuda a montar sets.
- **Sugestão de gênero:** o módulo de gênero usa as faixas mais parecidas que o DJ **já classificou** para sugerir o gênero (kNN, §13.3). É isso que faz a sugestão aprender o vocabulário de gêneros de cada DJ.
- **Mapa da biblioteca (v2):** um gráfico 2D (projeção UMAP) em que cada ponto é uma faixa, colorida por gênero. Grupos próximos soam parecido. Dá para selecionar uma região com o laço e ouvir as faixas passando o mouse. Serve para achar faixas com o gênero errado (um ponto "House" no meio do grupo "Techno").

**Desempenho**

- Os vetores ficam no SQLite (BLOB, `f16` para ocupar menos espaço) e são carregados num índice em memória ao abrir a área de trabalho.
- Até ~50 mil faixas, a busca compara com todas as faixas usando instruções SIMD. Acima disso, usa um índice aproximado HNSW (`hnsw_rs` ou `instant-distance`).
- Meta: resposta em < 50 ms para "10 parecidas" numa biblioteca de 100 mil faixas.

### 7.7 Privacidade da assinatura

Assinaturas, fingerprints e embeddings ficam **só na máquina do usuário**. Consultar bases externas pela fingerprint (ex.: AcoustID, para identificar faixas sem metadados) será um módulo online futuro, opcional e desligado por padrão (§13.3).

### 7.8 Relocalização de arquivos (infraestrutura; interface futura)

A assinatura deve permitir **reencontrar arquivos perdidos ou movidos**. Isso serve para corrigir bibliotecas quebradas, migrar de um computador ou dispositivo para outro e trocar de HD ou pendrive. Neste momento o foco é **deixar o núcleo preparado**. A interface dedicada fica para depois. Por enquanto, a interface usa só o que já existe: a tela "Reconectar pastas" (§5.3) e o status "ausente" das faixas (§7.2).

**Princípios do núcleo**

1. **Nenhum dado depende do caminho do arquivo.** Metadados, nota, gênero, cues, histórico, análises e playlists se ligam à faixa pela assinatura (`audio_hash`) e à gravação. O caminho é só o "endereço atual", que pode mudar ou ficar vazio (faixa ausente) sem perder nada.
2. **Caminhos guardados em duas partes:** raiz da fonte + caminho relativo. Trocar a raiz (ex.: `D:/Musicas` → `/Volumes/HD/Musicas`, ou a letra da unidade mudou) corrige milhares de faixas de uma vez, sem buscar arquivo por arquivo.
3. **Busca por camadas, da mais barata para a mais cara**, em pastas que o usuário indicar:
   1. mesmo caminho relativo sob outra raiz;
   2. mesmo nome de arquivo e tamanho;
   3. `quick_hash`;
   4. `file_hash`;
   5. `audio_hash` (o arquivo teve as tags editadas);
   6. `fingerprint` (o arquivo foi convertido ou trocado por outra qualidade). Nesse caso a faixa é religada à gravação e os cues são remapeados pelo deslocamento.

   Cada candidato volta com o nível de confiança e o motivo. Correspondências exatas (camadas 1 a 5) podem ser aplicadas automaticamente. Correspondências por fingerprint pedem confirmação.
4. **Índice reverso** em `quick_hash`, `file_hash`, `audio_hash` e nas fingerprints. Assim, varrer uma pasta grande para relocalizar é uma comparação rápida, e não uma busca por faixa.
5. **Toda religação é uma ação no histórico** (§4.4) e pode ser desfeita.

**API do núcleo (já no MVP)**

```rust
pub trait Relocator {
    /// Procura candidatos para faixas ausentes (ou para uma lista específica) nas raízes indicadas.
    fn locate(&self, tracks: &[TrackId], search_roots: &[PathBuf], opts: LocateOptions)
        -> Job<Vec<RelocateCandidate>>;
    /// Troca a raiz de uma fonte, revalida por quick_hash e marca o que não bateu.
    fn remap_source(&self, source: SourceId, new_root: &Path) -> Job<RemapReport>;
    /// Aplica correspondências escolhidas (gera uma ação no histórico).
    fn relink(&self, matches: &[(TrackId, PathBuf)]) -> Result<ActionId>;
}

pub struct RelocateCandidate {
    pub track: TrackId,
    pub path: PathBuf,
    pub level: MatchLevel,   // RelPath | NameSize | QuickHash | FileHash | AudioHash | Fingerprint
    pub confidence: f32,
    pub offset_ms: Option<i32>, // quando o arquivo é de outra fonte/qualidade
}
```

Comandos na CLI: `djpro relink --roots E:/ F:/Musicas` e `djpro remap-source <fonte> <nova-raiz>`.

**Migração entre dispositivos (preparação)**

- **Manifesto portátil** (`djpro export-manifest`): um arquivo JSON/MessagePack com assinaturas, metadados, cues, gêneros, playlists e histórico resumido, **sem áudio** e sem caminhos absolutos. Em outro computador ou SO, importar o manifesto e apontar as pastas reconstrói a biblioteca casando os arquivos pela assinatura.
- O mesmo mecanismo vai servir no futuro para **corrigir bibliotecas de outros softwares**: importar um `rekordbox.xml` com caminhos quebrados, relocalizar pela assinatura e gerar o XML corrigido (§14).
- Fica previsto para o futuro: um assistente visual de "Faixas perdidas", monitoramento de discos externos (reconhecer o pendrive pelo volume e pelas assinaturas, mesmo com outra letra de unidade) e a sincronização com o celular.

---

## 8. Conversão de áudio

### 8.1 Presets

| Preset | Saída | Uso |
|---|---|---|
| **Compatível XDJ (padrão)** | MP3 320 kbps CBR, 44,1 kHz, estéreo, ID3v2.3, capa JPEG ≤ 800 px | XDJ/CDJ antigos e máximo de compatibilidade |
| AIFF 16-bit 44,1 kHz | AIFF + ID3 | Qualidade sem perdas compatível com Rekordbox/CDJ |
| FLAC | FLAC nível 5 | Arquivamento |
| Personalizado | formato, bitrate, sample rate, bit depth, modo de capa | Avançado |

Regra do padrão: **origem = todas as faixas WAV**; demais formatos ficam desmarcados (AIFF/FLAC podem ser incluídos com um clique).

### 8.2 Tela de conversão (ilustrada)

```
┌──────────────────────────────────────────────────────────────────┐
│   [ícone WAV]  1.204 faixas  ──────▶  [ícone MP3] 320 kbps       │
│     15,2 GB                  ~6,8 GB economizados   ~8,4 GB      │
│                                                                  │
│   Origem:  [✓ WAV] [ AIFF] [ FLAC] [ Somente selecionadas]       │
│   Preset:  [ Compatível XDJ ▾ ]                                  │
│                                                                  │
│   Onde salvar?                                                   │
│   (•) [ilustr.] Ao lado do original    Musica.wav → Musica.mp3   │
│   ( ) [ilustr.] Pasta separada         D:/Convertidas/…          │
│   ( ) [ilustr.] Direto na exportação   (usa o modelo de pastas)  │
│                                                                  │
│   Original:  (•) Manter   ( ) Mover para lixeira após sucesso    │
│                                                                  │
│                         [ Converter 1.204 faixas ]               │
└──────────────────────────────────────────────────────────────────┘
```

### 8.3 Pipeline

`decode (symphonia) → downmix/upmix se necessário → resample (rubato) se ≠ 44,1 kHz → dither (se reduzir bit depth) → encode (LAME) → gravar tags e capa (lofty) → verificar (decodifica o resultado e compara duração)`.

- Metadados, nota, gênero, BPM, tom e comentários são copiados para o arquivo novo.
- A faixa convertida é registrada no banco como **versão** da original (relação `derived_from`), para que integrações apontem para o arquivo certo.
- Falhas não interrompem o lote; relatório final com "Tentar novamente".

---

## 9. Configuração de exportação

Objetivo: o usuário monta visualmente **onde** e **com que nome** cada faixa será salva, vendo o resultado com suas próprias músicas antes de executar.

### 9.1 Estrutura de pastas (blocos arrastáveis)

```
┌─ Estrutura de pastas ────────────────────────────────────────────┐
│  Blocos disponíveis:                                             │
│  [🎵 Gênero] [♩ Faixa de BPM] [👤 Artista] [★ Nota] [🔑 Tom]      │
│  [📅 Ano] [⚡ Energia] [🏷 Playlist] [📁 Pasta original] [Texto]   │
│                                                                  │
│  Arraste para montar os níveis:                                  │
│  📁 Destino                                                      │
│   └─ 📁 [🎵 Gênero      ⋮⋮ ✕]                                     │
│       └─ 📁 [♩ BPM 10 em 10 ⋮⋮ ✕]                                 │
│           └─ 🎵 arquivo                                          │
│                                                                  │
│  Atalhos: [Tudo em uma pasta] [Por gênero] [Por BPM] [Gênero/BPM]│
└──────────────────────────────────────────────────────────────────┘
```

- Cada bloco tem configuração própria em um popover: ex. Faixa de BPM → tamanho do intervalo (5/10/20) e formato (`120-129` ou `120 BPM`); Gênero → o que fazer com faixas sem gênero (pasta "Sem gênero").
- **Tudo em uma pasta** = nenhum nível.

### 9.2 Nome do arquivo (tokens arrastáveis)

```
┌─ Nome do arquivo ────────────────────────────────────────────────┐
│  Tokens: [BPM] [Gênero] [Artista] [Título] [Tom] [Nota] [Ano]    │
│          [Remix/Versão] [Separador ▾] [Texto livre]              │
│                                                                  │
│  ┌──────────────────────────────────────────────────────────┐    │
│  │ [BPM] [ - ] [Artista] [ - ] [Título]                   .mp3│    │
│  └──────────────────────────────────────────────────────────┘    │
│                                                                  │
│  Exemplo:  128 - Fisher - Losing It.mp3                          │
└──────────────────────────────────────────────────────────────────┘
```

- Opções por token: BPM com zero à esquerda (`098`), arredondado ou com decimal; Tom em notação musical ou Camelot (`8A`); Gênero abreviado.
- Limpeza automática de caracteres inválidos por SO e por sistema de arquivos do destino (FAT32/exFAT em pendrives), limite de tamanho de caminho, normalização Unicode (NFC).

### 9.3 Prévia ao vivo

Painel à direita, sempre visível, mostrando uma **árvore de pastas real** gerada com amostras da biblioteca (ou com as faixas selecionadas):

```
📁 PIONEER_USB/Musicas                         2.847 faixas · 21,3 GB
 ├─ 📁 House                                   612
 │   ├─ 📁 120-129                             498
 │   │   ├─ 🎵 124 - Purple Disco Machine - Hypnotized.mp3
 │   │   └─ … +497
 │   └─ 📁 130-139                             114
 ├─ 📁 Techno                                  431
 └─ 📁 Sem gênero  ⚠                           912   [Classificar agora]
```

- Atualiza a cada alteração (< 100 ms; calculado no núcleo sobre o banco).
- Destaca conflitos de nome (⚠), caminhos longos demais e espaço insuficiente no destino.
- Alternar entre **Árvore** e **Lista de exemplo** (antes → depois).

### 9.4 Execução

- Gera um **plano** (lista de operações copiar/converter) → mostra resumo → executa como job.
- Modos: copiar (padrão), mover, apenas renomear no lugar (avançado, com confirmação).
- Exportação incremental: na segunda vez, só copia o que mudou.
- Opcional: gerar/atualizar a coleção do Rekordbox ao final (§14).
- Perfis de exportação salvos na área de trabalho (ex.: "Pendrive XDJ", "Backup HD").

---

## 10. Gerenciamento de metadados

### 10.1 Layout da biblioteca

```
┌─────────────┬──────────────────────────────────────────────┬──────────────┐
│ NAVEGAÇÃO   │ [🔍 Buscar…]  Filtros: [Gênero▾][BPM 120–130][★≥3] │ INSPETOR     │
│ Biblioteca  │──────────────────────────────────────────────│ [capa 240px] │
│ ▸ Todas     │ ☐ ▶ Capa Artista   Título    Gênero  BPM Tom ★│ Artista      │
│ ▸ Novas     │ ☑ ▶ [■] Fisher     Losing It House   125 8A ★★★│ Título       │
│ ▸ Sem gênero│ ☑ ▶ [■] Mochakk    Jealous   Tech H. 128 5A ★★ │ Gênero  [▾]  │
│ ▸ Sem BPM   │ ☐ ▶ [■] …                                     │ BPM [128][⟳] │
│ Gêneros     │                                               │ ★★★★☆        │
│ ▸ House     │                                               │ Sugestões ✨ │
│ ▸ Techno    │                                               │ Gênero: Tech │
│ Pastas      │                                               │ House 87% [✓]│
│ Playlists   │                                               │              │
├─────────────┴──────────────────────────────────────────────┴──────────────┤
│ ▶ ▮▮ [waveform da faixa atual ▁▃▅▇▅▃▁▂▅▇█▇▅▃]  02:14 / 06:31   ⏳ 3 tarefas │
└──────────────────────────────────────────────────────────────────────────┘
```

- Tabela virtualizada (100 mil linhas fluidas), colunas configuráveis, ordenação múltipla, redimensionáveis, cores por gênero.
- **Painel de waveform** no topo da biblioteca, recolhível, mas aberto por padrão. É o elemento visual principal da tela (§10.7). O esboço acima mostra só a barra de reprodução compacta, usada quando o painel está recolhido.
- Busca instantânea (FTS5) com sintaxe simples: `bpm:120-128 genero:house nota>=4 sem:capa`.
- Filtros salvos como **Listas inteligentes**.

### 10.2 Edição rápida (inline)

- `Enter`/duplo clique edita a célula; `Tab` vai para a próxima coluna; `↓` aplica e desce para a próxima faixa **na mesma coluna** (fluxo "planilha").
- Autocompletar em Artista e Gênero com valores existentes.
- Estrelas: teclas `0`–`5` com a linha selecionada.

### 10.3 Edição em massa

Com N faixas selecionadas, o Inspetor vira **editor em lote**:

- Campos com valores iguais aparecem preenchidos; diferentes aparecem como `‹vários›`.
- Alterar um campo aplica a todas; campos não tocados não são alterados.
- Ações em lote: **Copiar campo para todas**, **Localizar e substituir** (com regex opcional e prévia), **Maiúsculas/Título Formatado**, **Trocar Artista ↔ Título**, **Remover texto** (ex.: "(Original Mix)", "www.site.com").

### 10.4 Extrair do nome do arquivo

Muitos arquivos só têm metadados no nome. Ferramenta visual:

```
Nome:     Fisher - Losing It (Extended Mix).wav
Padrão:   [Artista] - [Título] ([Versão])         ← detectado automaticamente
Resultado: Artista = Fisher | Título = Losing It | Versão = Extended Mix
```

- Detecta automaticamente os padrões mais comuns; o usuário pode montar o seu com os mesmos tokens arrastáveis da exportação.
- Prévia em tabela antes/depois para todas as faixas selecionadas; linhas que não casam são destacadas.

### 10.5 Capa

- Fontes: capa embutida, imagem na pasta (`cover.jpg`, `folder.jpg`), arrastar imagem/colar da área de transferência, outra faixa do mesmo álbum, módulo online (futuro).
- Em lote: "aplicar esta capa às 12 selecionadas".
- Normalização opcional: JPEG baseline, quadrado, ≤ 800 px (compatibilidade com CDJ/XDJ).

### 10.6 Gravação nos arquivos

- As edições vão primeiro para o banco (instantâneo, com desfazer).
- Indicador por faixa: ● alterações não gravadas.
- Modo de gravação: **Automático** (após X segundos inativos) ou **Manual** (botão "Gravar tags (37)").
- Antes da primeira gravação em um arquivo, backup das tags originais no banco (permite "Restaurar tags originais").
- Mapeamento de campos por formato centralizado em `djpro-tags` (ex.: nota → POPM em ID3 com escala compatível com Rekordbox/Serato; BPM → TBPM; tom → TKEY; gênero → TCON).

### 10.7 Waveform e cue points

A waveform é o **elemento de design mais importante** do app. É nela que o DJ ouve, navega e marca os pontos da faixa. Ela recebe o maior espaço, a renderização de melhor qualidade e o maior cuidado de interação.

#### 10.7.1 Painel de waveform

```
┌──────────────────────────────────────────────────────────────────────────────┐
│ Fisher — Losing It        125.00 BPM  8A   ▶ 02:14.380 / 06:31   [Q quantizar]│
│ VISÃO GERAL ▁▂▃▅▇█▇▅▃▂▁▂▅▇██▇▅▃▁▂▃▅▇█▇▅▃▂▁▂▃▅▇█▇▅▃▁▁   (faixa inteira)        │
│              A   B     ▲         C        ▬▬loop▬▬          D               │
│──────────────────────────────────────────────────────────────────────────────│
│ DETALHE (zoom, rola sob o playhead)                                          │
│ |    ¦    ¦    ¦    |    ¦    ¦    ¦    |    ¦    ¦    ¦    |   ← beatgrid   │
│ ▃▅█▇▅▃▅█▇▅▃▂▅█▇▅▃▅█▇▅▃▂▅█▇▅▃▅█▇▅▃│▂▅█▇▅▃▅█▇▅▃▂▅█▇▅▃▅█▇▅▃▂▅█▇▅▃          │
│                  [B Drop]        │playhead                                   │
│──────────────────────────────────────────────────────────────────────────────│
│ HOT CUES [A Intro][B Drop][C Break][D Outro][E  ][F  ][G  ][H  ]  MEMÓRIA (4) │
└──────────────────────────────────────────────────────────────────────────────┘
```

- **Duas visões:** *visão geral* (faixa inteira, clicar para pular) e *detalhe* com zoom (de 1 compasso a 64 compassos), que rola sob um playhead fixo, como nos players de DJ.
- **Colorida por frequência:** graves, médios e agudos em cores diferentes, usando os tokens `waveform-low/mid/high` do tema (§15.2). Há estilos alternativos (3 bandas, RGB, monocromático) para o DJ escolher o que ele já está acostumado a ler.
- **Beatgrid sobreposto**, com marcação de compasso e de downbeat. Dá para ajustar o grid arrastando (deslocar o primeiro tempo e corrigir o BPM).
- **Renderização:** WebGL a 60 fps. Os dados de waveform vêm pré-calculados em várias resoluções pelo módulo `waveform` (como mipmaps), então o zoom e a rolagem são instantâneos mesmo em faixas longas. A waveform do arquivo é desenhada já com o deslocamento da gravação aplicado (§7.4), então os cues aparecem no lugar certo em qualquer arquivo.
- Também aparece no Garimpo (versão compacta, com hot cues visíveis) e no inspetor (visão geral).

#### 10.7.2 Cue points

| Tipo | Descrição |
|---|---|
| Hot cue | Até 8 (A–H), com nome e cor. Compatível com os hot cues do Rekordbox/CDJ |
| Cue de memória | Sem limite, com nome e cor |
| Loop | Início + duração em tempos (1/4 a 64), pode ser hot ou de memória |
| Beatgrid | Primeiro tempo + BPM (fixo, no MVP; grid variável na v1) |

**Interação**

| Ação | Teclado | Mouse / toque |
|---|---|---|
| Criar hot cue no playhead | `Shift+1`…`Shift+8` | clicar num slot vazio |
| Pular para hot cue | `1`…`8` (no painel de waveform) | clicar no slot |
| Criar cue de memória | `M` | clique duplo na waveform |
| Criar loop | `L` + duração (`2`, `4`, `8`…) | arrastar na waveform segurando `Alt` |
| Mover cue | `Alt+←/→` (1 tempo) | arrastar o marcador |
| Renomear / cor | `F2` | clique direito no marcador |
| Quantizar | `Q` liga/desliga | botão |

- Com **quantizar** ligado, os cues "grudam" no tempo mais próximo do beatgrid.
- **Cues sugeridos (módulo):** o módulo de energia/drop (§13.3) pode sugerir cues de intro, drop, break e outro, que aparecem como marcadores tracejados (✨) para o DJ aceitar com um clique ou em lote ("aceitar cues sugeridos em 200 faixas").
- **No Garimpo:** a tecla `C` cria um cue de memória no ponto que está tocando, para o DJ marcar um trecho de interesse sem sair do fluxo.
- Todas as alterações de cues entram no histórico (§4.4).

#### 10.7.3 Cues ligados à assinatura, não ao arquivo

- Os cues e o beatgrid são guardados na **gravação** (§7.4), em milissegundos da linha do tempo canônica. **Não** são guardados no arquivo nem associados ao caminho.
- Consequência: marcar os cues no WAV vale automaticamente para o MP3 convertido, para uma cópia vinda de outra fonte, para o arquivo movido de pasta ou para a faixa em outra área de trabalho (via manifesto ou tag de identificação, §7.4 e §7.8).
- Ao exibir ou exportar para um arquivo específico, a posição é convertida: `posição_no_arquivo = posição_canônica + offset_do_arquivo`.
- **Verificação de alinhamento:** se a confiança do deslocamento de um arquivo for baixa (ex.: uma edição com trechos cortados), os cues aparecem com o aviso ⚠ naquele arquivo e o DJ pode ajustar o deslocamento arrastando a waveform até bater com a do arquivo de referência (as duas desenhadas sobrepostas).
- **Importação:** cues vindos do Rekordbox (ou de outro software) são convertidos para a linha do tempo canônica no momento da importação. Se a gravação já tinha cues, o app mostra as diferenças e pergunta como mesclar.
- **Exportação:** ao gerar o `rekordbox.xml` (§14.2), os cues de cada arquivo exportado são escritos já com o deslocamento daquele arquivo. Gravar cues dentro do próprio arquivo de áudio (formatos de Serato e outros) fica para quando essas integrações existirem.

---

## 11. Gêneros

### 11.1 Gerenciador de gêneros

- Lista com: nome, cor, ícone opcional, contagem de faixas, **favorito** (aparece primeiro e com atalho no Garimpo), **apelidos** (ex.: "Tech-House", "tech house", "TechHouse" → *Tech House*).
- **Hierarquia opcional** (ex.: *House › Afro House*), útil para exportar por gênero-pai.
- Ações: criar, renomear (atualiza todas as faixas), mesclar (arrastar um gênero sobre outro), excluir (pede destino das faixas).
- **Normalização**: ao escanear, detecta variações de escrita e propõe mesclagens ("Encontramos 4 variações de *Tech House*. Unificar?").
- Ordem dos favoritos por arrastar; os 9 primeiros recebem teclas `1`–`9` no Garimpo.
- Biblioteca inicial sugerida de gêneros (House, Tech House, Deep House, Afro House, Techno, Melodic Techno, Drum & Bass, Funk, Funk Carioca, Pop, Hip Hop, etc.) — o usuário escolhe quais manter na primeira vez.

---

## 12. Modo Garimpo (triagem rápida)

> Nome do recurso: **Garimpo** ("garimpar" = o *digging* do DJ). Experiência de cartões: uma faixa por vez, decisão rápida, próxima.

### 12.1 Layout

```
┌──────────────────────────────────────────────────────────────────┐
│ Garimpo · Filtro: [Sem gênero ▾]          214 / 912   ▓▓▓░░░ 23% │
│                                                                  │
│          ┌──────────────────────────────────────┐                │
│          │                                      │                │
│          │            [ CAPA GRANDE ]           │   próxima ▸    │
│          │                                      │   [capa mini]  │
│          └──────────────────────────────────────┘                │
│                 Fisher — Losing It                               │
│            125 BPM · 8A · 6:31 · MP3 320 · 2018                  │
│                                                                  │
│   ▁▂▃▅▇█▇▅▃▂▁▂▅▇██▇▅▃▁▂▃▅▇█▇▅▃▂ ◆drop       ▶ tocando do drop    │
│                                                                  │
│                    ☆ ☆ ☆ ☆ ☆     (0–5)                           │
│                                                                  │
│   Sugestão ✨  [ Tech House 87% ]  [ House 9% ]                   │
│   Favoritos  [1 House] [2 Tech House] [3 Techno] [4 Afro] [+ ]   │
│                                                                  │
│   [⌫ Desfazer]  [✕ Marcar p/ remover]  [⏭ Pular]  [✓ Próxima ↵]  │
└──────────────────────────────────────────────────────────────────┘
```

### 12.2 Interação

| Ação | Teclado | Toque / mouse |
|---|---|---|
| Próxima faixa (salva) | `Enter`, `↓`, rolar | deslizar para cima |
| Faixa anterior | `↑` | deslizar para baixo |
| Estrelas | `Q W E R T` ou `Shift+0..5` | tocar nas estrelas |
| Gênero favorito | `1`–`9` | tocar no chip |
| Aceitar sugestão principal | `Espaço+Enter` ou `A` | tocar na sugestão |
| Buscar/criar gênero | `G` (abre busca, Enter cria se não existir) | `+` |
| Tocar/pausar | `Espaço` | tocar na waveform |
| Pular trecho | `←` / `→` (±8 compassos usando o BPM) | arrastar na waveform |
| Ir para o drop / início | `D` / `Home` | — |
| Marcar para remover | `X` | deslizar para a esquerda |
| Criar cue de memória no ponto atual | `C` | tocar e segurar na waveform |
| Desfazer última decisão | `Ctrl+Z` / `Backspace` | botão |

Teclas configuráveis em Ajustes.

### 12.3 Comportamento

- **Reprodução automática** ao chegar na faixa, começando no ponto mais representativo (drop/maior energia detectado pela análise; fallback: 30% da duração), com fade-in curto. Opção de começar do início.
- **Pré-carregamento** das próximas 3 faixas (decodificação + waveform + análise de BPM/gênero com prioridade *Interativo*) para transição instantânea.
- **Filtros de sessão:** sem gênero, sem nota, novas, por pasta, por playlist, aleatório.
- Gênero: a sugestão principal aparece destacada com % de confiança; abaixo, favoritos com atalhos numéricos. Criar gênero novo é um passo só (`G`, digitar, `Enter`) e ele pode ser marcado como favorito na hora.
- "Marcar para remover" não apaga nada: coloca a faixa na lista **Para revisar/remover**, tratada depois em lote (mover para lixeira, ignorar, excluir da exportação).
- Cada decisão também alimenta o módulo de gênero como sinal de correção (melhora as sugestões futuras localmente, ex.: ajustando pesos por similaridade com faixas já classificadas pelo usuário).
- **Resumo da sessão** ao sair: faixas classificadas, tempo médio por faixa, distribuição por gênero e estrelas.

---

## 13. Sistema de módulos de automação

### 13.1 Conceito

Um **módulo** analisa faixas e produz **sugestões** (ou dados derivados como waveform). O núcleo não sabe nada de "BPM" ou "gênero" em especial: tudo passa pelo mesmo contrato, permitindo adicionar novos módulos sem tocar no restante.

### 13.2 Contrato (Rust)

```rust
pub trait Module: Send + Sync {
    fn manifest(&self) -> &ModuleManifest;
    /// Recursos que o módulo precisa (o núcleo prepara e compartilha entre módulos).
    fn requires(&self) -> &[Input];          // ex.: [Input::PcmMono22k, Input::Tags]
    fn analyze(&self, ctx: &AnalysisContext, track: &TrackView)
        -> Result<ModuleOutput, ModuleError>;
}

pub struct ModuleManifest {
    pub id: &'static str,            // "bpm", "genre", "key"...
    pub version: semver::Version,    // nova versão => reanálise opcional
    pub name_key: &'static str,      // chave i18n
    pub produces: &'static [Field],  // [Field::Bpm]
    pub cost: Cost,                  // Leve | Medio | Pesado (para agendamento)
    pub triggers: &'static [Trigger],// AoImportar | SobDemanda | AoAbrirNoGarimpo
    pub online: bool,                // precisa de internet?
}

pub struct ModuleOutput {
    pub suggestions: Vec<Suggestion>,   // campo + valor + confiança + justificativa
    pub artifacts: Vec<Artifact>,       // waveform, beatgrid, embeddings...
}

pub struct Suggestion {
    pub field: Field,
    pub value: FieldValue,
    pub confidence: f32,        // 0.0..=1.0
    pub alternatives: Vec<(FieldValue, f32)>,
    pub explanation_key: Option<String>,
}
```

- **Recursos compartilhados:** o decode do áudio é feito uma vez por faixa e reutilizado por todos os módulos do mesmo job (economia grande de CPU).
- **Política de aplicação** por módulo, configurada na área de trabalho: `sugerir` | `aplicar se confiança ≥ X` | `aplicar sempre` + "nunca sobrescrever valores definidos pelo usuário" (padrão).
- **Reprodutibilidade:** resultados armazenados com `module_id + versão`; atualizar o módulo permite reanalisar só o que foi gerado pela versão antiga.
- **UI genérica de sugestões:** ícone ✨ no campo, aceitar/recusar individual ou em lote ("Aceitar todas as sugestões de BPM com confiança ≥ 90%").

### 13.3 Módulos previstos

| Módulo | Produz | Fase | Observações |
|---|---|---|---|
| **Assinatura** | `file_hash`, `audio_hash`, `fingerprint` | MVP | Base da central de duplicatas e da identidade estável da faixa (§7.4) |
| Parser de nome de arquivo | artista, título, versão, BPM/tom se presentes | MVP | Regras + padrões do usuário |
| Waveform | artefato waveform (3 bandas) | MVP | Usado na UI e no Garimpo |
| **BPM** | BPM (+ beatgrid aproximado) | MVP | Onset por fluxo espectral + autocorrelação/tempograma; correção de oitava (meio/dobro) com faixa configurável por gênero (ex.: D&B 160–180) |
| Detecção de drop/energia | ponto de prévia, nível de energia 1–10 | v1 | Alimenta o Garimpo |
| Tom (key) | tom musical + Camelot | v1 | Cromagrama + perfis de tom |
| Loudness | LUFS integrado, pico | v1 | EBU R128 (`ebur128`) |
| **Gênero** | gênero + alternativas | v1 | Modelo ONNX de embeddings de áudio + classificador; combinado com kNN sobre as faixas que o usuário já classificou (aprende o vocabulário dele) |
| **Similaridade** | embedding de áudio | v1 | Modelo ONNX; no MVP, versão simples só com características musicais e MFCC (§7.6) |
| Identificação online | artista e título de faixas sem metadados | v2 | Consulta da fingerprint no AcoustID/MusicBrainz, opcional |
| Qualidade | detecção de "falso 320" (upsampled) | v2 | Análise de corte de frequência |
| Capa online / metadados online | capa, ano, gravadora | v2 | MusicBrainz/Discogs, opcional e com consentimento |

### 13.4 Extensões de terceiros (futuro)

Módulos externos em **WebAssembly** (`wasmtime`), com o mesmo contrato via WIT, rodando em sandbox sem acesso a rede/disco além do áudio fornecido. Permite uma loja/comunidade de módulos sem riscos de segurança.

---

## 14. Integrações com softwares de DJ

### 14.1 Camada de abstração

```rust
pub trait DjSoftware {
    fn id(&self) -> &'static str;                 // "rekordbox"
    fn status(&self) -> IntegrationStatus;        // Disponivel | EmBreve
    fn capabilities(&self) -> Capabilities;       // importar, exportar, playlists, cues, nota...
    fn import(&self, src: &Source) -> Result<ExternalCollection>;
    fn export(&self, lib: &LibrarySnapshot, opts: &ExportOptions) -> Result<Report>;
}
```

Uma `ExternalCollection` é normalizada para o modelo interno (faixas, playlists, cue points, nota, cor, comentários), com mapeamento por caminho e por hash para casar faixas.

### 14.2 Rekordbox (inicial)

| Recurso | Fase | Como |
|---|---|---|
| Importar coleção (metadados, playlists, cues, nota, cor) | MVP | `rekordbox.xml` (Arquivo › Exportar coleção em formato xml) |
| Exportar para o Rekordbox (faixas, metadados, playlists por gênero/BPM) | MVP | Gerar `rekordbox.xml` para importação via "Biblioteca rekordbox xml" |
| Cue points / hot cues / loops / beatgrid | MVP | Importados para a gravação (linha do tempo canônica) e exportados com o deslocamento de cada arquivo (§10.7.3) |
| Corrigir caminhos quebrados da coleção | v2 | Relocalização pela assinatura (§7.8) e geração de um XML corrigido |
| Ler pendrive exportado (Device Library) | v2 | Leitura de `export.pdb` (somente leitura) |
| Integração direta com o banco do Rekordbox 6/7 | Pesquisa | Banco criptografado e formato não documentado; avaliar riscos e só com backup automático |

- Tela de integração com assistente ilustrado mostrando onde clicar no Rekordbox para importar o XML.
- Na exportação, opção de gerar playlists automáticas espelhando a estrutura de pastas (ex.: `DJPro/House/120-129`).

### 14.3 Demais softwares

Exibidos na tela de integrações com selo **Em breve** (logo em cinza, cartão desabilitado, botão "Avise-me" opcional):

- Serato DJ (tags GEOB nos próprios arquivos + `_Serato_` crates)
- VirtualDJ (`database.xml`)
- Engine DJ (banco SQLite `m.db`)
- Traktor (`collection.nml`)

---

## 15. Interface: identidade visual, temas e paletas

### 15.1 Linguagem visual

Inspirada em softwares profissionais de áudio (DAWs, softwares de DJ):

- **Escuro por padrão**, alto contraste para leitura em ambientes com pouca luz (cabine).
- Superfícies em camadas (fundo → painel → painel elevado) com bordas finas de 1 px, cantos pequenos (4–6 px), sombras discretas.
- Tipografia: **Inter Tight** (UI; mais estreita, cabe mais informação em tabelas densas) + **JetBrains Mono** para BPM, tempo, caminhos e contadores (numerais de largura fixa: os números não "pulam").
- Densidade ajustável: Compacta / Confortável.
- **A waveform é a prioridade visual:** recebe o maior espaço, a melhor qualidade de renderização e a interação mais refinada em todas as telas onde aparece (§10.7).
- Medidores e indicadores de LED como elementos de destaque; cor de acento usada com parcimônia (ação principal, seleção, reprodução).
- Ícones em linha consistente (ex.: Lucide) + **ilustrações próprias** em SVG para telas guiadas (pastas, conversão, exportação, integrações), coloridas pelas variáveis do tema.
- Microanimações curtas (120–200 ms) em transições do Garimpo e na prévia de exportação; respeitam "reduzir movimento" do SO.

### 15.2 Sistema de temas (design tokens)

Todos os componentes usam apenas tokens; nenhum valor de cor fixo no código.

```json
{
  "id": "estudio-escuro",
  "name": "Estúdio Escuro",
  "base": "dark",
  "colors": {
    "bg": "#0E0F12",
    "surface-1": "#16181D",
    "surface-2": "#1E2128",
    "border": "#2A2E37",
    "text": "#E7E9EE",
    "text-muted": "#8A90A0",
    "accent": "#FF6A1A",
    "accent-contrast": "#0E0F12",
    "success": "#3DDC84",
    "warning": "#FFC043",
    "danger": "#FF4D5E",
    "rating": "#FFC043",
    "waveform-low": "#2E7CF6",
    "waveform-mid": "#F2A93B",
    "waveform-high": "#F4F4F4",
    "playhead": "#FFFFFF"
  },
  "radius": { "sm": 4, "md": 6 },
  "font": { "ui": "Inter Tight", "mono": "JetBrains Mono" }
}
```

- **Temas embutidos:** Estúdio Escuro (padrão), Meia-noite (azul), Cabine (âmbar, para pouca luz), Claro, Alto contraste (acessibilidade).
- **Editor de paleta:** escolher cor de acento e cores de waveform com prévia ao vivo de uma tela real; gerar paleta automaticamente a partir de uma cor (com verificação de contraste WCAG AA — avisa se ficar ilegível).
- Importar/exportar temas como arquivo `.djprotheme` (JSON).
- **Cores de gênero** configuráveis (usadas em chips, linhas da tabela e pastas na prévia).

---

## 16. Internacionalização (i18n)

- Formato **Fluent** (`.ftl`), um conjunto de arquivos por idioma em `locales/<idioma>/`. Inicial: apenas **pt-BR**; arquitetura pronta para `en-US`, `es-ES` etc.
- **Nenhum texto fixo** em código: lint no CI (TS e Rust) bloqueia strings literais visíveis ao usuário fora dos arquivos de tradução.
- Plurais corretos via Fluent:

```ftl
scan-result = { $count ->
    [one] { $count } música encontrada
   *[other] { $count } músicas encontradas
}
convert-button = Converter { $count } { $count ->
    [one] faixa
   *[other] faixas
}
```

- Números, datas, tamanhos e durações formatados pelo locale (`2.847`, `21,3 GB`, `27/11/2026`).
- Idioma de fallback: pt-BR. Seleção de idioma em Ajustes (aparece quando houver mais de um).
- Nomes de gêneros são **dados do usuário**, não traduzidos.
- Ilustrações sem texto embutido (rótulos vêm do i18n), para não precisar redesenhar por idioma.

---

## 17. Modelo de dados

### 17.1 Entidades principais (SQLite, `library.db`)

```
track
  id (PK), quick_hash, path, rel_path, source_id, file_size, mtime,
  format, codec, bitrate, sample_rate, bit_depth, channels, duration_ms,
  title, artist, album, version, label, year, comment,
  genre_id (FK), rating (0–5), bpm (REAL), key, energy, lufs,
  artwork_id (FK), status (ok|missing|corrupt|to_review),
  derived_from (FK track, ex.: MP3 convertido de um WAV),
  dirty (alterações não gravadas), created_at, updated_at

genre           id, name, parent_id, color, favorite, sort_order
genre_alias     genre_id, alias
artwork         id, hash, width, height, mime, thumb_path
track_signature track_id, module_version, file_hash, audio_hash, fingerprint (BLOB),
                fingerprint_duration_ms, computed_at
track_embedding track_id, model_id, model_version, vector (BLOB f16), features_json
recording       id, canonical_duration_ms, reference_track_id, created_at
                -- "a mesma música": agrupa arquivos com fingerprint equivalente
track_recording track_id, recording_id, offset_ms, offset_confidence, offset_method (fingerprint|xcorr|manual)
cue             id, recording_id, kind (hot|memory|loop), slot (A–H, NULL p/ memória),
                position_ms (canônico), length_ms (loops), label, color, origin (user|module:<id>|import:<sw>),
                state (active|suggested)
beatgrid        recording_id, first_beat_ms, bpm, markers_json (grid variável, v1)
source          id, root_path, volume_id (identifica o disco/pendrive), last_seen_at
duplicate_group id, level (identical|same_audio|same_song|version), status (open|resolved|ignored),
                kept_track_id, resolved_action_id (FK history_action)
duplicate_member group_id, track_id, match_score
suggestion      id, track_id, module_id, module_version, field, value_json,
                confidence, alternatives_json, state (pending|accepted|rejected), created_at
analysis_artifact  track_id, module_id, module_version, kind (waveform|beatgrid|embedding), blob
history_action  id, at, kind (metadata|genre|tag_write|file_op|playlist|config|external),
                description_key, description_args_json, origin (user|garimpo|module:<id>|integration:<id>),
                screen, undone_at (NULL se ativa), parent_action_id (desfazer/refazer)
change_log      id, action_id (FK history_action), entity (track|genre|playlist|config),
                entity_id, field, old_value, new_value
file_op         id, action_id, op (create|copy|move|rename|trash|replace), src_path, dst_path,
                content_hash, backup_path, state (planned|done|reverted|failed), at
original_tags   track_id, tags_blob            -- tags do 1º escaneamento (nunca apagado)
playlist        id, name, parent_id, smart_query (NULL se manual)
playlist_track  playlist_id, track_id, position
job             id, kind, payload_json, state, progress, created_at, updated_at
external_ref    track_id, software, external_id, path   -- vínculo com rekordbox etc.
```

Índices em `quick_hash`, `track_signature.file_hash`, `track_signature.audio_hash`, `path`, `genre_id`, `bpm`, `rating`; tabela virtual FTS5 sobre título/artista/álbum/comentário.

### 17.2 Separação de responsabilidades

| Dado | Onde vive | Reconstruível? |
|---|---|---|
| Configuração do projeto | `Nome.djpro` | Não (é a fonte) |
| Metadados gravados | Tags dos arquivos de áudio | — |
| Índice, análises, sugestões, histórico | `Nome.djpro.d/library.db` | Sim (rescan + reanálise), exceto histórico/edições não gravadas |
| Preferências globais (recentes, janela, atalhos) | Diretório de config do usuário no SO | — |

---

## 18. Requisitos não funcionais

| Categoria | Requisito |
|---|---|
| Desempenho | Escaneamento inicial de 10 mil arquivos em SSD < 60 s (sem análise); interface a 60 fps com 100 mil faixas; abrir área de trabalho com 50 mil faixas < 2 s; troca de faixa no Garimpo < 100 ms com pré-carregamento |
| Assinatura e duplicatas | Assinatura completa (hashes + fingerprint) < 0,5 s por faixa, no mesmo passe de decodificação do BPM; detecção de duplicatas sobre 100 mil faixas < 10 s; nenhum falso "Idêntico" ou "Mesmo áudio" (são comparações exatas de hash) |
| Similaridade | "10 parecidas" em < 50 ms com 100 mil faixas |
| Waveform | Zoom e rolagem a 60 fps; abrir a waveform de uma faixa já analisada em < 50 ms |
| Cues entre arquivos | Erro de alinhamento ≤ 5 ms entre arquivos da mesma gravação (validado com o corpus de testes WAV → MP3) |
| Relocalização | Reencontrar 10 mil faixas movidas, varrendo 50 mil arquivos, em < 2 min quando a correspondência é por hash |
| Análise | BPM: ≥ 95% de acerto (tolerância ±1 BPM, considerando oitava correta) em música eletrônica 4/4; < 1 s por faixa em CPU moderna |
| Conversão | Paralela; ≥ 20× tempo real por núcleo para WAV → MP3 320 |
| Confiabilidade | Gravações atômicas; nenhum arquivo original alterado sem ação explícita; recuperação de jobs após crash |
| Segurança/privacidade | Sem telemetria por padrão (opt-in); módulos online desativados até o usuário habilitar; atualizações assinadas |
| Acessibilidade | Navegação completa por teclado; leitores de tela (ARIA na UI web); contraste AA nos temas embutidos; tema de alto contraste |
| Portabilidade | Mesmo `.djpro` abre em qualquer SO suportado; caminhos normalizados |
| Distribuição | Instaladores: MSI/NSIS (Windows), DMG assinado e notarizado (macOS), AppImage/.deb/Flatpak (Linux); atualização automática (Tauri updater) |
| Licenças | Verificar licença de cada modelo ML e biblioteca (ex.: LAME é LGPL — linkagem e distribuição conforme a licença; modelos com licença não comercial não podem ser embutidos) |
| Observabilidade | Logs locais rotativos (`tracing`), "Exportar relatório de diagnóstico" para suporte |

---

## 19. Testes e qualidade

- **Unitários** em cada crate (templates de exportação, parser de nome de arquivo, mapeamento de tags por formato, normalização de gêneros).
- **Corpus de áudio de teste** (faixas livres de direitos/geradas sinteticamente com BPM conhecido) para regressão de BPM, tom e conversão.
- **Testes de ida e volta de tags**: gravar → ler → comparar em todos os formatos suportados; ler no Rekordbox/XDJ (checklist manual em hardware antes de cada release).
- **Testes de propriedade** (`proptest`) para geração de caminhos: nunca gerar nome inválido, nunca colidir silenciosamente.
- **E2E da UI** com WebDriver (tauri-driver) cobrindo o fluxo de primeira execução e o Garimpo.
- **Benchmarks** (`criterion`) para scan, análise e geração da prévia de exportação.
- CI: Windows, macOS e Linux; `clippy -D warnings`, `rustfmt`, lint de i18n, `cargo deny` (licenças e vulnerabilidades).

---

## 20. Roadmap

### Fase 0 — Fundação
Workspace Rust, app Tauri, sistema de temas, i18n pt-BR, banco + migrações, fila de jobs, CLI.

### Fase 1 — MVP
- Área de trabalho `.djpro` + associação de arquivo
- Assistente de primeira execução (criar área → pasta → escanear → resultado)
- Biblioteca com tabela, busca, filtros, player de prévia e waveform
- Edição inline e em massa, extração do nome do arquivo, capas, gravação de tags
- Histórico completo: desfazer/refazer global e persistente, diário de operações em arquivos, painel de histórico da área e de cada arquivo (§4.4)
- Gerenciador de gêneros (favoritos, apelidos, mesclar)
- Conversão com preset Compatível XDJ
- Exportação com construtor visual de pastas e nomes + prévia ao vivo
- Módulos: assinatura, parser de nome, waveform, BPM
- Painel de waveform (visão geral + detalhe com beatgrid) e editor de cue points/loops ligados à gravação, com exportação para o Rekordbox
- Núcleo de relocalização (API + CLI `relink`/`remap-source`), sem assistente visual
- Central de duplicatas (todos os níveis), "Verificar pasta antes de importar" e similaridade básica (características musicais + MFCC)
- Modo Garimpo (desktop)
- Rekordbox via XML (importar/exportar); demais softwares como "Em breve"

### Fase 2 — v1.0
Módulos de tom, energia/drop, loudness, gênero (ONNX + aprendizado local) e similaridade por embedding (painel "Parecidas", "Próxima faixa"); listas inteligentes; perfis de exportação; editor de paleta completo; exportação incremental.

### Fase 3 — Expansão
Mobile (Android/iOS) focado no Garimpo; integrações Serato, VirtualDJ, Engine DJ, Traktor; leitura de Device Library; módulos online opcionais; módulos de terceiros em WASM; novos idiomas.

---

## 21. Decisões em aberto

| # | Questão | Recomendação inicial |
|---|---|---|
| 1 | Nome definitivo do produto | "DJPro" como nome de trabalho; verificar marca registrada antes de publicar |
| 2 | Nome do modo de triagem | "Garimpo" |
| 3 | Gravação de tags: automática ou manual por padrão? | Manual no MVP (mais seguro), automática como opção |
| 4 | WAV também é suportado por XDJs mais novos — manter conversão como padrão? | Sim, mas o resultado do scan mostra o equipamento alvo e permite desligar |
| 5 | Modelo de gênero: treinar próprio ou usar modelo pré-treinado? | Começar com embeddings pré-treinados de licença permissiva + kNN sobre as classificações do usuário; avaliar licenças antes |
| 6 | Escrever direto no banco do Rekordbox 6/7 | Fora do MVP; XML é o caminho suportado oficialmente pelo próprio Rekordbox |
| 7 | Modelo de negócio (gratuito, pago, freemium) | Definir antes da Fase 2; impacta licenças (LAME/LGPL, modelos ML) |
