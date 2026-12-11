# Arquitetura do DJPro

Documento vivo. A especificação do produto está em [ESPECIFICACAO.md](ESPECIFICACAO.md); este arquivo descreve **como o código está organizado e por quê**.

## Visão geral

```
app/ui (Svelte 5 + TS)  ──invoke/eventos──▶  app/src-tauri (djpro-app)
                                                   │
             ┌───────────────┬──────────────┬──────┴───────┬──────────────────┐
             ▼               ▼              ▼              ▼                  ▼
        djpro-db       djpro-modules   djpro-integrations  djpro-audio …   djpro-i18n
             │               │              │              │
             └───────────────┴──────┬───────┴──────────────┘
                                    ▼
                               djpro-core   (domínio puro, sem I/O de áudio/banco/UI)
```

**Regra de dependência:** as setas só apontam para baixo. `djpro-core` não depende de nenhum crate interno. Nenhum crate de domínio depende de `djpro-app` ou do Tauri. Isso mantém o núcleo testável e reutilizável pela CLI.

## Crates

| Crate | Responsabilidade | Status |
|---|---|---|
| `djpro-core` | Tipos de domínio, ids tipados, área de trabalho (`.djpro`), contratos de jobs e histórico | Base pronta |
| `djpro-db` | SQLite: esquema, migrações, repositórios | Esquema v1; consultas (`query`), edição em lote com desfazer/refazer (`edit`), gêneros (`genres`), gravação de tags (`writeback`), histórico |
| `djpro-i18n` | Fluent; carrega os mesmos `.ftl` da UI | Pronto |
| `djpro-modules` | Trait `Module`, registro, módulos embutidos | Contrato + motor de padrões de nome de arquivo (§10.4) |
| `djpro-integrations` | Trait `DjSoftware`; Rekordbox (gerador e leitor de `rekordbox.xml`) + "em breve" | Exportar e importar XML (§14.2) |
| `djpro-pendrive` | Formatos binários do Pendrive DJPro (§14.2.8), só bytes, sem decidir qual dispositivo abrir: moldura ANLZ (grade, cues PCOB/PCO2), `export.pdb` (DeviceSQL) e `exportLibrary.db` (OneLibrary, SQLCipher sem biblioteca nativa) | Leitura e escrita validadas contra uma exportação real; ondas, cues e grade de uma faixa (ANLZ) conferidos com o Rekordbox no mesmo áudio; `settings` confere (cabeçalho, tamanho, CRC16) e repassa sem alterar `MYSETTING`/`MYSETTING2`/`DJMMYSETTING`/`DEVSETTING` (#89, etapa 1; ainda sem arquivo real); `compose` monta a lista de arquivos e cópias de áudio (sem tocar em disco), mas ainda não grava em pendrive nem passa por aparelho |
| `djpro-pendrive-guard` | Guarda do Pendrive DJPro (§14.2.8): chave HMAC na pasta de dados (exportar/importar), marcador assinado `.djpro/pendrive.json`, vestígios do Rekordbox, sistema de arquivos aceito (FAT32/exFAT; nunca formata). `prepare` só cria `.djpro/`; `open` só lê. `sync`: prévia (`plan`: adicionar, substituir, descartar, conflitos, limite do FAT32), `apply` com backup automático na pasta de dados, descarte para `.djpro/trash/`, volta sozinho se falhar, `restore` e retenção dos 10 últimos backups; o manifesto `.djpro/manifest.json` separa o que é do DJPro do que é do DJ. Erros com código estável para a UI | Pronto (só testes com pastas temporárias; nenhuma tela ainda; falta ligar ao catálogo e registrar no histórico) |
| `djpro-device-import` | Importar uma Device Library do Rekordbox (pendrive) para a biblioteca (§14.2.9, experimental): `build_plan` (prévia, só lê) e `apply` (grava só na biblioteca do DJPro, com histórico). Usado pelo CLI (`pendrive-import`) e pelos comandos `device_import_*` | Faixas que já estão na biblioteca: metadados, cues, grade, playlists |
| `djpro-package` | Pacote portátil `.djpropack` (§7.10): ZIP com manifesto, playlists, configuração e, opcionalmente, as músicas; exportar, abrir, extrair (sem sobrescrever) e aplicar na biblioteca nova | Pronto (testado com pastas temporárias; sem validação entre sistemas) |
| `djpro-export` | Planejamento puro da exportação (§9): blocos de pasta, tokens de nome, limpeza de nomes, conflitos e árvore de prévia | Pastas + nomes + prévia |
| `djpro-scan` | Varredura de pastas, hash rápido e completo (`full_hash`), leitura de tags em paralelo, rescan incremental, ausentes | Pronto (§7.1–7.3) |
| `djpro-audio` | Decodificar (symphonia), waveform em 3 bandas, assinatura de arquivo, conversão para MP3 320 (LAME); reprodução nativa virá depois | Decodificação, waveform (§10.7), MP3 (§8) |
| `djpro-tags` | Ler/gravar tags (ID3v2 em WAV/AIFF), instantâneo das originais; capa (`artwork`: ler/gravar a imagem, miniatura, normalização para CDJ) | Leitura e escrita (§10.6), capa (§10.5) |
| `djpro-analysis` | DSP puro sobre PCM: assinatura (hash do áudio BLAKE3 + fingerprint Chromaprint) e comparação; BPM (fluxo espectral + pente de batidas); tom e energia virão | Assinatura (§7.4), BPM (§13.3) |
| `djpro-cli` | Binário `djpro`, acesso headless a tudo | `init`, `info`, `modules`, `scan` |
| `djpro-app` | Tauri: comandos IPC, estado, eventos | Área de trabalho, fontes, escaneamento em segundo plano |

## Padrões

### Erros
- Cada crate de biblioteca tem seu `Error` com `thiserror`. `anyhow` só em binários (CLI).
- Erros que chegam à UI viram `IpcError { code, detail }`. O `code` é estável e a UI mostra `t("erro-" + code)`. O `detail` vai para o log, nunca para a tela.

### Ids
- Nada de `i64`/`String` cru entre camadas: `TrackId`, `RecordingId`, `GenreId`… (`djpro_core::ids`).
- Ids de banco são o rowid; o que cruza máquinas (área de trabalho) usa UUID v7.

### Banco
- Todo SQL mora em `djpro-db`, em repositórios (funções livres que recebem `&Connection`).
- Migrações em `crates/djpro-db/migrations/NNN_nome.sql`. **Nunca editar uma migração publicada**; criar outra.
- O banco é cache reconstruível, com duas exceções: histórico e edições ainda não gravadas nos arquivos.

### Histórico e desfazer
- Toda mutação de estado registra uma ação (`djpro_db::history::record_in`) com a lista de alterações, **na mesma transação** da mudança. Sem isso, não entra.
- Edição de metadados passa por `djpro_db::edit::apply` (ou `apply_each`, com valores por faixa), que já registra a ação. Operações de gênero (`djpro_db::genres`) também. Desfazer/refazer (`edit::undo`/`redo`) reaplicam os valores antigos/novos de faixas e gêneros (ações `metadata` e `genre`); uma ação nova descarta o "refazer".
- Assinatura: `djpro_audio::signature_of_file` decodifica uma vez e alimenta hash + fingerprint no mesmo passe; o app lê os arquivos em sequência para a memória (1 leitor em HD, mais em SSD, `workers.rs`) e analisa em paralelo num pool limitado (`file_pipeline.rs`, o mesmo de BPM, tom e energia; `signature_start`, eventos `signature://*`; spec §13.5). Benchmark: `cargo test -p djpro-app --release -- --ignored --nocapture bench_assinatura` e `djpro_db::signature` guarda. Faixa que falha é registrada sem hash, para não ser refeita. Versão em `SIGNATURE_VERSION`: mudou, recalcula.
- Conversão (`djpro_audio::mp3` + `djpro_db::conversion`): MP3 ao lado do original, nunca sobrescreve, tags em ID3v2.3 e metadados copiados do banco; cada lote é uma ação `file_op` (`create`). O LAME é LGPL (decisão em aberto na spec §21: vincular estaticamente exige cuidado de licença).
- Exportação (`djpro-export` planeja; `djpro_db::export` lista e registra; o app copia): só copia, nunca sobrescreve arquivo diferente, e é incremental (mesmo tamanho no destino = já exportado). A execução é uma ação `file_op` sem faixas associadas (`FileOp.track = None`).
- Operações em arquivos (duplicatas → lixeira do SO; conversão e exportação → arquivos criados) são ações `file_op` na mesma pilha de Ctrl+Z: `djpro_db::duplicates` registra e dá baixa no banco; o app (`duplicates::file_history_step`) restaura/reenvia os arquivos pela lixeira antes. `edit::undo` recusa uma ação `file_op` para nunca reverter só o banco.
- Similaridade básica (§7.6, MVP sem modelo de embedding): `djpro_analysis::timbre` tira 31 números por faixa (média e desvio de 13 MFCC, centroide, rolloff, planura, fluxo espectral e variação de volume), no **mesmo passe** de decodificação da assinatura (`djpro_audio::analyze_file`). O vetor fica em `track_embedding` (modelo `timbre`, `f32` LE; vazio = não deu para calcular). `signature::pending/coverage` contam a falta do timbre, então "Analisar áudio" faz as duas coisas. `djpro_analysis::similarity::rank` padroniza cada dimensão pela biblioteca (z-score), compara pelo cosseno e soma com BPM (aceita meio/dobro tempo) e tom (`djpro_core::keys`, roda Camelot), com pesos da UI. A busca carrega todos os vetores a cada chamada (suficiente até dezenas de milhares de faixas; índice em memória fica para o embedding).
- Comparar A/B (§7.5): `duplicates_align` alinha as versões de um grupo pelo trecho coincidente mais longo das fingerprints (`signature::offset_ms`, precisão de um item, ~0,12 s); a UI (`ABCompare.svelte` + `abcompare.ts`) toca todas juntas com `<audio>` mudo, menos a escolhida, e reposiciona a versão ao trocar se ela derivou mais de 40 ms.
- Capa (§10.5): imagens deduplicadas pelo hash (BLAKE3) em `<cache>/artwork/<hash>.<ext>` + miniatura `<hash>.thumb.jpg` (256 px; JPEG e não WebP porque o codificador WebP do crate `image` só faz sem perdas, e a miniatura ficaria várias vezes maior); `djpro_db::artwork` registra. Trocar a capa é o campo `artwork` de `edit::apply` (valor = id da imagem), então lote, histórico e Ctrl+Z vêm de graça. A capa embutida é lida em segundo plano depois de abrir a área e de escanear (`artwork_checked`, migração 006), sem virar edição. Gravar as tags só mexe nas imagens do arquivo se a capa foi editada (`artwork_edited`); antes de trocar, a capa original vai para o cache e o hash fica no backup (`TagData.artwork_hash`). A conversão para MP3 leva a capa normalizada (JPEG quadrado ≤ 800 px). A UI lê as miniaturas pelo protocolo `asset:` (`artwork_dir` libera só essa pasta).
- Edições ficam no banco com `dirty = 1` até a gravação nas tags (spec §10.6). Gravar passa por `djpro_db::writeback` (pendências, backup em `original_tags`, baixa + ação `tag_write` na mesma transação) e `djpro_tags::write` (copia, grava na cópia, troca atômica). A ação `tag_write` fica fora da pilha de desfazer; desfazer uma edição já gravada volta a marcar a faixa como pendente.

### Contrato IPC
- Tipos que cruzam a fronteira com a UI derivam `serde` no crate de origem e têm espelho em `app/ui/src/lib/ipc`. Testes `ipc_contract` (em `djpro-db`) desserializam o JSON exatamente como a UI envia — atualize-os junto com os tipos TS.

### Jobs
- Operações longas recebem um `CancelToken` e um `&dyn ProgressSink`. Verificar cancelamento entre itens.

### Módulos de automação
- Implementam `djpro_modules::Module`, produzem `Suggestion` com confiança (e `details` em JSON, guardado como artefato). O BPM roda em segundo plano (`bpm_start`, eventos `bpm://*`), grava em `suggestion` (`djpro_db::suggestions`) e aceitar passa por `edit::apply_each` com origem `module:bpm`. Nunca escrevem direto na faixa: quem decide aplicar é a política configurada + o usuário.

### i18n
- Nenhum texto visível fora de `locales/<idioma>/*.ftl`. Chaves em kebab-case `<tela>-<elemento>`.
- `pnpm lint:i18n` e o teste `locales_have_same_keys` falham se faltar chave.

### UI
- Svelte 5 com runes. Estado em `lib/stores/*.svelte.ts` (objeto `$state` + funções). Navegação em `stores/router.svelte.ts`.
- `invoke`/`listen` só em `lib/ipc`. Componentes não chamam o Tauri direto.
- Prévia de áudio: o comando `track_audio_path` libera só aquele arquivo no protocolo `asset:` (escopo inicial vazio) e a UI toca com `<audio>`; em `?mock` o tempo corre num relógio simulado. Formatos que o WebView não decodifica (AIFF) avisam em vez de tocar.
- Verificar pasta (`folder_check`): compara uma pasta com a biblioteca sem importar — idêntico por hash rápido + tamanho; mesma música por artista/título do nome do arquivo, com a qualidade (melhor, igual ou pior). Fingerprint entra depois.
- Relocalização (`djpro_db::relocate` + `djpro_scan::relocate`, CLI `relink`/`remap-source`/`sources`): religar uma faixa ausente muda só o endereço (fonte + caminho relativo) e mantém nota, cues, histórico e análises; achados por conteúdo (hash rápido/completo) com tamanho igual, ou por caminho/nome quando não há hash. Ações `config` na pilha do Ctrl+Z (campos `location`, `status`, `root_path`). Faixa "limpa" (só dados do escaneamento) no endereço novo é absorvida; com dados do usuário, a religação é recusada.
- Tela "Reconectar pastas" (`app/src-tauri/src/relocate.rs`, `screens/Reconnect.svelte`): lista as pastas com `source_overview` (faixas e ausentes por pasta) e se existem neste computador; "Indicar onde está…" mostra a prévia (`revalidate`) antes de trocar a raiz; a busca de ausentes roda fora da thread da UI, com conexão própria e cancelável, e só oferece religar arquivos dentro das pastas da biblioteca. A Biblioteca mostra um aviso quando alguma pasta não é encontrada.
- Cues (`djpro_db::cues`): pertencem à gravação (`recording`), em ms canônicos; cada arquivo tem `track_recording.offset_ms`, e a API fala em posição de arquivo. `link_to_recording` liga outra faixa à mesma gravação (o alinhamento por fingerprint/xcorr, que calcula o deslocamento, ainda não existe). Cada alteração é uma ação `cue` guardando o cue inteiro em JSON (campo `exists`), na pilha do Ctrl+Z. Loops são cues `loop` com `length_ms` (10 ms a 120 s): com slot A–H são hot loops (dividem os slots com os hot cues; marcar o slot troca o que estava lá), sem slot são loops de memória. Na UI o tamanho é em tempos (1/4 a 64, `beatgrid.ts`); o banco guarda ms. No Rekordbox viram `POSITION_MARK Type="4"` com `End`; no manifesto, `kind: "loop"` + `length_ms` (campo opcional: leitores antigos ignoram loops). O loop ativo (repetição) é estado só da UI: ao cruzar o fim, o playhead volta ao início.
- Garimpo: cada decisão é uma edição comum (`tracks_update` com origem `garimpo`), então vale o Ctrl+Z global. "Marcar para remover" é o campo `review` (migração 004), que não deixa a faixa pendente de gravação e alimenta a visão "Para revisar". A tela só mantém a fila (foto de até 2000 faixas) e o resumo da sessão.
- Temas: `themes/` (tokens, `applyTheme`, validação e contraste, puros e testados), `stores/theme.svelte.ts` (tema ativo + paletas do usuário em `localStorage`; exportar/importar como JSON). Temas embutidos são imutáveis: o usuário edita uma cópia.
- Dados binários grandes (waveform) vão como `ArrayBuffer` (`tauri::ipc::Response`), nunca como JSON; o formato `DJW1` está em `djpro-audio::waveform` e `lib/waveform.ts`.
- Operações longas: o comando retorna na hora e o resultado chega por eventos (`scan://progress`, `scan://done`, `scan://failed`).
- **Modo simulado:** `pnpm --dir app/ui dev` e abrir `http://localhost:1420/?mock` roda a UI no navegador com um backend falso (`lib/dev/mock.ts`). Serve para trabalhar no visual sem compilar o Rust. Todo comando IPC novo ganha uma simulação lá.
- Cores, raios e fontes só por variáveis CSS do tema (`var(--accent)`). Nada de cor fixa em componente.
- Ícones em `components/ui/Icon.svelte`; ilustrações em `lib/illustrations/`.

### Comportamento nativo e menus de contexto
- `lib/native.ts` (`installNativeFeel`, chamado em `main.ts`) tira o jeito de navegador: o menu do `WebView` (voltar, recarregar, inspecionar) nunca aparece, e em builds de produção os atalhos de navegador (F5, Ctrl+R/P/U/S/F, F12, zoom) ficam bloqueados. Em desenvolvimento só o menu e o zoom por roda são bloqueados, para recarregar e inspecionar continuarem à mão.
- Clique direito mostra o menu do app: `showMenu(e, itens)` (`stores/contextMenu.svelte.ts`) abre o `ContextMenu.svelte`, que fecha com Esc, clique fora, rolagem ou troca de janela e aceita setas e Enter. Campos de texto ganham Recortar/Copiar/Colar/Selecionar tudo automaticamente.
- Lógica pura (posição, navegação, limpeza de separadores) em `lib/contextmenu.ts`; os menus da biblioteca em `lib/menus.ts` (faixa) e `Sidebar.svelte` (gêneros, listas, pastas). Menu novo: monte a lista de itens, só com ações que existem, e chame `showMenu` em `oncontextmenu`. Atalho só aparece no item se o atalho de fato existe.
- "Mostrar na pasta" é o comando `track_reveal`/`folder_reveal` (`src-tauri/src/reveal.rs`), que só abre o gerenciador de arquivos.

### Qualidade
- `cargo fmt`, `cargo clippy` (pedantic, sem warnings), `cargo test`, `svelte-check`, `vitest`, lint de i18n e `cargo deny` rodam no CI (`.github/workflows/ci.yml`).
- `unsafe` proibido no workspace.

### Release
- `.github/workflows/release.yml` roda ao enviar uma tag `vX.Y.Z`: confere se a tag bate com `Cargo.toml` (`workspace.package.version`) e `app/src-tauri/tauri.conf.json`, cria a Release como rascunho, gera os instaladores (Windows x64 e ARM64 `.exe` NSIS, macOS universal `.dmg`, Linux `.AppImage`/`.deb`/`.rpm`) e só publica se todas as plataformas derem certo.
- Texto fixo das notas em `.github/release-notes.md` (`{{VERSION}}` é substituído); a lista de mudanças é gerada pelo GitHub a partir dos commits/PRs desde a tag anterior.
- `0.x` e tags com sufixo (`-beta.1`) saem como pré-lançamento.
- Passo a passo: subir a versão nos dois arquivos (e no `Cargo.lock`, via `cargo check`), fazer commit em `main`, `git tag vX.Y.Z && git push origin vX.Y.Z`. Para refazer uma release com a mesma tag: *Actions → Release → Run workflow* informando a tag.
- Cada instalador sai com uma assinatura do Tauri updater (`.sig`, segredo `TAURI_SIGNING_PRIVATE_KEY`); ao publicar, o workflow gera o `latest.json` e o envia à release fixa `atualizador`. Passo a passo, segredos e chaves: `docs/RELEASE.md`.
- Ainda sem assinatura de código (Windows/Apple); o macOS recebe assinatura ad hoc. Flatpak fica para depois (spec §18 "Distribuição").

### Atualização do app
- `app/src-tauri/src/updater.rs` (plugin `tauri-plugin-updater`): comandos `update_check`, `update_install` (evento `update://progress`), `update_restart` e `update_open_releases`. O download e a conferência da assinatura acontecem no Rust; a UI só mostra o aviso (`UpdateBanner`, `stores/update.svelte.ts`) e o estado em Ajustes.
- O sistema e a arquitetura são escolhidos pelo plugin a partir das chaves do `latest.json` (`windows-x86_64`, `darwin-aarch64`…). Fora de AppImage no Linux o app não se atualiza (`can_install = false`) e oferece a página da versão.
- O endpoint fica em `plugins.updater.endpoints` (`tauri.conf.json`); a CSP não precisa mudar, pois a rede é usada só pelo Rust.

### Telemetria
- `app/src-tauri/src/telemetry.rs` (Sentry, plano gratuito): só `ERROR`/`WARN` do `tracing` e pânicos, só com consentimento (pergunta no passeio inicial, ajustável em Ajustes; escolha em `telemetria.json` na pasta de configuração do app) e só em builds com `DJPRO_SENTRY_DSN`.
- Nada de uso, telas ou conteúdo da biblioteca. `scrub` troca caminhos de arquivo por `<caminho>`; usuário, nome da máquina, caminhos de compilação e contexto de código são removidos em `before_send`. Limite de 40 eventos por execução, sem repetir a mensagem.
- Ao registrar `warn!`/`error!`, não inclua título, artista ou caminho de faixa na mensagem: o filtro é uma segunda barreira, não a primeira.
- Erros da interface (`window.onerror`, promessas rejeitadas) vão por `telemetry_report_frontend` para o mesmo canal.

### Contagem de uso
- `app/src-tauri/src/usage.rs`: opcional e separada dos relatórios de erro (outra escolha, outro arquivo, `uso.json`). Só com consentimento (pergunta no passeio, já marcada por padrão e que o DJ pode desmarcar; ajustável em Ajustes) e só em builds com `DJPRO_STATS_URL`.
- Um `POST` por dia (data UTC) com `{id, version, os, arch}`; `id` é UUID v4 sorteado ao ligar e **apagado ao desligar**. Nunca há biblioteca, caminhos, telas ou nomes. Builds de desenvolvimento não enviam.
- Falha de rede é silenciosa (nível `debug`) e tenta de novo na próxima conferência (a cada 6 h). Qualquer campo novo no envio exige atualizar `docs/PRIVACIDADE.md` e o teste `o_envio_leva_so_quatro_campos`.

## Decisões

| Decisão | Motivo |
|---|---|
| Tauri 2 (não 3-alpha) | Estável; migrar quando o 3 sair do alpha |
| Svelte 5 + Vite (sem SvelteKit) | App desktop não precisa de roteamento de servidor; menos camadas |
| TypeScript 6 | `svelte-check` ainda não suporta o TypeScript 7 |
| `rusqlite` com SQLite embutido | Mesmo SQLite (com FTS5) em todos os SOs |
| Tipos TS escritos à mão por ora | Geração via `ts-rs` (feature `ts` do core) entra quando a superfície de IPC crescer |
| Inter Tight + JetBrains Mono, empacotadas | Funciona offline; mesma tipografia do protótipo |
| Layout da Biblioteca em flex + `Splitter` (`stores/layout.svelte.ts`) | Painéis com largura/altura em `localStorage`, limites mínimo/máximo, coluna central nunca abaixo de 420 px (`fit` ao encolher a janela), painéis ocultáveis e duplo clique restaura. A tabela rola na horizontal em vez de transbordar sobre o Inspetor; `html/body` não rolam (cada painel rola) |
| Beatgrid na waveform (`beatgrid.ts`, `track_beatgrid`) | Grid = BPM da faixa + primeiro tempo (artefato `beatgrid` do módulo `bpm`; o usuário corrige com "1º tempo aqui", gravado como artefato `user`, fora do histórico por ser dado derivado). Cues novos gruduam no tempo mais próximo (botão Quantizar) |
| Tempo 1 e frases no módulo de BPM (`bpm-4`, `find_downbeat`) | Depois do pente de batidas, cada batida ganha "novidade" espectral (janelas de 1 compasso e de 16 tempos), energia e grave; vence o alinhamento 0–15 com a maior evidência. O grid mostra o tempo 1 de cada compasso e a bandeira de início de frase. Faixas analisadas com `bpm-1` precisam ser reanalisadas. O `bpm-3` soma o ajuste fino do ataque (`attack_correction_ms`): a subida da envoltória do grave, com 1 ms de resolução, é somada em volta das batidas da grade e o pico dá o começo real do bumbo; o STFT sozinho erra a grade em 10–30 ms conforme o timbre. O `bpm-4` olha ±60 ms (antes ±35) e mede também uma envoltória larga (até 3 kHz): se o grave chega mais de 10 ms depois dela (baixo sintetizado de subida lenta, comum no pagodão), vale o ataque largo |
| Módulo de tom (`djpro_analysis::key`, `key-1`) | Cromagrama de C2 a C7 (FFT de 8192 pontos, cada janela normalizada, silêncio ignorado) comparado por correlação com os perfis EDMA dos 24 tons. Sugere em Camelot (`8A`); as alternativas são os próximos colocados (em geral o relativo e a quinta). Confiança = destaque sobre o segundo × encaixe no perfil. Mesmo fluxo de sugestões do BPM (`key_start`, `key://*`); aceitar é uma ação `module:key` no histórico. CLI: `djpro key <arquivo>` |
| Loudness, energia e drop (`djpro_analysis::loudness` e `::energy`, `energy-1`) | Medidor EBU R128 em fluxo (filtro K com coeficientes pela taxa do arquivo, blocos de 400 ms, portas −70 LUFS e −10 LU), conferido com os casos da EBU Tech 3341; decodifica em estéreo na taxa original. LUFS é medida e entra direto na faixa numa ação `module:loudness`; energia 1–10 (volume no percentil 90, pegada = oscilação de 100 ms, fôlego = tempo perto do máximo) é sugestão; o drop (maior salto até o volume máximo) é artefato `drop` e vira o ponto de prévia do Garimpo. `energy`/`lufs` são campos de edição que não marcam a faixa para gravar tags. CLI: `djpro energy <arquivo>` |
| Sugestão de gênero (`djpro_analysis::genre`, `genre-knn-1`) | Sem modelo pré-treinado por ora: kNN (k = 15, voto = semelhança²) sobre as faixas que o DJ já classificou, com o vetor de timbre padronizado (cosseno) e 30% de BPM. Só gêneros com 3+ faixas analisadas entram; precisa de 2 gêneros. A cada pedido (`genre_suggest`) as pendentes são refeitas, porque cada classificação muda o modelo; valores recusados não voltam para a mesma faixa. Mostra o acerto estimado (deixando cada faixa fora do próprio voto). O embedding ONNX pode substituir o timbre depois sem mudar a votação |
| Playlists manuais e pastas de playlists (`djpro_db::manual_playlists`, tabela `playlist` sem `smart_query`, `is_folder`; faixas em `playlist_track.position`) | Cada mudança é uma ação `playlist` (campo `manual`) com a foto inteira da playlist antes e depois (`{name, parent_id, is_folder, tracks}`; vazio = não existe), então desfazer/refazer usam o mesmo `replay`. Apagar uma pasta grava uma foto por item da subárvore (filhos primeiro). Nomes únicos entre irmãos; pasta não tem faixas; faixa não repete na playlist; ids nunca reaproveitados. A Biblioteca abre uma playlist pelo filtro `TrackQuery.playlist` e na ordem dela (`SortColumn::Position`) |
| Listas inteligentes (`djpro_db::playlists`, tabela `playlist.smart_query`) | A lista guarda o filtro (JSON da `TrackQuery`, sem paginação), não as faixas: cada abertura refaz a consulta, então faixas novas entram sozinhas. Criar, renomear, trocar o filtro e apagar são ações `playlist` no histórico (entidade `playlist`, campo `smart`, valor `{name, query}`; vazio = não existe), desfeitas pelo mesmo `replay` das demais. Ids nunca são reaproveitados, para um "refazer" antigo recriar a lista certa |
| Perfis de exportação (`djpro_db::export_profiles`, migração 007) | Tabela `export_profile` com o JSON da configuração da tela (o banco só confere `folders`/`name`; quem entende é `djpro-export`) e o último destino. Criar, renomear, regravar e apagar são ações `config` (entidade `config`, campo `export_profile`, valor `{id, name, config, destination}`), desfeitas pelo mesmo `replay`. A tela lembra o perfil escolhido e avisa quando a configuração mudou desde que foi salvo |
| Exportação incremental (`app/src-tauri/src/export.rs`) | A prévia, com destino escolhido, classifica cada item: ausente (copia), mesmo tamanho (fica), cópia antiga **do próprio DJPro** com tamanho diferente (vai para a lixeira e é copiada de novo) ou arquivo de outra origem (nunca tocado, falha `exists`). "Do DJPro" = há `file_op` `create` em estado `done` de uma ação da tela de exportação para aquele caminho. As antigas trocadas viram uma ação `file_op` de lixeira gravada antes da ação da exportação: Ctrl+Z tira as cópias novas e o seguinte devolve as antigas |
| Manifesto portátil (`djpro-db::manifest`) | As análises hoje se ligam ao `track.id` de cada banco; para levá-las a outra biblioteca (ex.: pendrive de backup) exporta-se um JSON sem áudio nem caminhos, e a importação casa cada entrada pela assinatura: `audio_hash`, depois `file_hash`, depois fingerprint (≥ 90% e duração a ±1,5 s). Por padrão só preenche o que está vazio; nunca troca cue existente. Metadados e cues entram no histórico (desfazível), beatgrid e sugestões são dados derivados. CLI: `export-manifest` / `import-manifest` |
| Garimpo em coluna única (`screens/Garimpo.svelte`) | A tela mostra só o essencial: a faixa, a waveform e um cartão "Classificar" com nota, gênero e BPM em três linhas. Configuração (tocar sozinho, aleatório, mostrar marcadas) vai no menu "Opções"; faixa de BPM esperada, num menu junto de "Detectar/Reanalisar"; atalhos, num botão; números da sessão, num painel lateral que lembra se estava aberto. Alternativas de BPM só aparecem quando a confiança fica abaixo do mínimo dos Ajustes |
| Formatos do pendrive (`djpro-pendrive`) | O crate só transforma bytes (`ExportLibrary` ⇄ `export.pdb`/`exportLibrary.db`/ANLZ); a trava do marcador e a escolha do dispositivo ficam com quem chama. As duas bibliotecas são gravadas juntas (aparelhos antigos leem o `.pdb`, os novos o `.db`). A cifra SQLCipher 4 (senha fixa derivada) é feita com `aes`/`cbc`/`hmac`/`pbkdf2`, e o banco nasce de uma imagem SQLite com reserva de 80 bytes carregada por `deserialize`, sem `unsafe` e sem SQLCipher nativo. Evidência: remonta byte a byte os 4881 ANLZ, as 9762 listas de cues e a cifra do `exportLibrary.db` de um pendrive real, e relê as 1627 faixas/24 listas do `export.pdb`. **Nenhum aparelho físico foi testado**; os testes com dados reais só rodam com `DJPRO_PENDRIVE_BACKUP`. Vale-se do `rbxport` (GPL-2.0+) e do `pyrekordbox` (MIT) apenas como referência |
| Pasta tirada do fluxo (`source.excluded`, migração 005) | Tirar uma pasta não apaga nada: o banco guarda faixas e análises e todas as consultas ignoram fontes com `excluded = 1`. Adicionar a pasta de novo (`ensure_source`) a devolve |
