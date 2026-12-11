# Matriz de compatibilidade do Pendrive DJPro

Registro do que **foi realmente testado em aparelho** (spec §14.2.8 item 7). É a fonte única: a tela
do Pendrive DJPro (`app/ui/src/lib/compat.ts`) espelha esta tabela e os níveis de evidência do
[`FORMATO_PENDRIVE.md`](FORMATO_PENDRIVE.md) só sobem para **Aparelho** com uma linha aqui.

> **Estado em 2026-12-11: nenhum aparelho foi testado.** Todas as células abaixo são "não testado".
> O teste está marcado para a semana de 2026-12-14. Não preencher a partir de fóruns, manuais ou
> relatos: só o que um humano viu no aparelho, com o pendrive gerado pelo DJPro.

## Como ler

| Marca | Significado |
|---|---|
| ⬜ | Não testado |
| ✅ | Testado em aparelho: funcionou |
| ⚠️ | Testado em aparelho: funcionou com ressalva (descrever na coluna Observações) |
| ❌ | Testado em aparelho: falhou |

Cada resultado leva **data**, **versão do firmware** do aparelho e o **commit/versão do DJPro** que
gerou o pendrive. Resultado sem firmware não vale: firmwares mudam o comportamento (o 3.30 do
CDJ-3000 foi suspenso por playlists que sumiam).

## 1. Aparelhos e firmware

| Modelo | Formato de biblioteca | Firmware testado | Data | Quem testou | Situação |
|---|---|---|---|---|---|
| CDJ-2000 | `export.pdb` | — | — | — | ⬜ |
| CDJ-2000NXS | `export.pdb` | — | — | — | ⬜ |
| CDJ-2000NXS2 | `export.pdb` | — | — | — | ⬜ |
| CDJ-3000 | `export.pdb` | — | — | — | ⬜ |
| CDJ-3000X | `exportLibrary.db` (OneLibrary) e `export.pdb` | — | — | — | ⬜ |
| XDJ-RX2 | `export.pdb` | — | — | — | ⬜ |
| XDJ-RX3 | `export.pdb` | — | — | — | ⬜ |
| XDJ-RR | `export.pdb` | — | — | — | ⬜ |

A coluna "Formato de biblioteca" é a hipótese de partida (spec §14.2.8, ainda por confirmar em
aparelho); a matriz da seção 2 diz o que de fato foi lido.

## 2. Modelo × recurso

Recursos conferidos em cada aparelho (um pendrive novo, gerado pelo DJPro, sem passar pelo
Rekordbox):

| Recurso | 2000 | 2000NXS | 2000NXS2 | 3000 | 3000X | RX2 | RX3 | RR |
|---|---|---|---|---|---|---|---|---|
| Reconhece o pendrive (aparece a biblioteca) | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| Lista as faixas com artista, título, gênero | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| Playlists e pastas de playlists | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| Tom (nome da tonalidade correto) | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| Grade de batidas e BPM | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| Hot cues e memory cues (cor, nome) | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| Loops | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| Waveform (visão geral e ampliada) | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| Capas | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| MP3 / AAC | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| WAV / AIFF até 48 kHz, 24 bits | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| FLAC / ALAC | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| WAV/AIFF acima de 48 kHz | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| Nomes de arquivo longos / acentos | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| exFAT (além de FAT32) | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |
| Pendrive aberto de volta no Rekordbox 6 / 7 | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ |

## 3. Variantes de configuração (issue #97)

Três pendrives por aparelho, para responder "o pendrive manda no aparelho?":

1. **Sem configuração**: nenhum arquivo `DEVSETTING.DAT`, `MYSETTING*.DAT`, `DJMMYSETTING.DAT`.
2. **Com cópias de uma exportação real**: esses arquivos mais `USBANLZ/USBMNG.DAT` e a pasta `CDJ/`.
3. **Com um valor alterado** (por exemplo formato do tom ou cor do hot cue, CRC recalculado): o
   aparelho aplicou a mudança?

| Modelo | Variante 1 (sem config) | Variante 2 (cópias reais) | Variante 3 (valor alterado) | Aplicou a mudança? |
|---|---|---|---|---|
| CDJ-2000 | ⬜ | ⬜ | ⬜ | — |
| CDJ-2000NXS | ⬜ | ⬜ | ⬜ | — |
| CDJ-2000NXS2 | ⬜ | ⬜ | ⬜ | — |
| CDJ-3000 | ⬜ | ⬜ | ⬜ | — |
| CDJ-3000X | ⬜ | ⬜ | ⬜ | — |
| XDJ-RX2 | ⬜ | ⬜ | ⬜ | — |
| XDJ-RX3 | ⬜ | ⬜ | ⬜ | — |
| XDJ-RR | ⬜ | ⬜ | ⬜ | — |

O resultado alimenta a decisão das etapas 1 a 3 da #89.

## 4. Perfis de aparelho (A3, #81)

Os limites por modelo (formatos, taxa de amostragem, profundidade em bits, sistema de arquivos)
ficam em `crates/djpro-pendrive/profiles/aparelhos.toml` e vêm de fontes de terceiros que divergem;
valem como **pista** (`fonte = "terceiros"`) até esta matriz confirmar. Ao testar um aparelho:

1. preencha a linha dele nas seções 1 a 3 (com firmware e data);
2. no `aparelhos.toml`, troque a `fonte` do modelo para `"testado"` e **corrija os limites** que o
   aparelho desmentiu, na mesma mudança;
3. `cargo test -p djpro-pendrive --test matriz_compatibilidade` garante que os dois concordam: o
   perfil só é "testado" com resultado e firmware na matriz, e vice-versa.

## 5. Como registrar um teste

1. Anote o **firmware** do aparelho (tela de informações do player) e a versão do DJPro.
2. Gere o pendrive com o DJPro (ou o pendrive de diagnóstico, A7) e use o checklist da seção 2.
3. Preencha a linha do modelo (seções 1 a 3) com data e quem testou, e descreva falhas em
   "Observações" abaixo, com foto ou vídeo se possível.
4. Atualize `app/ui/src/lib/compat.ts` (a tela lê dele) e, se o resultado mudar o que o DJPro
   afirma, os níveis de evidência em `FORMATO_PENDRIVE.md`.
5. Rode `pnpm --dir app/ui test`: um teste compara os modelos desta matriz com os da tela.

## Observações dos testes

_Nenhuma ainda._
