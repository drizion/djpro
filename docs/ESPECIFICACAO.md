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
- **Aviso de dispositivos.** Abaixo da lista de pastas, o DJPro mostra de quais dispositivos o projeto passa a depender (o disco de cada pasta) e marca os **removíveis** (pendrive, cartão, HD/SSD em USB). Havendo removível, avisa que sem ele ligado as faixas aparecem como ausentes (nada se perde) e sugere juntar as músicas num disco só ou, se já foram copiadas, religar pelo conteúdo (§7.8). O aviso aparece também ao adicionar uma pasta na Biblioteca, e só consulta a lista de discos do sistema: nenhum arquivo é lido.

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
- **Aplicar todas (automático):** um botão no topo da central resolve de uma vez **só os grupos de áudio igual**: "Idêntico" e "Mesmo áudio" (mesmo PCM, ainda que o formato, as tags ou a capa mudem, como WAV e FLAC), inclusive os que estão dentro de um grupo de "Mesma música". Fica sempre de fora do automático: "Mesma música" com áudio diferente (versões, qualidades, masters) e "Versão?", que seguem na triagem manual.
  - **Qual manter:** a faixa que o DJ marcou na tela; sem marca, a que tem **mais metadados** (qualidade e depois a mais antiga desempatam).
  - **Integridade primeiro:** antes de apagar qualquer cópia, o arquivo mantido é decodificado por inteiro e precisa estar íntegro (sem pacote ruim e sem terminar antes da duração declarada). Se não passar, o grupo inteiro fica para o DJ, sem apagar nada. Cada cópia é reconferida contra o mantido (hash dos bytes ou hash do áudio); a que mudou desde a listagem ou não pôde ser lida não é tocada.
  - **Andamento:** barra de progresso na central e na fila de processos (§13.6), com cancelamento. É um processo pesado e segue §13.5: um arquivo por vez em HD/pendrive, lido inteiro uma só vez para hash e decodificação, cálculo em paralelo.
  - **Histórico:** as cópias vão para a lixeira do SO; cada lote de até 50 grupos é uma ação do Ctrl+Z.
- **Converter para MP3 320 e manter só ele:** nos grupos de "Mesma música" (ou "Mesmo áudio") com arquivos de **formato ou qualidade diferentes** (WAV, FLAC, AIFF e MP3, inclusive só MP3 com bitrates ou tamanhos diferentes), o botão **Converter para MP3 320** (por grupo) e o cartão **Converter todas** (todos os grupos assim, com prévia e confirmação) fazem, de uma vez: (1) escolhem a origem do áudio, que é a faixa marcada na tela ou, sem marca, a de melhor qualidade (sem perdas antes de MP3; entre MP3, o maior bitrate); (2) geram o MP3 320 CBR em ID3v2.3 a partir dela (§8), ou, se o grupo já tem um MP3 320 íntegro, mantêm esse sem converter; (3) juntam os **metadados** de todas as cópias no MP3 mantido: a base é a cópia com **mais metadados** e as outras só completam o que falta (inclusive nota e capa); (4) mandam o original e as demais cópias para a lixeira. Antes de qualquer arquivo ir para a lixeira, a origem é decodificada por inteiro (corrompida = grupo fica para o DJ) e o MP3 novo é conferido pela duração e decodificado por inteiro; nada sobrescreve arquivo existente: se a origem já é MP3 ou o nome está ocupado, o MP3 320 novo ganha o sufixo ` (320)` no nome (a origem vai para a lixeira depois). Mesmo processo pesado do "Aplicar todas" (§13.5/§13.6): leitura em paralelo conforme o disco, progresso, cancelamento e fila. No histórico: um lote de até 50 grupos vira as ações "MP3 criados" e "cópias na lixeira"; o Ctrl+Z devolve primeiro as cópias e depois remove os MP3.
- **Busca sem travar a janela:** a busca de duplicatas usa conexão própria com o banco e nunca segura a conexão da interface enquanto lê arquivos ou compara fingerprints.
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

   A camada 5 é a única que **decodifica** arquivos, então roda depois das baratas e só sobre o que elas não resolveram: faixas ausentes que já têm assinatura (`audio_hash`) contra os arquivos das pastas indicadas que ainda não pertencem a nenhuma faixa presente. Segue §13.5: arquivos em ordem de caminho, 1 leitor em HD/USB, arquivo inteiro para a memória, cálculo num pool limitado e andamento visível com cancelamento. Faixa sem assinatura não entra nessa camada. Mesmo áudio em mais de um arquivo (ou em mais de uma ausente) vira candidato ambíguo, que o DJ escolhe. Levar o projeto a outro computador com as músicas em outra pasta: apontar a pasta (ou "Mudou de lugar?") e "Procurar" religa tudo de uma vez, sem copiar, com prévia e Ctrl+Z.

   Cada candidato volta com o nível de confiança e o motivo. Correspondências exatas (camadas 1 a 5) podem ser aplicadas automaticamente. Correspondências por fingerprint pedem confirmação.
4. **Índice reverso** em `quick_hash`, `file_hash`, `audio_hash` e nas fingerprints. Assim, varrer uma pasta grande para relocalizar é uma comparação rápida, e não uma busca por faixa.
5. **Toda religação é uma ação no histórico** (§4.4) e pode ser desfeita.

**Arquivos movidos e arquivos apagados (depois de cada escaneamento)**

- **Movido dentro das pastas da biblioteca → religado sozinho.** Ao fim do escaneamento, uma faixa ausente é religada ao arquivo novo quando os dois têm o mesmo tamanho e o mesmo `quick_hash` e a correspondência é **um para um**: exatamente uma ausente e exatamente um arquivo descoberto neste escaneamento com aquela identidade. A faixa antiga continua a mesma (nota, cues, histórico e análises) e o registro recém-criado do arquivo novo, que só tem dados de escaneamento, é descartado. Ação do histórico "Arquivos movidos religados sozinhos" (origem externa), que se desfaz. O resumo do escaneamento avisa quantos foram religados.
- **O que não é religado sozinho:** várias ausentes ou vários arquivos novos idênticos (cópias; quem decide é o usuário) e arquivos que já existiam antes do escaneamento (uma cópia antiga idêntica não é "o arquivo movido": apagar uma de duas cópias não pode fundi-las).
- **Apagado → fica em "Ausentes".** A visão "Ausentes" da biblioteca lista as faixas cujo arquivo não está mais nas pastas, com o aviso do que aconteceu, o botão **Escanear de novo** (para o DJPro conferir o disco), **Reconectar pastas** (procurar em outros lugares, §5.3) e **Dispensar selecionadas**, que tira a faixa da lista sem apagar nada (nota, cues e histórico ficam; desfaz com Ctrl+Z). Se o arquivo voltar, a faixa volta ao normal; se sumir de novo, volta a ser cobrada.
- O DJPro nunca apaga arquivo do usuário por causa de um ausente.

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

### 7.9 Consolidar projeto (assistente)

Para levar o projeto a outro computador ou a um pendrive, o DJ reúne num destino só as músicas que estão espalhadas em várias pastas (HD, SSD, pendrive). Acesso: **Reconectar pastas › Consolidar projeto…**.

1. **Destino:** pasta no SSD, HD ou pendrive (criada se não existir). Não pode ficar *dentro* de uma pasta da biblioteca (o escaneamento da origem traria as cópias de volta como repetidas); pode ser a própria pasta da biblioteca. Organização: **uma pasta por origem** (padrão: subpasta com o nome de cada pasta de origem, mantendo a estrutura dela; nomes de subpasta repetidos viram `Musicas`, `Musicas (2)`) ou **tudo junto** na raiz.
2. **Prévia, sem alterar nada:** pastas de origem com tipo de disco (SSD ou HD/USB), faixas e tamanho; faixas a copiar, tamanho total, espaço livre no destino (bloqueia se faltar, com folga de 64 MiB); nomes que mudarão; faixas **ausentes**, listadas (nunca ignoradas): não há arquivo para copiar, ficam onde estão e continuam em Ausentes.
3. **Execução:** cópia em fluxo para um temporário, descarregada no dispositivo (`fsync`), conferida pelo tamanho e renomeada; mantém a data de modificação do original. **Nunca sobrescreve:** nome ocupado ganha ` (2)`, ` (3)`…; se já existe uma cópia idêntica (execução interrompida: mesmo tamanho e `quick_hash`), ela é reaproveitada. Cancelar religa o que já foi copiado. Segue §13.5: um arquivo por vez, em ordem de pasta e caminho, quando origem ou destino não é SSD; até 4 cópias ao mesmo tempo só com tudo em SSD; memória constante. Benchmark: `bench_consolidacao`.
4. **Religação e histórico:** cada faixa passa a apontar para o destino (a mesma faixa: nota, gênero, cues, análises e histórico vão junto) numa **única ação** do histórico (`history-consolidate`), com as cópias no diário `file_op`. Pastas de origem que ficaram sem faixas saem da biblioteca e do `.djpro`; o destino entra. **Desfazer** devolve cada faixa ao caminho anterior e restaura as pastas; as cópias no destino permanecem (o desfazer nunca apaga arquivo). Os originais nunca são tocados.
5. **Pendrive:** o destino "pendrive" segue o modelo do projeto no Pendrive DJPro (§14.2.10: músicas só em `Contents/`, caminhos relativos ao `.djpro`). Nesta versão o destino é uma pasta qualquer escolhida pelo DJ (no pendrive, escolha `Contents/`); ligar o assistente ao modelo do §14.2.10 (criar `.djpro/projeto.djpro` e gravar caminhos relativos) fica para a #103/#100 de código.

Fora desta versão: remover os originais depois (o DJ apaga por conta própria) e unir cópias idênticas (Central de duplicatas, §7.5).

---

### 7.10 Pacote portátil `.djpropack` (trocar de computador)

> **Estado: implementado (issue #103); não validado em computadores de sistemas diferentes nem em pendrive/HD reais.** Depende de §5 (área de trabalho), §7.8 (manifesto e religar), §7.9 (Consolidar) e §13.5 (E/S em disco).

**Problema.** Ao trocar de notebook, o DJ quer abrir a biblioteca já analisada, sem reanalisar. O manifesto (§7.8) leva só as análises e hoje a tela de integrações não deixa claro que **as músicas não vão junto**; além disso, um projeto pode ter pastas em vários dispositivos (HD, SSD, pendrive).

**O pacote.** Um arquivo ZIP `Nome.djpropack` (extensão diferente de `.djpro`, que é só a configuração, §5). Conteúdo:

| Arquivo | O que tem |
|---|---|
| `pacote.json` | Cabeçalho: versão, data, **variante**, nome, faixas, playlists, pastas de origem (nome e quantidade), lista das músicas incluídas (entrada, pasta de origem, caminho relativo, tamanho) e as que não puderam ser lidas |
| `manifesto.json` | O manifesto de §7.8 (assinaturas, metadados, cues, grade, sugestões) |
| `playlists.json` | Playlists manuais, pastas e listas inteligentes; as faixas são **índices do manifesto**, nunca ids do banco |
| `workspace.toml` | Configuração da área de trabalho **sem as pastas** (conversão, módulos, gêneros favoritos, idioma, tema) |
| `audio/NNNNNN-nome` | Só na variante completa: uma entrada por música, sem compressão (áudio não comprime) |

**Duas variantes**

- **Só análises (leve)**: sem músicas; o pacote tem poucos MB. No computador novo, as músicas precisam estar numa pasta; as faixas são reconhecidas pela assinatura (§7.8), então precisam ter sido analisadas ali ("Analisar áudio").
- **Completa**: leva também as músicas de **todas** as pastas do projeto (HD, SSD, pendrive), numa estrutura `pasta de origem/caminho relativo`. É o que a consolidação (§7.9) faz para uma pasta; aqui o destino é um arquivo. Na importação não precisa decodificar nada: cada arquivo extraído é a cópia exata da entrada, e é reconhecido pelo caminho em que foi colocado.

**A tela diz o que vai.** Antes de gravar, a exportação mostra a variante escolhida e, em texto simples, **"As músicas estão incluídas"** ou **"As músicas NÃO estão incluídas: só as análises"**, com o tamanho. O cabeçalho do pacote guarda o mesmo, e a tela de importar o mostra antes de qualquer cópia.

**O que não vai (decidido, rever).**

- **Histórico (Ctrl+Z)**: não viaja. Ele guarda valores por id de faixa do banco de origem; reaplicá-lo em outro banco seria desfazer coisas que o DJ não vê. A importação cria o **seu próprio** histórico: cada passo (análises, cada playlist) é uma ação desfazível. O cabeçalho não leva contagem de histórico para não prometer o que não existe.
- **Caminhos absolutos e letras de unidade**: nunca. As pastas são escolhidas na importação.
- **Estado do gênero** (§11.2.3), como já ocorre no manifesto: entra "do arquivo".
- Listas inteligentes que filtram por **id** de playlist/gênero do computador de origem podem não encontrar o mesmo conjunto; as que a versão não entende são puladas e contadas.

**Importar** (`Importar pacote` / `djpro package-import`):

1. Mostra o resumo e **não toca em nada** até o DJ escolher a pasta das músicas.
2. Variante completa: copia as músicas **uma por vez, em ordem de caminho** (§13.5), cada uma para um `.part` descarregado (`fsync`) e só então renomeada. **Nunca sobrescreve**: nome ocupado por outro arquivo ganha ` (2)`; arquivo já existente com o mesmo tamanho é reaproveitado, então refazer a importação (queda de energia, pendrive tirado) retoma sem duplicar.
3. Adiciona a pasta à área de trabalho, escaneia, e aplica análises e playlists como a importação do manifesto: preenche o que está vazio, **nunca troca cue existente**, tudo no histórico.
4. **Se faltarem músicas**, o projeto abre mesmo assim: as faixas sem par são **contadas**, e o DJ é levado a **Reconectar pastas / Religar pelo hash do áudio** (§7.8), que procura os arquivos em outra pasta sem copiar de novo.
5. Nomes dentro do pacote nunca saem da pasta de destino (`..`, caminhos absolutos e caracteres reservados do Windows são neutralizados); pacote adulterado ou de versão futura é recusado com mensagem clara.

**Exportar.** Lê a biblioteca e os arquivos; **não altera nada** no projeto nem nas músicas. Grava `Nome.djpropack.part`, descarrega, renomeia; **nunca sobrescreve** um pacote existente; se falhar ou for cancelado, apaga o parcial. Música que não puder ser lida entra na lista `audio_failed` do cabeçalho e não derruba o pacote. Na variante **só análises**, faixas sem assinatura ficam de fora (sem ela não há como reconhecê-las depois) e o número aparece na tela; na **completa** elas vão com a música (reconhecidas pelo arquivo extraído) e também são contadas.

**Desempenho (§13.5).** Uma música por vez, leitura e escrita sequenciais em blocos de 4 MiB, ordem de caminho. Sem paralelismo: o gargalo é o disco, e em HD/pendrive leitura paralela é mais lenta. Memória constante (não carrega o áudio inteiro). O limite de 4 GB por arquivo de FAT32 vale para o **pacote** inteiro na variante completa: a tela estima o tamanho antes de gravar e avisa quando passa de 4 GB, sugerindo destino exFAT/NTFS ou a variante leve.

**Critérios de aceite (#103).** Abrir o pacote em outro computador mostra biblioteca e análises sem reanalisar (variante completa) · a exportação informa se as músicas estão incluídas · faltando músicas, o projeto abre e oferece religar.

**Em aberto.** Pacote dividido em volumes (para FAT32); criar a área de trabalho nova direto do pacote por duplo clique; levar o histórico como registro de leitura.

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

### 11.2 Treinamento do gênero por confirmação (proposta, a alinhar)

> **Status: proposta com decisões fechadas (§11.2.9).** Ainda não implementado. Telas no canvas do Claude Design (15 a 20); o gênero por trecho ainda precisa de tela (§11.2.10). Substitui o comportamento atual descrito em §7.6 e §13.3, em que o módulo aprende com **qualquer** faixa que tenha gênero.

#### 11.2.1 Problema

O módulo de gênero (`djpro-analysis::genre`, kNN sobre timbre e BPM) treina com todas as faixas que têm gênero, sem saber **quem** disse aquele gênero. Consequências:

1. **Aprende erro.** Gêneros que vieram nas tags do arquivo (baixados, de outras bibliotecas) entram como verdade. Um funk com a tag "Eletrônica" ensina ao modelo que funk é eletrônica.
2. **Gênero amplo vira buraco negro.** "Eletrônica", "Dance" e "Pop" são tecnicamente corretos, mas não servem ao DJ. Como têm muitas faixas, dominam a votação e engolem os gêneros específicos.
3. **Só sugere para faixa sem gênero.** Faixa com gênero errado nunca é questionada; o DJ precisa apagar o gênero e cadastrar de novo para o app voltar a opinar.
4. **Um gênero por faixa.** Faixas que misturam estilos (mais de um drop, virada de estilo no meio) são forçadas a escolher um.
5. **Aceitar sugestão alimenta o próprio modelo.** Aceitar um lote de palpites sem ouvir transforma palpite em "verdade" e reforça o erro.

#### 11.2.2 Princípio: só ensina o que o DJ confirmou

Cada gênero de cada faixa passa a ter um **estado de confiança** (origem):

| Estado | Como chega aqui | Treina o modelo? | Aparece como |
|---|---|---|---|
| **Confirmado** | O DJ escolheu o gênero (inspetor, edição em massa, Garimpo, modo Treinar) ou apertou **"Está certo"** num gênero que já existia | **Sim** | Gênero normal, com ✓ discreto |
| **Do arquivo** | Veio da tag do arquivo no escaneamento (ou de importação externa) e o DJ ainda não confirmou | **Não** | Gênero com marca "?" e cor mais fraca |
| **Sugerido** | Palpite do módulo ainda não decidido | **Não** | Chip "✨ sugerido" com confiança |
| **Aceito sem revisão** | Sugestão aceita em lote | **Não**, até o DJ confirmar | Igual a "Do arquivo" |
| **Duvidoso** | O DJ marcou "não está certo" ou "é amplo demais" e ainda não corrigiu | **Não** | Marca de alerta e entra na fila de revisão |

Regras:

- **Nada muda sozinho.** O módulo nunca troca nem apaga um gênero existente; só mostra uma **troca sugerida** ("Eletrônica → Funk, 91%") que o DJ aceita ou recusa.
- **Corrigir é o sinal mais forte.** Quando o DJ troca um gênero que era "do arquivo" ou sugerido, o novo gênero é confirmado **e** o antigo vira evidência negativa para aquela faixa (não é sugerido de novo para ela).
- **Probabilidades no inspetor da Biblioteca.** Com uma faixa de gênero ainda não confirmado, o campo Gênero mostra abaixo do "Está certo / Errado" uma faixa de sugestão com as probabilidades do modelo (comando `genre_odds`): o gênero mais provável com a porcentagem e as outras prováveis em chips com %. Se o modelo discorda ou a faixa não tem gênero, o botão "Trocar"/"Aceitar" aplica e confirma; se concorda, a faixa só informa ("O modelo concorda: X 82%"), sem gravar sugestão. Sem modelo ou sem timbre analisado, uma linha discreta explica o que falta.
- Confirmar, corrigir e marcar como duvidoso são ações do histórico (`kind = genre`, origem `usuário`), com desfazer.
- Os números mostrados ("acerto estimado", "aprendeu com N faixas") consideram **só faixas confirmadas**.

#### 11.2.3 Treinar: o modo de reforço

Uma tela nova, **Treinar gênero**, no mesmo estilo de cartões do Garimpo (§12), em que o DJ ensina o app decidindo faixa a faixa. O app escolhe a próxima faixa para ensinar mais, não aleatoriamente:

- **Começo (faltam exemplos):** prioriza faixas representativas dos gêneros que ainda não têm o mínimo de confirmadas.
- **Depois:** prioriza as que o modelo tem **mais dúvida** (votos divididos entre dois gêneros) e as em que o gênero do arquivo **discorda** do palpite com alta confiança.

Cada cartão mostra: player e waveform, o gênero atual com seu estado, o palpite com porcentagem e as alternativas, e **por quê** (as 3 faixas confirmadas mais parecidas, que o DJ pode ouvir).

Ações (teclado primeiro):

| Ação | Efeito |
|---|---|
| **Confirmar** o gênero atual ou o palpite (`Enter`) | Vira *confirmado* e treina |
| Escolher outro gênero (favoritos `1`–`9`, `G` para buscar) | Corrige: novo confirmado, antigo vira evidência negativa |
| **Adicionar segundo gênero** (`Shift` + gênero) | Multigênero, §11.2.5 |
| **Amplo demais** (`A`) | Marca *duvidoso* e pede para refinar (§11.2.4) |
| **Não sei / pular** (`S`) | Nada muda; a faixa volta mais tarde |

Painel lateral permanente, para o DJ ver o modelo evoluir (reforço visível):

- por gênero: faixas confirmadas e se já chegou ao mínimo para ser sugerido;
- acerto estimado (leave-one-out só sobre confirmadas) e sua variação depois de cada lote;
- pares que o modelo confunde ("Funk ↔ Funk Carioca: 8 faixas"), com atalho para revisar justamente essas;
- botões **Esquecer treino deste gênero** e **Tirar esta faixa do treino**.

#### 11.2.4 Revisar o que já existe (gêneros do arquivo)

Para a biblioteca grande já cheia de gêneros de origem desconhecida, não dá para fazer faixa a faixa. Tela **Revisar gêneros**, agrupada pelo gênero atual:

```
Eletrônica   (412 faixas · do arquivo)           [Está tudo certo] [Refinar…]
  ├─ ✨ 61 parecem Funk          ► [Ouvir amostras] [Trocar todas para Funk]
  ├─ ✨ 38 parecem Tech House    ► [Ouvir amostras] [Trocar todas para Tech House]
  └─ 313 sem divergência         ► [Confirmar estas]
```

- **Confirmar o grupo** só confirma as faixas sem divergência forte; as divergentes ficam para o DJ decidir, com amostras para ouvir antes.
- **Gênero amplo.** O DJ pode marcar um gênero como **amplo** (Eletrônica, Pop, Dance). Faixas nele ficam em *duvidoso*, nunca treinam e entram na fila **Refinar**, que sugere os gêneros filhos (§11.1, hierarquia) ou qualquer outro gênero conforme a semelhança.
- **Subgênero.** O modelo treina no nível mais específico confirmado. Uma faixa confirmada só no pai (ex.: *House*) conta para o pai, não para os filhos. Uma faixa confirmada num filho também conta para o pai.
- Antes de o DJ ter confirmado qualquer coisa, o agrupamento usa o gênero do arquivo **apenas para organizar a fila**, nunca para treinar.

#### 11.2.5 Mais de um gênero por faixa e por trecho

Decisão: o gênero vale **por trecho** desde o início (faixas com mais de um drop e estilos diferentes são o caso de uso central).

- **Trechos.** O app divide a faixa **sozinho** em seções (intro, drops, quebras, outro) por um módulo de **estrutura** (§13.3). As divisões aparecem no waveform e **o DJ pode ajustá-las**: mover um limite, juntar dois trechos, dividir um. Faixa sem seções detectadas (ou que o DJ não quer dividir) é um trecho único: a faixa inteira.
- **Gênero por trecho.** Cada trecho tem 1 gênero principal e pode ter secundários; cada um com o seu estado (§11.2.2). Os gêneros da faixa são a união dos gêneros dos seus trechos.
- **Principal da faixa** (usado onde só cabe um valor: tags, pasta de exportação, Rekordbox): o gênero de **maior duração** na faixa. O DJ pode **fixar** outro como principal com um clique e a escolha vale até ele mudar.
- **Treino por trecho.** O modelo aprende com o timbre **do trecho** confirmado, não da faixa inteira: um drop Funk e um drop Techno da mesma faixa ensinam gêneros diferentes. Trecho principal pesa mais que secundário.
- **Palpite por trecho.** No modo Treinar, o cartão mostra o waveform dividido, com o palpite de cada trecho ("0:00–1:40 House 82% · 1:40–3:10 Funk 91%"); o DJ confirma ou troca trecho a trecho. Uma faixa só sai da fila quando todos os trechos estão decididos ou o DJ pula.
- **Onde aparece:** waveform colorido por gênero (inspetor, Garimpo, modo Treinar); coluna da tabela mostra o principal com `+N` ao lado; busca `genero:funk` acha faixa com Funk em **qualquer** trecho, `genero1:funk` só o principal.
- **Exportação por pasta/nome (§9) e playlists:** usam o principal. Opção, por perfil, de também colocar a faixa na pasta de cada outro gênero (cópia/atalho), desligada por padrão.
- **Tags no arquivo (decisão):** grava **só o principal**; os demais gêneros e os trechos ficam no DJPro. Opção em Ajustes de gravar todos separados por `;`. Ao escanear, uma tag com vários valores vira vários gêneros (estado *do arquivo*), na faixa inteira.
- **Rekordbox XML (§14.2):** só o principal.
- **Trechos sem gênero** (intro, quebra, outro) não treinam o modelo e não entram no cálculo do principal.
- **Refazer a detecção** só recalcula os trechos automáticos: limites que o DJ moveu e gêneros que ele confirmou são mantidos.
- **Risco assumido:** a qualidade do gênero por trecho depende da qualidade da detecção de seções, que o app ainda não tem. Por isso o ajuste manual dos limites é parte da funcionalidade, não um extra, e a faixa sempre pode ser um trecho único.

#### 11.2.6 Modelo

- Mantém o **kNN sobre timbre + BPM** (§13.3); muda **o que entra** e **como vota**:
  - entram só os **trechos** com gênero **confirmado** (a faixa inteira, quando não tem seções), cada um com um peso (principal 1,0; secundário 0,5; correção recente × 1,5);
  - o mínimo de exemplos por gênero passa a contar confirmadas (hoje `MIN_PER_GENRE = 3`), exposto na tela para o DJ saber por que um gênero ainda não é sugerido;
  - evidência negativa: o par (faixa, gênero recusado) nunca é sugerido de volta, e o gênero recusado perde peso na votação das vizinhas próximas àquela faixa.
- **Sugere também para faixas já com gênero** (troca sugerida), apenas quando a divergência é forte (confiança acima de um limiar configurável) e o gênero atual **não** está confirmado. Gênero confirmado nunca recebe troca sugerida.
- Saída: lista de gêneros com pontuação, não um vencedor único; a UI mostra principal e, se passar do limiar, o secundário.
- O recálculo continua sob demanda e após cada lote confirmado no modo Treinar (rápido: só as faixas pendentes).
- O modelo de embeddings (ONNX, §13.3) continua previsto e não muda estas regras, só a medida de semelhança.

#### 11.2.7 Dados (migração nova; as publicadas são imutáveis)

```
track_section  track_id, idx, start_ms, end_ms, kind (intro|drop|break|outro|other), source (auto|user)
track_genre    track_id, genre_id, section_idx (NULL = faixa inteira), position (0 = principal do trecho),
               state (confirmed|file|suggested|unreviewed|doubtful), confirmed_at,
               source (user|garimpo|train|tag|module:genre)
track          + main_genre_id, main_genre_pinned (0/1)   -- principal da faixa (maior duração, ou fixado pelo DJ)
genre          + broad (0/1)                              -- "gênero amplo" (§11.2.4)
genre_reject   track_id, genre_id, at                     -- evidência negativa
```

- `track.genre_id` continua existindo como espelho do **principal da faixa** durante a transição, para não quebrar filtros, exportação e Rekordbox; sai quando tudo usar `track_genre`.
- **Preenchimento da migração (decisão):** o gênero atual de cada faixa vira um gênero da faixa inteira (`section_idx` nulo, `position = 0`); fica *confirmado* se a **última** alteração de gênero dela foi feita pelo DJ (histórico com origem `usuário` ou `garimpo`); *aceito sem revisão* se veio de sugestão do módulo; e *do arquivo* se nunca houve alteração.
- Mudar limites de trecho e gêneros de trecho registra ação no histórico na mesma transação (`kind = genre`, com desfazer), como o restante.
- Textos novos só em `locales/*/*.ftl`.

#### 11.2.8 Fases de entrega

| Fase | Entrega | Resolve |
|---|---|---|
| **A. Confiança** | Estado por gênero; só confirmado treina; "Está certo" / corrigir na biblioteca e no Garimpo; badges; evidência negativa; troca sugerida para gêneros não confirmados | Problemas 1, 3 e 5 |
| **B. Treinar e revisar** | Tela **Treinar gênero** (escolha da próxima faixa, painel do modelo) e **Revisar gêneros** (agrupada, amostras, confirmar grupo) | Reforço, 1 e 2 |
| **C. Amplo e subgênero** | Marca de gênero amplo, fila Refinar, treino hierárquico | Problema 2 |
| **D. Estrutura da faixa** | Módulo que divide a faixa em seções, com ajuste manual dos limites no waveform; ainda sem gênero por trecho | Base para o multigênero |
| **E. Gênero por trecho** | `track_genre` por trecho, treino e palpite por trecho, principal por maior duração, chips, busca, exportação e tags | Problema 4 |

**Estado da entrega — fase A implementada.** O estado do gênero fica em `track.genre_state` (migração 008; `track_genre` por trecho só chega na fase E, que o preenche a partir dele). A escolha do DJ confirma; sugestão aceita na faixa aberta confirma, em lote fica *sem revisão*; integrações e tags deixam *do arquivo*. "Está certo" e "Errado" são ações do histórico (`history-genre-confirm`/`-doubt`), na biblioteca (tabela, painel, lateral "Gênero não confirmado") e no Garimpo (filtro próprio; escolher o gênero que a faixa já tem sem confirmação equivale a "Está certo"). Trocar um gênero por outro grava "não é este" em `genre_reject`, ligado à ação (desfazer apaga). O módulo treina só com `confirmed` e passa a sugerir troca para faixas não confirmadas quando discorda com confiança ≥ 75%. Ficam para depois: o manifesto `.djpro` ainda não carrega o estado (importa como *do arquivo*).

**Estado da entrega — fase B implementada.** As duas telas ficam no Garimpo, alternadas por um seletor *Garimpar · Treinar gênero · Revisar gêneros*. **Treinar** (`genre_train_queue`/`genre_train_card`) monta lotes de 20 faixas ainda não confirmadas, no máximo metade de um mesmo gênero: sem modelo, as mais típicas dos gêneros que faltam exemplos (*seed*); com modelo, as em que o arquivo discorda do palpite com confiança ≥ 75% (*disagree*), depois as de votos divididos (*uncertain*). O cartão mostra gênero atual e estado, palpite com porcentagem e alternativas, e as 3 confirmadas mais parecidas (ouvíveis). Atalhos: `Enter` aceita o palpite, `C` mantém o atual, `1`–`9`/`G` escolhem outro gênero (corrige e grava "não é este"), `A` marca amplo demais (duvidoso), `S` pula (a faixa não volta no lote), `Backspace`/`Ctrl+Z` desfazem. O modelo (`AppState.genre_model`) só é refeito ao começar e ao terminar um lote ou em "Atualizar modelo"; o painel lateral mostra contagens ao vivo, acerto do último treino, "+N pts neste lote", pares confundidos (com "Treinar só estes dois"), "Esquecer treino deste gênero" e "Tirar a última faixa do treino" (ações `history-genre-forget`/`-untrain`, desfazíveis). **Revisar** (`genre_review`/`genre_review_group`) agrupa por gênero atual (os com mais divergências primeiro); cada grupo separa as faixas por gênero sugerido (amostras para ouvir, ≥ 80% já marcadas, "Trocar N para X"), as sem divergência ("Confirmar estas") e as sem timbre analisado, que o app não opina; "Está tudo certo" confirma o grupo todo. Ficam para a fase C o gênero **amplo** como marca do gênero, a fila Refinar e o treino hierárquico: por ora "amplo demais" só deixa a faixa *duvidosa*.

**Estado da entrega — fase C implementada na parte de famílias e estilos** (o gênero **amplo** como marca ficou de fora: a fila Refinar cobre o mesmo caso). Há dois níveis: *família* ("Funk") e *estilos* dela ("Funk Bruxaria", "Funk Berimbau"), ligados por `genre.parent_id`, sem migração nova. A biblioteca sugere sozinha agrupar gêneros que começam com a mesma palavra (faixa de aviso no Treinar) e **Agrupar em uma família** é uma ação do histórico (`history-genre-group`: cria a família se não existe, mescla as variações do nome com apelido, liga os estilos), desfazível; o Gerenciador de gêneros também liga e desliga a família de um gênero (`genre_set_parent`). Apagar uma família solta os estilos dela, na mesma ação. O modelo continua um kNN plano; a hierarquia é feita **somando os votos por família**: o app acerta a família e depois o melhor estilo dentro dela, e o painel do modelo mostra dois acertos (família e estilo). Trocar um estilo por outro da mesma família não conta como "errou o gênero"; só a divergência entre famílias (confiança da família ≥ 75%) aparece em destaque. Faixa confirmada num estilo conta também para a família; confirmada só na família ("estilo depois", tecla `F` no Garimpo e no Treinar) conta para a família e **não** para os estilos, e entra na fila **Refinar** (`genre_refine_queue`), onde o app propõe o estilo, o DJ aceita com um toque, escolhe outro, ou aceita em lote os palpites ≥ 70%. No Garimpo o primeiro toque escolhe gênero solto ou família e o segundo, o estilo (o Funk ocupa um botão, não dez). A barra lateral da Biblioteca mostra a árvore (a família lista as faixas dela e dos estilos), e o Revisar agrupa por família com o acerto da família. Dentro da família o nome aparece curto ("Bruxaria"; só na tela, ligável) e a **etiqueta gravada no arquivo** é escolha do DJ: só o estilo (padrão, como sempre foi), "Família; estilo" ou só a família; ao escanear, "Família; estilo" volta ao estilo.

A fase D é a de maior incerteza: antes de E, medir a detecção de seções em faixas reais da biblioteca do DJ e só seguir se o ajuste manual ficar curto na maioria das faixas.

Critérios de aceite de cada fase têm teste: o modelo **não** usa faixas *do arquivo*; confirmar muda o resultado das sugestões; corrigir não é desfeito pelo recálculo; desfazer restaura estado e gênero; migração preserva os gêneros atuais; faixa sem seções se comporta como um trecho único.

#### 11.2.9 Decisões (fechadas)

| # | Questão | Decisão |
|---|---|---|
| 1 | Migração: o que vale como "confirmado" nas faixas existentes? | Só o que o DJ alterou pelo app (histórico `usuário`/`garimpo`). Aceitações de sugestão e tags do arquivo começam não confirmadas |
| 2 | Multigênero: por faixa ou por trecho? | **Por trecho desde o início** |
| 3 | Como surgem os trechos? | **O app divide sozinho**, com ajuste manual dos limites pelo DJ (§11.2.5) |
| 4 | Qual é o principal da faixa? | O gênero de **maior duração**; o DJ pode fixar outro |
| 5 | Sugestão aceita em lote treina? | Não, até o DJ confirmar. Aceitar individualmente, com a faixa aberta, conta como confirmação |
| 6 | Gravar secundários nas tags do arquivo? | Só o principal por padrão; opção de gravar todos |
| 7 | "Gênero amplo": marcado ou detectado? | Marcado pelo DJ; o app sugere candidatos |
| 8 | Treinar em segundo plano? | Não. Só ao pedir e ao fim de cada lote no modo Treinar |
| 9 | Gênero "sempre aprender" sem confirmar? | Não existe: uma regra única, confirmar |

#### 11.2.10 Telas para o Claude Design

A desenhar com o design do app como base (artefato a ser enviado), com estas telas e estados:

1. **Treinar gênero**: cartão com player, gênero atual + estado, palpite e alternativas, "por quê" (3 vizinhas), atalhos, painel do modelo.
2. **Revisar gêneros**: lista agrupada, divergências com amostras e ações em lote.
3. **Multigênero**: chips no inspetor, no Garimpo e na tabela, adicionar/reordenar/trocar principal.
4. **Marcas de estado** (confirmado ✓, do arquivo ?, sugerido ✨, duvidoso ⚠) na tabela, inspetor e Garimpo, nos temas claro e escuro.
5. **Gerenciador de gêneros**: marca "amplo" e hierarquia.
6. **Estados vazios e de erro**: sem confirmadas suficientes, modelo ainda sem gêneros, faixa sem análise de timbre.
7. **Gênero por trecho** *(telas 21 e 22 do canvas)*: waveform dividido e colorido por gênero no modo Treinar e no inspetor; arrastar limites, juntar e dividir trechos; palpite por trecho; fixar o principal da faixa.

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
  - *Implementado:* a faixa atual e as 3 seguintes ganham sozinhas a sugestão de **gênero** (faixa sem gênero: o palpite; gênero ainda não confirmado: só se o modelo discordar com ≥ 75%; confirmado: nenhuma) e de **BPM** (faixa sem BPM), sem apertar nada. O palpite sai do modelo em memória e é instantâneo; o custo é decodificar o áudio (timbre e BPM, em paralelo e uma vez só por faixa). A atual vai primeiro. Nada é aplicado: aceitar (`S` gênero, `A` BPM) passa pelo histórico. O modelo é refeito a cada 10 decisões de gênero. Desligável em *Opções → Sugerir gênero e BPM sozinho*.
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

### 13.5 Desempenho e memória dos processos pesados

Todo processo que percorre muitas faixas (assinatura, BPM, tom, energia, timbre, waveform, conversão, exportação, análise do pendrive) e **toda operação que lê ou escreve em disco ou dispositivo externo** (HD, pendrive, cartão, unidade de rede) segue estas regras. Elas valem para o código novo e para o existente: ao tocar num fluxo que não as cumpre, ele é corrigido ou o desvio fica registrado no PR. O DJ costuma ter bibliotecas de dezenas de milhares de faixas em HD externo e em PCs modestos, então velocidade e memória são requisito, não detalhe.

- **O disco é um recurso à parte da CPU.** Leitura e cálculo ficam em estágios separados. Em HD (e em qualquer disco que o sistema não afirme ser SSD, como HD em USB) lê-se **um arquivo por vez**, em ordem de caminho, e o arquivo vai inteiro para a memória antes de ser decodificado: leituras concorrentes fazem o cabeçote pular e a vazão cai a uma fração do que o disco entrega em sequência. Em SSD, até 4 leitores.
- **Workers de CPU adaptativos:** `min(núcleos − 1, memória livre ÷ 512 MiB, 8)`, no mínimo 1. Sempre sobra um núcleo para a interface. Um pool próprio e limitado, nunca o pool global sem limite.
- **Memória limitada por construção.** A fila entre leitura e análise tem tamanho fixo (= número de workers), então só há poucos arquivos na memória ao mesmo tempo, qualquer que seja o tamanho da biblioteca. Arquivos acima de 256 MiB são decodificados direto do disco. Nenhum processo guarda a biblioteca inteira, os resultados vão para o banco aos poucos.
- **Cancelamento imediato** e andamento visível (§12) em todo processo longo.
- **Ler uma vez, decodificar uma vez.** Cada arquivo é lido do disco **uma única vez** por job e decodificado **uma única vez**; o mesmo áudio alimenta todas as análises pedidas (assinatura, timbre, BPM, tom, energia, ondas). Analisar de novo só o que mudou (versão do módulo ou arquivo modificado), sem reler o que já está no banco ou no cache. Um processo novo que precisa do áudio entra no passe existente em vez de abrir o arquivo por conta própria.
- **Escrita no dispositivo também é sequencial e em lote.** Ao gravar em pendrive, HD ou cartão: um arquivo por vez, em ordem de caminho, em blocos grandes (nunca byte a byte nem uma chamada por registro), sem reler o que acabou de escrever só para conferir quando o sistema já confirma a gravação, e com os dados de várias faixas montados na memória antes de ir ao dispositivo. Montar e calcular acontece no SSD/RAM local, e só o resultado final vai ao dispositivo lento. O resultado ainda obedece "não destrutivo": tudo registrado em `file_op` e com caminho de desfazer.
- **O tipo de disco decide o paralelismo, tanto na leitura quanto na escrita.** HD, USB e tipo desconhecido contam como lentos: 1 operação de E/S por vez. SSD: até 4. Ninguém usa o pool global sem limite nem abre vários arquivos do mesmo disco lento em paralelo.
- **Cache em SSD local só para o que a RAM não comporta** (arquivos acima de 256 MiB, copiados em sequência para um temporário que é apagado ao fim) e para **resultados** (ondas, andamento, assinatura), nunca como cópia geral da biblioteca.
- **Falha momentânea do dispositivo não vira erro de formato.** Leitura vazia antes do fim do arquivo é tentada de novo com espera crescente (`RetryReader`); esgotadas as tentativas, é erro de E/S.
- **Todo processo pesado tem benchmark.** Um benchmark manual (teste `#[ignore]` ou `criterion`) mede faixas por segundo e pico de memória, compara com o jeito anterior e aceita uma pasta real (`DJPRO_BENCH_DIR`) para medir em HD de verdade. Mudança que mexe no desempenho de um processo pesado informa no PR o resultado antes e depois, e **nenhuma otimização é declarada sem medição**.
- **Metas** (§18): cada processo pesado tem meta de tempo por faixa e de memória, e o benchmark é o que verifica a meta. Em HD USB a assinatura deve ficar limitada pela leitura sequencial do disco, não pelo número de arquivos.


### 13.6 Fila de processos pesados

Os processos que analisam o áudio das faixas (**BPM, tom, energia e assinatura**) rodam **um de cada vez**. Cada um já ocupa os núcleos e o disco que a máquina oferece (§13.5: workers pela CPU e memória, leitores pelo tipo de disco), então dois juntos só disputam recursos e os dois terminam mais tarde, além de travar a interface em PC fraco.

- **Entra na fila quem pede enquanto outro roda.** O pedido aparece em Processamentos, na seção **Na fila**, com a posição, e começa sozinho quando o anterior termina, é cancelado ou falha. "Analisar tudo" (BPM, tom e energia) vira, naturalmente, três etapas em sequência.
- **Cancelar** um item da fila o tira sem tocar no backend; cancelar o que está rodando libera a vez ao próximo. Um item que espera e falha ao começar fica registrado como falha e a fila segue.
- **O estado da interface acompanha o backend em qualquer tela.** Os avisos de fim das análises são ouvidos desde a abertura do app, não só pela Biblioteca; e cancelar quando o backend diz que não havia nada rodando corrige a interface na hora.
- **Fora da fila**: escaneamento, conversão, exportação, gravação de tags, capas e pendrive (cada um tem a própria tela e confirmação do DJ) e o preparo do Garimpo (interativo).
- **Adaptação ao hardware.** O que se adapta é cada processo (§13.5); a fila só garante que a máquina não é dividida entre eles. O limite de um pesado por vez é uma constante (`HEAVY`/`heavyRunning` em `jobs.svelte.ts`); só se sobe se um benchmark mostrar que dois processos juntos terminam antes que em sequência na máquina em questão.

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

### 14.2 Rekordbox

> **Estado atual: "Em breve".** O gerador e o leitor de `rekordbox.xml` já existem no código (`djpro-integrations`), mas a integração fica recolhida na UI (selo **Em breve**, como as demais) até o fluxo desta seção estar construído e validado. Ver critérios de liberação em §14.2.6.

#### 14.2.1 Princípios (não negociáveis)

1. **O DJPro nunca escreve em nada que pertença ao Rekordbox do DJ.** **Não copia por cima nem altera** (nem abre para ler, salvo a exceção de leitura do §14.2.9) `master.db`, `ANLZ`, `share` ou qualquer arquivo da pasta de dados do Rekordbox, nem de qualquer pendrive ou biblioteca que já tenha passado pelo Rekordbox. O DJPro só abre o que foi **criado especificamente para ele** (§14.2.8). Há só **duas** vias de escrita: (a) um `rekordbox.xml` que o DJPro cria numa pasta **dele**, e quem importa é o próprio Rekordbox, pela função oficial; (b) a **única exceção**: o *Pendrive DJPro*, criado do zero só para o DJPro (§14.2.8, experimental).
2. **Nada acontece às cegas.** Todo passo que mexe em dados (do DJPro ou, via XML, do Rekordbox) é precedido de uma **prévia** com números e exemplos, e só segue com confirmação explícita.
3. **Reversível do lado do DJPro** (histórico, §4.4). Do lado do Rekordbox, a reversão é o **backup oficial** do Rekordbox, que o fluxo exige antes de importar.
4. **Isolado.** Tudo que o DJPro leva para o Rekordbox vive numa única pasta de playlists chamada `DJPro`. Playlists, tags e cues que o DJ já tem no Rekordbox não são tocados.
5. **Sem surpresa de caminho.** O XML só é gerado depois de validar que cada arquivo existe e tem caminho absoluto estável.
6. **Uma integração, uma tela.** Um assistente linear (14.2.2), não um conjunto de botões soltos. O DJ sempre sabe em que passo está, o que já foi feito e o que falta.

#### 14.2.2 Fluxo: DJPro → Rekordbox ("Levar para o Rekordbox")

Assistente de 5 passos, com barra de progresso fixa e botão **Voltar** em todos. Sair no meio não deixa nada pela metade: até o passo 4 nada fora da pasta do DJPro foi criado.

| # | Passo | O que o DJPro faz | O que o DJ vê/decide |
|---|---|---|---|
| 1 | **O que levar** | Lista as playlists/pastas do DJPro (inclusive as da exportação, §9) e as listas inteligentes | Marca o que quer levar (padrão: playlists da última exportação). Contador ao vivo: "3 playlists, 412 faixas" |
| 2 | **De onde o Rekordbox lê** | Pergunta a origem dos arquivos: **biblioteca** (onde estão hoje) ou **cópias exportadas** (pendrive/pasta de destino) | Escolha única, com a consequência escrita ao lado ("o Rekordbox vai passar a usar os arquivos desta pasta; se você mover a pasta depois, as faixas ficam sem arquivo") |
| 3 | **Verificação** | Valida tudo antes de gerar (14.2.4) e mostra o relatório | **Erros** bloqueiam (ex.: arquivo não existe, caminho relativo); **avisos** pedem ciência (ex.: faixa sem BPM). Botão "Ver faixas" abre a lista filtrada na Biblioteca |
| 4 | **Gerar** | Cria o XML em `<área de trabalho>/rekordbox/AAAA-MM-DD_HHMM/rekordbox.xml` (**nunca sobrescreve** um anterior) e registra a ação no histórico (`integração:rekordbox`, com o caminho gerado) | Resumo final: faixas, playlists, cues, o que ficou de fora e por quê |
| 5 | **Importar no Rekordbox** | Mostra um passo a passo com imagens e um **checklist** (14.2.3). Depois do checklist, oferece **Conferir** (14.2.5) | Marca cada item do checklist; o botão **Abrir pasta do XML** leva direto ao arquivo |

Regras do fluxo:

- O assistente lembra a última escolha (o que levar, de onde ler) e vem preenchido da segunda vez: o caminho feliz de uma nova sincronização é **abrir → confirmar → gerar → importar**, quatro cliques.
- Ao gerar de novo, o DJPro compara com o XML anterior e mostra só o que mudou ("+18 faixas, 2 playlists alteradas"), para o DJ saber o que vai reaparecer no Rekordbox.
- Não existe opção de "atualizar o XML anterior" ou de "mesclar": cada geração é um arquivo novo e completo.

#### 14.2.3 Checklist de segurança antes de importar

Exibido no passo 5, com todos os itens precisando ser marcados para liberar a conferência. Cada item explica o porquê em uma linha:

1. **Rekordbox está aberto, mas sem nenhuma faixa tocando e sem gravação em andamento.** O DJPro detecta se o processo está aberto (somente leitura da lista de processos) e avisa se estiver fechado, pois a importação é feita dentro dele.
2. **Backup feito.** Passo a passo do backup do próprio Rekordbox (Preferências › Avançado › Banco de dados › Backup) com botão para abrir a pasta onde ele grava. O item só pode ser marcado manualmente: o DJPro **não** copia nem lê o banco do Rekordbox.
3. **Pendrive/HD de origem conectado**, se a origem escolhida no passo 2 forem as cópias exportadas.
4. **Pasta `DJPro` antiga removida**, se esta não for a primeira sincronização. O DJPro diz exatamente qual pasta apagar dentro de "rekordbox xml" (apagar ali só remove as playlists, nunca os arquivos).
5. Importar **somente a pasta `DJPro`** do painel "rekordbox xml" e **arrastar para a coleção**, nunca "Importar tudo".

#### 14.2.4 Verificação antes de gerar

| Verificação | Tipo | Resultado |
|---|---|---|
| Arquivo da faixa existe e é legível | Erro | A faixa fica de fora até corrigir (atalho para o assistente de reconexão, §5.3) |
| Caminho absoluto e estável (sem pasta temporária, sem unidade removível que não seja a de destino escolhido) | Erro | Idem |
| Dois caminhos diferentes para o mesmo arquivo (maiúsculas, `/` e `\`, links) | Erro | O DJPro normaliza e mostra o caminho final |
| Nome do caminho com caracteres que o XML ou o Rekordbox não aceitam | Erro | Mostra o trecho problemático |
| Faixa duplicada dentro do XML | Erro | Mantém uma só, explica qual |
| Faixas já presentes como duplicatas (§7) entre as selecionadas | Aviso | Link para a central de duplicatas |
| Faixa sem BPM, sem tom ou sem beatgrid | Aviso | A faixa vai sem esses dados; não inventa valores |
| Cues cujo deslocamento depende de arquivo convertido (§10.7.3) | Aviso | Mostra o deslocamento aplicado |
| Arquivo maior que o suportado pelo equipamento-alvo | Aviso | Segue o perfil da exportação |

Regra de ouro: **na dúvida, a faixa fica de fora e aparece no relatório**, nunca entra com dado incerto.

#### 14.2.5 Fluxo: Rekordbox → DJPro ("Trazer do Rekordbox") e conferência

Também em assistente, separado do anterior, e **sempre em modo prévia primeiro**:

1. **Escolher o XML** (o DJ exporta no Rekordbox por *Arquivo › Exportar coleção em formato xml*; o passo mostra onde clicar).
2. **Mapear caminhos.** Se os caminhos do XML apontam para outro computador/unidade, o DJPro propõe a troca de prefixo (ex.: `D:\Musicas` → `E:\Musicas`) e mostra quantas faixas passam a casar. Casamento: caminho, depois assinatura do áudio (§7.8).
3. **Prévia por tipo de dado**, cada um com chave própria, tudo desligado por padrão menos o seguro:
   - Campos vazios (liga por padrão); **Sobrescrever campos já preenchidos** (desligado, e quando ligado mostra a lista campo a campo);
   - Hot cues, cues de memória e loops (liga por padrão; **cues que o DJ já marcou no DJPro nunca são trocados**, só adicionados);
   - Nota e cor.
4. **Aplicar** como **uma ação** no histórico (desfazer com Ctrl+Z, em qualquer momento). Faixas fora das pastas da área de trabalho são ignoradas e listadas com o motivo.

**Conferência (opcional, recomendada)**: depois de importar no Rekordbox, o DJ exporta de novo a coleção e o DJPro lê esse XML **só para comparar**, sem alterar nada: confere se todas as faixas e playlists que ele gerou chegaram, e aponta o que faltou. Resultado em linguagem simples ("412 de 412 faixas e 3 de 3 playlists chegaram" ou "6 faixas não chegaram: ver lista").

#### 14.2.6 Critérios para liberar a integração (sair de "Em breve")

Só trocar o selo para **Disponível** quando **todos** forem verdadeiros:

- O fluxo 14.2.2 a 14.2.5 estiver implementado e coberto por testes (verificações, geração sem sobrescrever, prévia/aplicar/desfazer da importação).
- Houver **teste manual em hardware** documentado: XML importado numa coleção real com backup, playlists e cues conferidos no Rekordbox e num CDJ/XDJ.
- Estiver validado, em cada versão do Rekordbox suportada (6 e 7), **o que o Rekordbox faz ao reimportar** a mesma pasta `DJPro` (duplica, atualiza ou ignora), porque o fluxo e o item 4 do checklist dependem disso. Até lá, o comportamento é tratado como desconhecido.
- O texto da tela e as capturas do passo a passo forem revistos contra a versão atual do Rekordbox.

#### 14.2.7 Recursos

| Recurso | Fase | Como |
|---|---|---|
| Levar para o Rekordbox (faixas, metadados, playlists, cues, loops) | MVP (recolhido, aguarda 14.2.6) | `rekordbox.xml` pelo fluxo 14.2.2 |
| Trazer do Rekordbox (metadados, playlists, cues, nota, cor) | MVP (recolhido, aguarda 14.2.6) | `rekordbox.xml` pelo fluxo 14.2.5 |
| Conferência após importar | MVP (recolhido) | Leitura do XML exportado de novo, sem alterar nada |
| Corrigir caminhos quebrados da coleção | v2 | Relocalização pela assinatura (§7.8) e geração de um XML corrigido |
| Ler pendrive exportado (Device Library) | **Experimental** | Leitura de `export.pdb` e `exportLibrary.db` (somente leitura), desligada por padrão e listada nos recursos experimentais das Configurações. Exceção de leitura ao princípio 1 escrita em §14.2.9 |
| Escrever num Pendrive DJPro (dedicado) | Experimental (fase a definir) | §14.2.8. Única exceção ao princípio 1 |
| Integração direta com o banco do Rekordbox 6/7 (ler ou escrever) | Fora do escopo | Banco criptografado e formato não documentado. Abrir uma biblioteca que não foi criada para o DJPro contraria o princípio 1 |

- Na exportação, opção de gerar playlists automáticas espelhando a estrutura de pastas (ex.: `DJPro/House/120-129`).
- A tela de Integrações mostra o Rekordbox como cartão **Em breve** enquanto 14.2.6 não for atendido.

#### 14.2.8 Pendrive DJPro: a única exceção ao princípio 1 (experimental)

> **Estado: experimental (beta).** Enquanto o DJPro estiver em beta e esta escrita não tiver sido validada (critérios abaixo), nada neste recurso pode, de forma alguma, colocar em risco os pendrives nem a biblioteca de mídias que o DJ já usa no Rekordbox.

**Objetivo.** Tocar a biblioteca gerenciada no DJPro em CDJ, XDJ e qualquer equipamento Pioneer, e no Rekordbox do PC (por exemplo, com uma FLX4). Para o PC, o caminho é o `rekordbox.xml` (§14.2.5); o Pendrive DJPro serve aos aparelhos de palco. O gerenciamento das faixas é todo do DJPro: o Rekordbox e os aparelhos só consomem.

**Regra (definida).** O DJPro só **abre** (para ler ou para escrever) uma biblioteca ou pendrive em formato do Rekordbox se ele for um **Pendrive DJPro**: um pendrive **novo**, que nunca passou pelo Rekordbox, preparado pelo DJPro **exclusivamente** para ser usado com o DJPro. Depois de pronto, ele roda normalmente no Rekordbox (e nos players), mas o DJPro só aceita abrir e editar pendrives feitos assim. Uma biblioteca criada antes, sem o objetivo específico de usar o DJPro, **não é aberta**.

1. **Pendrive DJPro** é o que, quando o DJPro o preparou, **não tinha nenhum vestígio do Rekordbox**, e que leva o **marcador do DJPro** gravado na preparação. Depois de preparado, o que vale é o marcador: se o DJ ligar o pendrive no Rekordbox e ele gravar lá, o pendrive **continua** sendo um Pendrive DJPro. O que mudou fora do DJPro é tratado pela conferência do item 4 (o DJPro não grava e oferece refazer a cópia).
2. **Nunca** (nem por pedido do DJ, nem com confirmação, nem em "modo avançado"):
   - converter, "adotar" ou **editar** um pendrive que já foi usado no Rekordbox, mesmo que o DJ queira (a única coisa permitida é a **leitura** do §14.2.9);
   - **escrever** num pendrive sem o marcador do DJPro;
   - escrever na biblioteca do Rekordbox do computador (`master.db`, `ANLZ`, `share`): o princípio 1 continua valendo por inteiro.
3. Pendrive sem marcador, ou que perdeu o marcador, **nunca é alterado**, e só pode ser lido pela via do §14.2.9; fora dela, o DJPro só explica por que não o usa.
4. **Trabalho sempre numa cópia.** Para não haver conflito com o Rekordbox, o DJPro não edita o pendrive direto: faz uma **cópia** da biblioteca do Pendrive DJPro numa pasta dele, edita **essa cópia** e salva **nela**. As mudanças só chegam ao pendrive quando o DJ clica em **"Aplicar no pendrive"**: o DJPro mostra a prévia do que vai mudar, pede confirmação e grava, com o backup do item 5 feito antes. Se o pendrive mudou fora do DJPro desde a última vez (o caso típico: o DJ o tocou no Rekordbox, que regrava `export.pdb` e análises sozinho), a prévia **avisa, mas não bloqueia**: o estado do DJPro vale, os arquivos de `PIONEER/` que o Rekordbox gravou por cima são substituídos **com cópia no backup** (desfazer traz de volta) e a tela lembra de **não alterar a biblioteca pelo Rekordbox**, porque essas mudanças não voltam para o DJPro. Só se o pendrive mudar **entre a prévia e a gravação** o DJPro não grava e pede uma prévia nova.
5. **Backup automático, sempre.** Antes de qualquer modificação, o DJPro guarda uma cópia do que vai alterar, sem perguntar e sem opção de desligar. A cópia de trabalho e o backup entram no histórico (§4.4). Ficam na pasta de dados do DJPro, separados por pendrive; guardam-se os **10 backups mais recentes** de cada um, e os mais antigos só saem depois de o DJPro avisar e o DJ confirmar (nada é apagado em silêncio).
6. Valem os princípios 2 e 3: prévia antes de gravar, confirmação explícita e registro no histórico (§4.4).
6a. **Gravação durável e ejeção segura.** Em FAT32/exFAT o sistema guarda gravações em cache, então "gravado" não é "no pendrive". Ao aplicar, o DJPro: (a) descarrega (`fsync`) **cada arquivo** inteiro **antes** de dar a ele o nome definitivo; (b) descarrega as **pastas** (os nomes novos e os movidos para `.djpro/trash/`) antes da conferência; (c) grava o manifesto e o marcador do mesmo modo (temporário descarregado, renomear, descarregar a pasta). Falha de descarga é erro como qualquer outro: o backup é restaurado e o pendrive volta ao que era. Terminada a aplicação, a tela mostra **"Não retire o pendrive ainda"** e o botão **Ejetar com segurança**, que pede ao sistema para desmontar o volume (Windows: verbo "Ejetar" do Explorador; macOS: `diskutil eject`; Linux: `udisksctl unmount`); só quando o sistema confirma a tela mostra **"Pode retirar o pendrive"**. Se o sistema não oferecer como ejetar, ou recusar (volume em uso), a tela avisa, manda o DJ ejetar pelo sistema e **não** diz que pode retirar. A descarga segue §13.5 (um arquivo por vez, em fluxo).
6b. **Frases (`PSSI`) para o CDJ-3000 e o CDJ-3000X** (issue #91, recurso experimental à parte, desligado por padrão). Com **Frases no Pendrive DJPro** ligado em Ajustes › Recursos experimentais, cada faixa ganha no `.EXT` a seção `PSSI` com a estrutura da música: Intro, Up, Down, Chorus e Outro (humor alto, o de tipos mais simples). A detecção usa só a onda de detalhe (`PWV7`) e a grade que o DJPro já tem, **sem decodificar o áudio de novo** (§13.5; ~70 µs por faixa, medido em `bench_deteccao`): energia por compasso, blocos de 8 compassos alinhados ao primeiro tempo 1, fusão de vizinhos parecidos, primeiro segmento Intro, último Outro, o do meio Chorus nos 30 % mais fortes, senão Down (energia menor que a do segmento anterior) ou Up. Toda frase começa num tempo 1. Faixa curta (menos de 3 blocos) ou sem variação fica **sem** `PSSI` (nunca inventa). A seção é gravada embaralhada, como o Rekordbox 6/7; o validador (§14.2.8 e issue #105) lê as duas formas e confere índices, batidas crescentes e fim. **Não validado em aparelho:** o layout vem de documentação pública, sem exemplo real no repositório; o teste em CDJ-3000/3000X decide se o embaralhamento e os tipos estão certos. Critério de aceite: as frases aparecem no aparelho. Fora do escopo: humores médio e baixo, variantes `Up 3`/`fill`, estilo de luz (`bank`) e o modelo Beat This! para melhorar a grade.

6c. **Grade variável e MP3 VBR** (issue #92, A14). (a) `tempo_map::variable_grid` monta a grade `PQTZ` de um mapa de andamento (trechos com BPM): cada batida leva o BPM do seu trecho, a mudança cai sempre numa batida e a contagem 1–4 segue contínua; a gravação e o validador já aceitavam BPM diferente por batida. A detecção de andamento do DJPro ainda produz um BPM só; o mapa precisa vir de quem chama (edição de grade, futuro). (b) `vbr::VbrSeekTable` monta a tabela `PVBR` de MP3 de taxa variável a partir da posição dos quadros (`mp3::frame_offsets`); o layout é **hipótese** (entrada `i` = byte do quadro em `i/400` da duração), **desligada por padrão** (`ComposeOptions::vbr_seek` vazio) e só deve entrar se o teste em aparelho mostrar busca ruim em VBR com a tabela zerada. **Não validado em aparelho** (teste de 14/12).
7. **Para sair do experimental**, no mínimo: teste manual em hardware documentado (pendrive aberto no Rekordbox 6 e 7 e em CDJ/XDJ, ida e volta, sem perda nem alteração de arquivos), e revisão deste texto. Mesmo depois de validado, estender isso a pendrives que já passaram pelo Rekordbox exige uma **nova decisão de spec**; não é consequência desta.

**Decisões e pontos em aberto** (o que está marcado "decidido" já tem decisão; o que ainda falta está dito em cada item; não implementar antes de fechar):

- Marcador (decidido): tudo que é do DJPro no pendrive fica numa **única pasta oculta `.djpro/` na raiz** (para não poluir a raiz). **Regra:** além de `PIONEER` e `Contents`, que os players exigem, o DJPro **não cria nenhuma outra pasta ou arquivo na raiz**; marcador, descartados e qualquer arquivo oculto futuro do DJPro (índices, registros, temporários) vão dentro de `.djpro/`. O marcador é o arquivo **`.djpro/pendrive.json`**: id aleatório do pendrive, versão do DJPro e data, mais uma **assinatura (HMAC)** feita com uma chave guardada só no DJPro do DJ. Marcador copiado ou editado à mão não confere e o pendrive é recusado. Os players só leem `PIONEER` e `Contents`, então ignoram `.djpro/`. **Chave (decidido):** gerada na primeira preparação e guardada na **pasta de dados do DJPro** (não na área de trabalho e nunca no pendrive); Configurações ganha **Exportar chave** (arquivo para guardar em lugar seguro) e **Importar chave** para o computador novo ou a reinstalação. Sem a chave, o pendrive é **recusado** (na dúvida, recusa) e a tela explica como importá-la; não existe "refazer o vínculo" sem a chave, porque isso anularia a prova. Falta o formato do arquivo de chave exportada e o texto das telas.
- Vestígio do Rekordbox (decidido): o DJPro aceita preparar o pendrive se **não achar** nenhum item conhecido do Rekordbox, e pode haver outros arquivos do DJ. Lista inicial (na raiz, sem diferenciar maiúsculas de minúsculas): `PIONEER`, `.PIONEER`, `Contents`, `.contents`, `rekordbox`, `export.pdb`, `exportLibrary.db`, `exportExt.pdb`, `DEVSETTING.DAT`, `DJMMYSETTING.DAT`, `MYSETTING.DAT`, `MYSETTING2.DAT`. A lista precisa ser **validada em pendrives reais** (Rekordbox 6 e 7) antes de sair do experimental, e **na dúvida o DJPro recusa**.
- Formatar (decidido): o DJPro **nunca formata** o pendrive. Se o sistema de arquivos não servir, ele explica e o DJ formata por conta própria.
- Sistema de arquivos (decidido): **FAT32 e exFAT**; qualquer outro é recusado, com explicação. Falta tratar o limite de 4 GB por arquivo no FAT32 (o DJPro avisa antes de copiar um áudio maior).
- O que o DJPro grava (decidido): a **biblioteca do dispositivo**, as **análises** (grade, waveform, cues) no formato do Rekordbox e as **cópias dos áudios**, nos **dois formatos juntos**: `export.pdb` (aparelhos antigos) e `exportLibrary.db`, o OneLibrary (aparelhos novos), como o Rekordbox 7 já grava. Falta saber qual formato cada modelo de CDJ/XDJ lê (só temos Opus Quad, Omnis Duo e XDJ-AZ como aparelhos do OneLibrary), o formato exato de gravação (não é documentado oficialmente; depende de validação em hardware e no Rekordbox 6 e 7) e a **geração dos arquivos de análise** (grade e waveform), que o DJPro ainda não produz.
- **Recursos experimentais de leitura.** Decidido: a leitura de Device Library (v2) e a do `master.db` do computador só existem como recurso experimental, desligado por padrão e listado nas Configurações. Falta escrever essa exceção de leitura no princípio 1 e no item 3 acima, definir a tela de recursos experimentais e o que cada recurso mostra ao ser ligado. A leitura do `master.db` é a próxima task.
- Desfazer e apagar (decidido): o DJPro **nunca apaga** arquivo do pendrive. Remover algo no DJPro só tira da cópia de trabalho; ao aplicar, o que sairia do pendrive é **movido para `.djpro/trash/`** (dentro da pasta única do DJPro, fora de `PIONEER` e `Contents`, então CDJ/XDJ e Rekordbox não a listam), com a data da remoção no caminho (`.djpro/trash/AAAA-MM-DD/Contents/Artista/faixa.mp3`), o que permite restaurar no mesmo lugar. Arquivos de análise antigos não são guardados (o DJPro os refaz). Desfazer é restaurar o backup anterior. O DJ esvazia a pasta sempre manualmente, fora do DJPro.
- Visibilidade (decidido): o recurso nasce **desligado**, em Configurações › Recursos experimentais (a mesma lista dos demais recursos experimentais). O DJ liga conscientemente, vê um aviso do risco, e o selo **Experimental** aparece em toda tela do recurso. Falta o texto do aviso e o desenho da tela (Penpot).

#### 14.2.9 Ler pendrive do Rekordbox (experimental, somente leitura)

> **Estado: experimental (beta).** Recurso `device_library` em Ajustes › Recursos experimentais: **desligado por padrão**, com aviso ao ligar e selo **Experimental** em toda tela dele.

**Objetivo.** O DJ tem um pendrive de show feito pelo Rekordbox e quer **trazer a biblioteca para o DJPro**: faixas, metadados, grade, hot cues, memory cues, loops, waveforms e playlists. Depois, gera um Pendrive DJPro novo (§14.2.8) com tudo convertido.

**Exceção de leitura ao princípio 1.** Só nesta via o DJPro **abre para leitura** um pendrive que já passou pelo Rekordbox. Regras:

1. **Somente leitura, sem exceção.** O DJPro não grava, não cria pasta e não renomeia nada no pendrive de origem, nem `.djpro/`. A API de leitura (`djpro-pendrive-guard::readonly`) não tem função de escrita e só lê dentro de `PIONEER/` e `Contents/`, sem seguir `..` nem vínculos que saiam do pendrive.
2. **O que lê:** `PIONEER/rekordbox/export.pdb` e/ou `exportLibrary.db`, os `ANLZ` de cada faixa e os áudios em `Contents/`. **Não** lê o `master.db` do computador (continua fora do escopo até uma decisão própria).
3. **Prévia antes de importar** (princípio 2): mostra "N faixas, N já estão na biblioteca, N novas, N com cues diferentes". Nada entra na biblioteca sem confirmação.
4. **Reversível:** tudo que entra na biblioteca do DJPro é uma ação do histórico (§4.4) e pode ser desfeita. O pendrive de origem não muda, então não há o que desfazer nele.
5. **Cues e grade** são convertidos para a linha do tempo canônica (§10.7), como na importação do XML. Se a faixa já tinha cues, o app mostra as diferenças e pergunta como mesclar.
6. **Faixas novas** (que a biblioteca ainda não tem): só entram se o DJ marcar a opção de copiá-las. O áudio vai para `<pasta de músicas>/Rekordbox - <nome do pendrive>/`, com a estrutura de `Contents/`, **sem sobrescrever** (nome ocupado ganha ` (2)`), e o lote é uma ação `file_op` do histórico (desfazer manda as cópias para a lixeira). O pendrive de origem não muda.
7. **O Pendrive DJPro novo** continua sendo criado do zero (§14.2.8): importar de um pendrive do Rekordbox **não** o torna um Pendrive DJPro.
8. **Para sair do experimental**: conferência com pendrives reais do Rekordbox 6 e 7 (pdb e OneLibrary), ida e volta em CDJ/XDJ, e revisão deste texto.

#### 14.2.10 Projeto no Pendrive DJPro (proposta, a validar em hardware)

> **Estado: proposta de spec (issue #100).** Nada aqui está implementado nem validado em aparelho. Depende de §14.2.8 (Pendrive DJPro), §5 (área de trabalho), §7.8 (relocalização) e §13.5 (E/S em disco). Os pontos marcados **(decidido, rever)** foram fechados por inferência das preferências do DJ (estabilidade, não corromper arquivos, não duplicar músicas) e estão listados no PR para revisão.

**Objetivo.** Hoje o `.djpro` mora no computador e o pendrive é só destino da exportação. O DJ quer **levar o projeto junto das músicas**: ligar o pendrive em outro computador e abrir o projeto direto dele, com os caminhos resolvidos, e sem que o pendrive tenha duas cópias das faixas (uma do DJPro, outra do Rekordbox).

##### Os dois modos

| | **Projeto local** (como hoje) | **Projeto no pendrive** (novo) |
|---|---|---|
| Arquivo `.djpro` | No computador, onde o DJ salvou | No Pendrive DJPro, dentro de `.djpro/` (ver "Onde fica") |
| Músicas | Nas pastas de origem do computador | Em `Contents/` do próprio pendrive |
| Caminhos das fontes | Relativos ao `.djpro`, com `absolute_hint` (§5.2) | **Sempre relativos ao `.djpro`**; sem `absolute_hint` de letra de unidade |
| Cache (`library.db`, `artwork/`) | Ao lado do `.djpro` (`Nome.djpro.d/`) | **No computador**, na pasta de dados do DJPro, por id do pendrive (ver "Cache") |
| Pode ser aberto | Em qualquer momento | Com o pendrive conectado |

##### Onde fica o arquivo do projeto (decidido, rever)

1. O arquivo é **`.djpro/projeto.djpro`**, dentro da pasta única do DJPro no pendrive. Motivo: a regra do §14.2.8 diz que o DJPro **não cria nenhuma outra pasta ou arquivo na raiz** além de `PIONEER` e `Contents`; criar um `Nome.djpro` solto na raiz a quebraria e poluiria o pendrive que o DJ leva aos aparelhos. A consequência é perder o duplo clique a partir da raiz: o DJPro oferece **Abrir projeto do pendrive**, que lista os pendrives conectados com projeto (ver "Abrir"). A alternativa de um `.djpro` visível na raiz fica registrada como decisão aberta no PR.
2. Só pode existir projeto no pendrive num **Pendrive DJPro** (com marcador, §14.2.8). Pendrive que já passou pelo Rekordbox e não tem marcador **nunca** recebe projeto, nem por pedido do DJ.
3. Há **um** projeto por pendrive. O nome vem do marcador e pode ser trocado; o arquivo mantém sempre o mesmo caminho.
4. O arquivo segue o formato de §5 (TOML, `format_version`, gravação atômica, `.bak` na migração). Em disco de pendrive a gravação segue §14.2.8 item 6a (descarga do arquivo e da pasta antes e depois de renomear).

##### Onde ficam as músicas e como convivem com o Rekordbox (decidido, rever)

1. As faixas ficam **só em `Contents/`**, a pasta que os aparelhos e o Rekordbox já usam. O DJPro **não cria pasta própria de músicas** e **nunca guarda uma segunda cópia** das faixas dentro do pendrive. As duas pontas apontam para o mesmo arquivo: o `export.pdb`/`exportLibrary.db` gravados pelo DJPro (§14.2.8) referenciam `Contents/...` e o projeto referencia o mesmo `Contents/...`.
2. A única fonte do projeto no pendrive é `path = "../Contents"` (relativo a `.djpro/`), `recursive = true`. O DJPro **não aceita** adicionar fonte fora do pendrive a um projeto no pendrive (o projeto deixaria de ser portátil); para isso, existe o projeto local.
3. A estrutura abaixo de `Contents/` vem do modelo de pastas da exportação (§9.1), como em `Contents/Artista/faixa.mp3` (mesmo formato do `.djpro/trash/` do §14.2.8).
4. **Sem duplicar:** ao levar faixa do computador para o pendrive, a faixa só é copiada se não houver uma idêntica em `Contents/` (mesma identidade: tamanho + `quick_hash`, depois `audio_hash`, §7.8). Se houver, o DJPro **liga** a faixa do projeto ao arquivo existente e não copia. O mesmo vale para faixas que o Rekordbox ou o próprio DJPro já trouxeram.
5. **Nunca** escreve, apaga ou renomeia nada em `PIONEER/` por causa do projeto. Quem grava `PIONEER/` continua sendo só o fluxo "Aplicar no pendrive" (§14.2.8 item 4), com prévia, backup e confirmação.
6. Gravar tags **nos áudios** do pendrive (§10.6) segue o mesmo fluxo: a edição fica no banco local e só vai ao arquivo em **Aplicar no pendrive**, com backup; nunca "ao salvar a célula".

##### Cache no computador, não no pendrive (decidido, rever)

`Nome.djpro.d/` (§5.1) cresce, é regravado a cada análise e faria o pendrive sofrer com escrita pequena e frequente (FAT32/exFAT, memória flash). Por isso, no projeto do pendrive o cache (`library.db`, `artwork/`) vive em `<dados do DJPro>/projetos-pendrive/<id do pendrive>/`, onde `<id>` é o id aleatório do `.djpro/pendrive.json`. Consequências:

- Em outro computador o cache não existe: o DJPro faz o **escaneamento** do `Contents/` (leitura sequencial, §13.5) e reconstrói índice e análises. Análises que já estão gravadas no pendrive (grade, waveform e cues no formato do Rekordbox) serão aproveitadas quando o DJPro souber ler o que ele mesmo gravou; antes disso são refeitas.
- O que **só** existe no cache (notas, gênero confirmado, histórico) **não viaja** com o pendrive neste PR. Levar isso junto é o **pacote portátil (#103)** e religar por assinatura é #104. A tela avisa isso ao abrir num computador novo ("este computador ainda não conhece este pendrive"), sem prometer o que não existe.
- Apagar o cache nunca perde músicas nem o projeto.

##### Abrir o projeto, mesmo com a letra da unidade diferente

1. O caminho das fontes é resolvido **a partir da pasta do `.djpro`**, nunca de uma letra de unidade guardada. `E:\.djpro\projeto.djpro` e `F:\.djpro\projeto.djpro` resolvem `../Contents` para `E:\Contents` e `F:\Contents`, respectivamente. Os caminhos das faixas no banco são "raiz da fonte + caminho relativo" (§7.8, princípio 2), então trocar a raiz não toca nas faixas.
2. **Áreas recentes** guarda o id do pendrive e o último ponto de montagem. Se o pendrive voltar com outra letra ou outro ponto, o DJPro o acha pelo id (lê o `.djpro/pendrive.json` dos volumes removíveis conectados) e abre o projeto sem pedir "Reconectar pastas".
3. **Abrir projeto do pendrive** (tela inicial): lista os volumes removíveis conectados que têm `.djpro/projeto.djpro`. Leitura apenas dessa pasta; os outros volumes não são abertos.
4. **Chave (decidido, rever):** abrir o projeto para **ver, ouvir e escanear** exige só que o `.djpro/pendrive.json` exista e seja do formato esperado, porque isso é leitura de arquivo criado pelo próprio DJPro e é o que permite abrir em outro computador (critério de aceite da #100). **Qualquer gravação no pendrive** (aplicar, mover para `.djpro/trash/`, converter) continua exigindo o HMAC válido (§14.2.8): sem a chave, o botão **Aplicar** fica desligado e a tela explica como importar a chave. A leitura não cria nem altera nada no pendrive (nem `.djpro/`).
5. Pendrive sem marcador, com marcador ilegível ou de versão futura: o projeto **não abre**; a tela explica o motivo e não toca em nada.
6. Se o pendrive tiver trava de escrita ou o sistema o montou somente leitura, o projeto abre **somente leitura** e avisa.
7. Pendrive removido com o projeto aberto: o app congela as operações de escrita, avisa e não perde o cache; ao reconectar, retoma (reabre a leitura; nada gravado pela metade, §14.2.8 item 6a).

##### Converter local ⇄ pendrive

Sempre **copiando**, em prévia primeiro (princípio 2), como uma ação do histórico (`file_op`, desfazer manda as cópias para a lixeira) e **sem apagar o original**.

- **Local → pendrive** ("Levar este projeto para o pendrive"): o DJ escolhe o Pendrive DJPro; a prévia mostra faixas a copiar, faixas que já existem em `Contents/` (não copiadas, item 4 acima), espaço necessário e livre, arquivos acima de 4 GB em FAT32 (que não são copiados e entram no relatório) e nomes inválidos para FAT/exFAT. Depois de confirmar, o DJPro copia as faixas (uma por vez, em ordem de caminho, §13.5; nome ocupado ganha ` (2)`; nunca sobrescreve), grava `.djpro/projeto.djpro` com as fontes relativas e deixa o projeto local intacto. Gravar `export.pdb`/`exportLibrary.db` **não** faz parte desta conversão: continua sendo "Aplicar no pendrive".
- **Pendrive → local** ("Trazer este projeto para o computador"): o DJ escolhe a pasta de destino; o DJPro copia `Contents/` (mesmas regras), cria o `.djpro` local com as fontes relativas e `absolute_hint`, e **não altera o pendrive**.
- Não existe "mover": converter nunca remove nada de nenhum dos lados.
- **Quem junta dois projetos** (consolidar fontes e duplicatas) é a #102; **o pacote com notas e histórico** é a #103; **religar pela assinatura** é a #104. Esta seção define só o formato do projeto no pendrive e os caminhos.

##### Interação com outros recursos

- **Exportação "no lugar" (§9.4, PR #38):** num projeto de pendrive, o modo "apenas renomear no lugar" dentro de `Contents/` fica **desligado** por padrão (renomear arquivo que `export.pdb` referencia quebra a biblioteca do aparelho) e só vale por "Aplicar no pendrive", que também atualiza a biblioteca do dispositivo.
- **Importar pendrive do Rekordbox (§14.2.9):** continua somente leitura e **não** transforma o pendrive de origem em projeto; importar traz as faixas para um projeto local, que depois pode ser levado para um Pendrive DJPro novo.
- **Segurança (§14.2.1):** nada nesta seção abre, lê ou grava `master.db`, `ANLZ` ou `share` de uma biblioteca do Rekordbox do computador.

##### Desempenho (§13.5)

Pendrive conta como disco lento: escaneamento e cópia em **1 operação de E/S por vez**, em ordem de caminho, arquivo inteiro para a RAM antes de analisar; abrir o projeto lê só o `.djpro` (poucos KB) e o marcador, sem escanear; o escaneamento é sob demanda e incremental (tamanho + data, depois `quick_hash`). O benchmark `bench_analises`/`DJPRO_BENCH_DIR` cobre o escaneamento em pendrive real; não se declara ganho sem medição.

##### Critérios por PR

1. **Spec (este PR).** Seção §14.2.10 e decisões listadas.
2. **Núcleo:** resolução de fontes relativa à pasta do `.djpro`; localização de volume por id do marcador; cache em `projetos-pendrive/<id>/`; abertura somente leitura sem chave; testes com pasta simulada trocando a "letra" (outro diretório raiz), pendrive sem marcador, marcador inválido, somente leitura e remoção no meio.
3. **Abrir e criar na interface:** "Abrir projeto do pendrive", Áreas recentes por id, avisos de computador novo e de somente leitura (mock `/?mock&pendrive`), textos em `locales/*/*.ftl`.
4. **Converter local ⇄ pendrive:** prévia, cópia sem duplicar, relatório (4 GB, nomes, espaço), histórico e desfazer; benchmark em disco lento.
5. Cada PR informa o que **não foi validado em aparelho** e em Windows/macOS/Linux reais.

**Em aberto.** Arquivo `.djpro` visível na raiz do pendrive (hoje: dentro de `.djpro/`); levar notas e histórico junto sem pacote (hoje: só o #103); como o app aproveita as análises que ele mesmo gravou no pendrive.

### 14.3 Demais softwares

Exibidos na tela de integrações com selo **Em breve** (logo em cinza, cartão desabilitado, botão "Avise-me" opcional):

- Serato DJ (tags GEOB nos próprios arquivos + `_Serato_` crates)
- VirtualDJ (`database.xml`)
- Engine DJ (banco SQLite `m.db`)
- Traktor (`collection.nml`)

### 14.4 Pro DJ Link (experimental)

Escuta passiva da rede dos CDJ/XDJ para registrar o que tocou e, mais adiante, aplicar um perfil de
My Settings a um player. O detalhamento (fases, regras, testes em aparelho) está em
[`PRO_DJ_LINK.md`](PRO_DJ_LINK.md), fora deste arquivo de propósito. Nada é enviado a aparelho nas
fases 1 a 3; a fase 4 vem desligada e só envia com confirmação explícita.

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
| Assinatura e duplicatas | Assinatura completa (hashes + fingerprint) < 0,5 s por faixa, no mesmo passe de decodificação do BPM; em HD USB, vazão de leitura ≥ 50% da leitura sequencial do disco (um leitor por vez, §13.5); detecção de duplicatas sobre 100 mil faixas < 10 s; nenhum falso "Idêntico" ou "Mesmo áudio" (são comparações exatas de hash) |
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
| Memória | Processos pesados usam memória limitada e independente do tamanho da biblioteca (fila de tamanho fixo, workers por memória livre, §13.5); análise de 100 mil faixas sem passar de ~512 MiB por worker |
| Observabilidade | Logs locais rotativos (`tracing`), "Exportar relatório de diagnóstico" para suporte |

---

## 19. Testes e qualidade

- **Unitários** em cada crate (templates de exportação, parser de nome de arquivo, mapeamento de tags por formato, normalização de gêneros).
- **Corpus de áudio de teste** (faixas livres de direitos/geradas sinteticamente com BPM conhecido) para regressão de BPM, tom e conversão.
- **Testes de ida e volta de tags**: gravar → ler → comparar em todos os formatos suportados; ler no Rekordbox/XDJ (checklist manual em hardware antes de cada release).
- **Testes de propriedade** (`proptest`) para geração de caminhos: nunca gerar nome inválido, nunca colidir silenciosamente.
- **E2E da UI** com WebDriver (tauri-driver) cobrindo o fluxo de primeira execução e o Garimpo.
- **Benchmarks** (`criterion` ou teste `#[ignore]`) para scan, assinatura, análise e geração da prévia de exportação, com a regra de §13.5: mede-se antes de otimizar e o PR mostra o resultado.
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
- Rekordbox via XML (importar/exportar): implementado, mas **recolhido como "Em breve"** até o fluxo seguro de §14.2 ser validado; demais softwares também como "Em breve"

### Fase 2 — v1.0
Módulos de tom, energia/drop, loudness, gênero (ONNX + aprendizado local) e similaridade por embedding (painel "Parecidas", "Próxima faixa"); listas inteligentes; perfis de exportação; editor de paleta completo; exportação incremental.

### Fase 3 — Expansão
Mobile (Android/iOS) focado no Garimpo; integrações Serato, VirtualDJ, Engine DJ, Traktor; leitura de Device Library (experimental); Pendrive DJPro (escrita em pendrive dedicado, experimental, fase a confirmar; §14.2.8); módulos online opcionais; módulos de terceiros em WASM; novos idiomas.

---

## 21. Decisões em aberto

| # | Questão | Recomendação inicial |
|---|---|---|
| 1 | Nome definitivo do produto | "DJPro" como nome de trabalho; verificar marca registrada antes de publicar |
| 2 | Nome do modo de triagem | "Garimpo" |
| 3 | Gravação de tags: automática ou manual por padrão? | Manual no MVP (mais seguro), automática como opção |
| 4 | WAV também é suportado por XDJs mais novos — manter conversão como padrão? | Sim, mas o resultado do scan mostra o equipamento alvo e permite desligar |
| 5 | Modelo de gênero: treinar próprio ou usar modelo pré-treinado? | Começar com embeddings pré-treinados de licença permissiva + kNN sobre as classificações do usuário; avaliar licenças antes |
| 6 | Ler ou escrever direto no banco do Rekordbox 6/7 | Descartado: o DJPro nunca abre nem escreve em arquivos do Rekordbox (§14.2.1); XML é o caminho suportado pelo próprio Rekordbox |
| 7 | Modelo de negócio (gratuito, pago, freemium) | Decidido em 2026-12: o código é GPL-3.0-or-later e o autor, único detentor dos direitos (contribuições entram sob o CLA), pode lançar uma edição paga à parte. Dependências copyleft (LAME/LGPL) e modelos de ML precisam ser reavaliados antes de qualquer edição fechada |
| 8 | O que o Rekordbox faz ao reimportar a mesma pasta `DJPro` no XML (duplica, atualiza ou ignora)? | Testar nas versões 6 e 7 antes de liberar (§14.2.6) |
| 9 | O DJPro deve oferecer cópia somente-leitura da pasta de dados do Rekordbox como backup extra? | Não no início: o backup oficial do Rekordbox é obrigatório no checklist; reavaliar depois |
