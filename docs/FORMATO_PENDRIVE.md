# Formatos do Pendrive DJPro

Notas de engenharia do crate `djpro-pendrive` (spec §14.2.8). Descrevem os formatos binários que
um pendrive precisa ter para tocar em CDJ/XDJ e no Rekordbox, **com o nível de evidência de cada
afirmação**. Não é documentação oficial da Pioneer/AlphaTheta: tudo vem de comparar arquivos de uma
exportação real com projetos de referência (rbxport, pyrekordbox, rekordcrate), usados só como
consulta.

## Níveis de evidência

| Nível | Significado |
|---|---|
| **Real** | Conferido contra uma exportação real do Rekordbox (cópia do pendrive do autor): o DJPro lê e remonta o arquivo **idêntico** ou com o mesmo conteúdo |
| **Referência** | Vem de um projeto de referência; o DJPro implementa, mas não há arquivo real que confirme |
| **Desconhecido** | Campo copiado como está ou escrito com valor neutro; o significado não foi estabelecido |

**Nenhum aparelho físico foi testado.** "Real" quer dizer "igual ao que o Rekordbox escreve", não
"toca no CDJ".

## Layout da pasta

```
PIONEER/
  rekordbox/export.pdb              aparelhos antigos (DeviceSQL)
  rekordbox/exportLibrary.db        aparelhos novos (OneLibrary, SQLCipher 4)
  USBANLZ/Pxxx/yyyyyyyy/ANLZ0000.DAT|EXT|2EX   análise por faixa
  Artwork/...                       capas
Contents/...                        áudio
```

A pasta de cada ANLZ vem de um hash do caminho do áudio (`analysis_path`): **Real**, bate nos 4881
arquivos da exportação real.

## ANLZ (`anlz`, `cues`)

- Contêiner `PMAI`, big-endian, sequência de seções (`PPTH`, `PVBR`, `PQTZ`, `PWAV`, `PWV2`–`PWV7`,
  `PWVC`, `PCOB`/`PCO2`, `PQT2`, `PSSI`, …). Leitura e remontagem byte a byte: **Real** (4881
  arquivos).
- Cues (`PCOB`/`PCO2`): slot 0 = memória, 1–16 = A–P; cor, comentário e laço. Remontagem idêntica de
  9762 listas: **Real**. Campos sem significado conhecido ficam em `unknown` e voltam como vieram.
- `kind` do cue no banco (0 memória, 1–3 A–C, 4 laço de memória ativo, 5–17 D–P): A–C **Real**;
  D–P e o 4 **Referência**.
- Montagem dos três arquivos de uma faixa (`analysis`): ordem de seções, cabeçalhos e tamanhos de
  carga idênticos aos reais em 119 faixas (todas as que têm cues + amostra): **Real**.
  - `.DAT`: `PPTH PVBR PQTZ PWAV PWV2 PCOB PCOB`; `.EXT`: `PPTH PWV3 PCOB PCOB PCO2 PCO2 PWV5 PWV4`;
    `.2EX`: `PPTH PWV7 PWV6 PWVC`.
  - Distribuição dos cues (**Real**, 1627 faixas, sem exceção): o `.DAT` guarda no formato antigo os
    hot cues A–C e todos os de memória; o `.EXT` guarda no formato antigo só os hot cues D–P (a
    segunda `PCOB` fica vazia) e, no estendido (`PCO2`), todos. A ordem dos hot cues na lista é a das
    linhas do banco do Rekordbox (nem por slot, nem por tempo): o DJPro mantém a ordem recebida.
  - Fora do que o DJPro gera: `PQT2` (ausente em parte dos arquivos reais), `PVB2`, `PVDI`. `PSSI`
    (frases) é opcional (veja abaixo). `PVBR` sai zerada (tabela de busca de MP3 VBR; como o Rekordbox grava sem quadros VBR).
- Ondas (`waveform`): **Real, 99,5–100 % iguais ao Rekordbox byte a byte** em 8 faixas MP3 do
  mesmo áudio (pasta BERIMBAU de um pendrive real, comparadas com o ANLZ que o Rekordbox gravou):
  `PWV3` (altura 99,9–100 %, cor 99,9–100 %), `PWV5` 99,7–99,9 %, `PWV4` 99,8–99,9 %, `PWV6`/`PWV7`
  99,6–100 %, `PWAV` 99,5–100 %, `PWV2` 100 % e `PWVC` idêntico. O cálculo segue o `WaveCreator`
  (um pico por milissegundo e por banda, filtros biquad, pontos postos por acumulador) e o
  `LoudViewMaker` (prévias azuis), conforme descritos e reproduzidos pelo `rbxport` (GPL-2.0+; o
  módulo `waveform/blue_overview.rs` é um porte dele). A diferença que sobra é arredondamento de
  ponto flutuante. Número de entradas: `ceil(quadros × 150 / taxa)`; alinhamento exato (sem
  deslocamento) usando o decodificador do `djpro-audio`. Comparado com o Rekordbox **só em MP3 de 44,1 kHz**.
  WAV, FLAC, 48 e 96 kHz têm teste de regressão sintético (`tests/ondas_formatos.rs`: contagem de
  entradas, WAV 16/24 bits = FLAC bit a bit, mesmo sinal em 44,1/48/96 kHz dá a mesma onda) e
  taxas de 8 a 192 kHz não quebram (corte dos filtros limitado a 0,45 × taxa; blocos do `PWV3`
  seguem `ceil(n·taxa/150)`, igual ao `PWV5`, mesmo quando a taxa não divide por 150). A
  comparação byte a byte com uma exportação real do Rekordbox para WAV/FLAC/48/96 kHz está
  **pendente de dado real** (`ondas_reais.rs` já aceita qualquer extensão no manifesto).
- `PSSI` (frases, módulo `phrases`): **Referência** (documentação pública; sem exemplo real aqui,
  **não validado em aparelho**). Cabeçalho de 32 bytes (`len_entrada` 24, nº de entradas), 14 bytes
  de corpo (`mood`, `end_beat`, `bank`) e entradas de 24 bytes. Tudo depois do nº de entradas vem
  embaralhado (XOR com 19 bytes fixos + nº de entradas) nos arquivos do Rekordbox 6/7; o DJPro grava
  embaralhado e lê as duas formas. Só humor alto (tipos 1 Intro, 2 Up, 3 Down, 5 Chorus, 6 Outro).
  Vai no fim do `.EXT`, depois de `PWV4`. A ordem exata em relação a `PQT2` é desconhecida.
- Grade de andamento fixo (`BeatGrid::constant`): **Real**. Reproduz 1588 grades reais de
  andamento fixo (instantes a ±2 ms, mesma numeração 1–4, mesma contagem salvo uma batida na
  ponta em 3 delas). O BPM gravado tem só duas casas; os instantes saem do BPM exato. A primeira
  batida é a primeira a partir de 0 ms. A detecção de BPM do DJPro (130,00) bate com a do
  Rekordbox e o tempo 1 fica a 13–20 ms do dele nas faixas testadas.
- `PVBR`: **Real** para MP3 de taxa constante: zeros e, na última palavra, o total de amostras
  (`quadros × 1152`, sem o quadro `Info`); confere nas 8 faixas (`mp3::scan`). Para FLAC/WAV é tudo
  zero. MP3 de taxa variável tem posições de busca cujo formato **não foi decifrado**.

## `export.pdb` (`pdb`)

Páginas de 4096 bytes; cabeçalho na página 0 (tamanho, nº de tabelas, sequência, entrada por tabela);
páginas de índice (`0x64`) e de dados (`0x24`); linhas num monte a partir de `0x28` com o índice
crescendo para trás em grupos de 16 posições e máscaras de presença. Cadeias: ASCII curta, ASCII
longa (`0x40`) e UTF-16LE (`0x90`). Tabelas: 0 faixas, 1 gêneros, 2 artistas, 3 álbuns, 4 gravadoras,
5 tons, 6 cores, 7 árvore de listas, 8 entradas de listas, 13 capas, 16 colunas, 17 categorias,
18 ordenações, 19 propriedades.

- Ler 1627 faixas e 24 listas e reescrever com o mesmo conteúdo: **Real**.
- Tabelas de referência (colunas, categorias, ordenações) são geradas a partir do arquivo real.
- Campos da faixa com significado **Desconhecido**: cadeias "1", "1" nas posições 2 e 3 e "ON" na 6
  (escritos como no arquivo real).
- `exportExt.pdb` (My Tags) não é gerado.

## `exportLibrary.db` (`onelibrary`)

SQLite cifrado com SQLCipher 4 e senha fixa; sem WAL. O DJPro cifra e decifra com
`aes`/`cbc`/`hmac`/`pbkdf2`, sem biblioteca nativa nem `unsafe`.

- Cifrar de novo o arquivo real dá o **mesmo arquivo, byte a byte**: **Real**.
- Esquema, menus, cores e tons idênticos aos do arquivo real: **Real**.
- Mapeamento da tabela `cue` (tipo, índice de cor, colunas a 150 quadros/s): **Referência**.
- O pendrive real tem mudanças mais novas no `-wal`; o leitor as ignora (leitura de imagem estática).
- `myTagMasterDBID` é gravado como 0.

## `exportLibrary.db` no CDJ-3000X (A9, issue #87)

**Não validado em aparelho.** Até o teste de 14/12 ninguém sabe se o 3000X lê o banco que o DJPro
grava; esta seção é o roteiro para descobrir rápido e corrigir só o que divergir.

1. Exporte do Rekordbox 7.3+ um pendrive de controle com as mesmas faixas e playlists simples.
2. Compare: `cargo run -p djpro-pendrive --example comparar_onelibrary -- <controle>/PIONEER/rekordbox/exportLibrary.db <djpro>/PIONEER/rekordbox/exportLibrary.db`
   (ou `djpro pendrive-validate <pendrive> --controle <controle>`, que traz a mesma lista como
   avisos `controle:exportLibrary.db`). Só lê; compara cabeçalho do SQLite, esquema, tabelas de
   referência (`menuItem`, `category`, `sort`, `color`, `key`), `property` e o padrão de
   preenchimento das colunas (`nunca`/`sempre`/`às vezes` preenchida, e os valores usados nas
   colunas de código).
3. Corrija **uma divergência por vez**, na ordem abaixo, e teste de novo no aparelho.

Hipóteses, da mais provável para a menos (todas **Desconhecido** até o teste):

- **Modo do diário**: o Rekordbox grava o banco em WAL (bytes 18 e 19 do cabeçalho = 2); o DJPro
  grava diário clássico (1), de propósito, para não deixar `-wal`/`-shm` no pendrive.
- **Colunas de `cue` e `content` que o DJPro deixa `NULL`** (`inMpegFrameNumber`, `inMpegAbs`,
  `inDecodingStartFramePosition`…, `artist_id_remixer` e afins): o aparelho pode usá-las para
  posicionar cues.
- **`property`**: `myTagMasterDBID` (DJPro: 0), `dbVersion` (DJPro: `10000`, do Rekordbox 7.2.19) e
  `deviceName`; o 7.3+ pode ter mudado.
- **Linhas de menu/categoria** do navegador (playlists só aparecem se a categoria `PLAYLIST` estiver
  visível).

Se o 3000X listar playlists e faixas, promover o mapeamento de cues de **Referência** para **Real**
(acima) e anotar abaixo. Anote **a versão do firmware** de cada aparelho: o 3.30 do CDJ-3000 foi
suspenso pela Pioneer por playlists sumindo, então um teste nele não vale como prova.

| Aparelho | Firmware | Rekordbox do controle | Lista playlists? | Lista faixas? | Observações |
|---|---|---|---|---|---|
| CDJ-3000X | _a testar_ | | | | |

## Composição da pasta (`compose`)

`compose::compose` recebe as faixas (metadados, grade, ondas, caminho do áudio de origem) e as
playlists e devolve **o que gravar** (`export.pdb`, `exportLibrary.db`, `ANLZ0000.DAT|EXT|2EX` de
cada faixa) e **o que copiar** (áudios), sem tocar em disco. Quem chama decide a pasta, faz o backup
e registra no histórico (spec §14.2.8). Regras:

- **Playlists** (`playlists::from_folders` + `playlists::with_manual`): a playlist `DJPro` com tudo, as
  pastas da biblioteca como pastas/playlists e, depois delas, as playlists e pastas que o DJ criou
  no DJPro, com a hierarquia e a ordem das faixas dele. Nome repetido entre irmãs ganha ` (2)`,
  ` (3)`… Faixas que ficaram de fora da exportação somem da playlist; playlist vazia continua
  existindo. Evidência: **Referência** (lido de volta pelos dois bancos nos testes; não conferido
  num CDJ/XDJ).
- Áudio em `Contents/<Artista>/<arquivo>` (sem artista: `Unknown Artist`, como o Rekordbox). Nomes
  seguros para FAT32/exFAT: sem `<>:"/\|?*` nem controle, sem ponto/espaço no fim, sem nome
  reservado do Windows, até 120 caracteres por componente (a extensão é preservada). Colisão, mesmo
  só de maiúsculas, vira `nome (2).ext`. Evidência: **Referência** (regras do FAT; o Rekordbox usa
  `Contents/<Artista>/<Álbum>/` e não foi comparado).
- **Áudio que já está no pendrive não é copiado** (`ComposeInput::volume_root`): os bancos e o
  `PPTH` do ANLZ levam o caminho de onde ele está (`/Música/House/faixa.mp3`), a pasta de análise
  sai desse caminho e nada é gravado em `Contents/`. Só vão para `Contents/` os áudios de outros
  volumes. Fica de fora (e é copiado) o que está em `PIONEER`, `.djpro` ou outra pasta oculta da
  raiz, o caminho com componente que o FAT não guarda (`<>:"/\|?*`, controle, ponto/espaço no fim,
  nome reservado do Windows) e o caminho com mais de 240 unidades UTF-16. O DJPro nunca move,
  renomeia nem apaga esses arquivos: não entram no manifesto, então a lixeira não os alcança.
  Evidência: **Referência**. Vem da análise estática do Rekordbox 7.2 (que mantém um caminho do
  próprio aparelho) e do rbxport; **nenhum CDJ/XDJ foi testado**. O limite de comprimento é
  prudência nossa: nem o Rekordbox nem a análise do DJ Link o documentam.
- `ComposeInput::reserved_paths` traz os arquivos que o DJ já tem em `Contents/` do pendrive (os que
  não estão no manifesto; veja `sync::foreign_audio`). Nenhum áudio cai em cima deles: a faixa
  entra como `nome (2).ext`, os bancos e o ANLZ já usam o nome final e `Composed::renamed` diz o que
  mudou, para a prévia mostrar CONFLITO (tela 27 do protótipo). Sem isso, o `plan` recusaria tudo.
- A pasta de análise sai de `analysis_path` (**Real**); se duas faixas caírem na mesma pasta, a
  segunda usa `ANLZ0001` (**Real**, visto em 12 faixas da exportação real).
- Os dois bancos recebem a mesma `ExportLibrary`, então caminhos e ids são iguais nos dois formatos.
- Não normaliza Unicode (NFC) nem trata o limite de 4 GB do FAT32: quem chama avisa antes de copiar.

Montado de ponta a ponta com áudio real (decodificação, BPM, ondas, bancos, cópia) e lido de volta
pelo exemplo `montar_pendrive`. **Nenhum aparelho nem Rekordbox abriu esse resultado ainda.**

## O que falta antes de prometer "toca no CDJ"

1. Cópia de trabalho do Pendrive DJPro na pasta de dados (a edição acontece nela, o pendrive só
   recebe o "Aplicar"), registro de cada aplicação e dos backups no histórico (§4.4) e a tela
   (prévia, confirmação, desfazer). O núcleo já existe no crate `djpro-pendrive-guard`: marcador,
   chave, vestígios, `sync::plan`, `sync::apply` (backup automático, `.djpro/trash/`, volta sozinho
   se falhar) e `sync::restore`.
2. Ligar a composição ao fluxo de exportação do app (catálogo do DJPro → `ComposeInput`).
3. Testar em aparelhos reais (CDJ/XDJ) e no Rekordbox do PC; hoje só o emulador do rbxport serviu de
   referência.

## Validador estrito (`validate`, `djpro pendrive-validate`)

Lê o pendrive **como um aparelho leria**, sem perdoar nada (o `reader` é tolerante de propósito).
Só leitura (spec §14.2.8; usa o mesmo `open_readonly` da importação). Issue #105.

```
djpro pendrive-validate <raiz do pendrive> [--controle <raiz de um pendrive do Rekordbox>] [--tudo]
```

Sai com código diferente de zero se houver **erro**; **aviso** não reprova. Cada divergência traz
arquivo, campo, esperado × encontrado.

| Camada | O que confere |
|---|---|
| `export.pdb` (leitor próprio, direto dos bytes) | cabeçalho e tamanho de página; tabelas únicas; cadeia de páginas (sem ciclo, chega à última, página em uma tabela só, índice e tipo gravados na página); região do monte × índice; ponteiros de linha dentro do monte e sem repetição; máscara de presença; espaço livre; textos `DeviceSQL` (marcador, tamanho, UTF-16 par, ASCII); posição da linha na página |
| Linhas | ids únicos; faixa → artista/álbum/gênero/gravadora/tom/capa existentes; BPM cabe em 16 bits; nota 0–5; cor 0–8; caminho começa por `/`, só caracteres do FAT, ≤ 240 unidades UTF-16; nome do arquivo = fim do caminho; playlists: pai existente e pasta, sem ciclo, entradas apontam para faixa e playlist existentes, posições 1…n; propriedades com a contagem certa |
| ANLZ (leitor próprio) | `PMAI`, tamanho gravado = tamanho do arquivo; cada seção cabe no arquivo e as seções somam o arquivo; cabeçalho de cada tipo; seções obrigatórias e ordem canônica; `PPTH` = caminho do banco; `PQTZ` (contagem, número 1–4, BPM ≠ 0, instantes em ordem); ondas (tamanho da entrada × quantidade = carga); cues (`PCPT`/`PCP2` somam a carga, contagem, slot, fim ≥ início) |
| Cruzado | áudio existe (tamanho diferente do banco = aviso); pasta da análise = hash do caminho; os 3 ANLZ existem (`.2EX` ausente = aviso); `export.pdb` × `exportLibrary.db` (faixas, caminhos, playlists) |
| Controle (`--controle`) | tamanho de página, ordem das tabelas, linhas de referência, e por faixa casada pelo nome do arquivo: campos constantes, textos vazios × preenchidos, sequência e tamanho das seções do ANLZ. O validador também roda no controle: o que ele reprovar lá vira **aviso** (a regra é que está errada, não o Rekordbox) |
| Sem controle | `check_reference_rules`: tabelas de colunas, categorias e ordenações existem e as 27 colunas são as do Rekordbox 7.2 |

**Erro** = um leitor leria lixo ou fora dos limites, ou duas partes se contradizem. **Aviso** =
foge do que o Rekordbox escreve, sem prova de que o aparelho rejeite (a lista de avisos é o que
mais vale conferir no teste com hardware).

**Segundo leitor independente.** As especificações Kaitai da Deep Symmetry (`rekordbox_pdb.ksy`,
`rekordbox_anlz.ksy`, repositório `crate-digger`) são distribuídas sob EPL-2.0 (com MPL-2.0 e
LGPL-3 como licenças secundárias; o repositório diz que os analisadores gerados delas seguem a
mesma licença). Por prudência **não foram copiadas nem embutidas**: o leitor estrito acima foi
escrito a partir do formato. Como segundo leitor, rode as especificações **fora do repositório**
(`ksc` gera um analisador em Python/Java; leia o `export.pdb` e os ANLZ do pendrive gerado) e
compare com a saída de `dump_pdb_ref`/`dump_secoes`. O que o Kaitai recusar e o validador aprovar é
bug do validador.

**Não coberto ainda:** o `exportLibrary.db` só é conferido por abrir no esquema esperado e por bater
com o `export.pdb`; o `-wal` é ignorado; faixa com ANLZ de MP3 VBR (`PVBR`) só tem o tamanho
conferido. O teste `tests/validador_real.rs` roda contra um pendrive real do Rekordbox quando
`DJPRO_PENDRIVE_BACKUP` está definida.

## Licenças

DJPro é GPL-3.0-or-later. `rbxport` (GPL-2.0-or-later) e `pyrekordbox` (MIT) foram usados apenas
como referência de formato; `rekordcrate` (MPL-2.0) também. Nenhum código foi copiado.

## Leitura da biblioteca (`reader`)

`reader::read_library` lê uma Device Library pronta (spec §14.2.9): prefere o `exportLibrary.db`
(os cues vêm do banco) e cai para o `export.pdb` (os cues vêm do `.EXT`: `PCO2`, ou os `PCOB`
dos `.DAT` e `.EXT` se não houver). A grade vem do `PQTZ` do `.DAT`. As ondas **não** são
decodificadas: só se registra se a faixa tem `PWV5`. Análise ausente ou ilegível vira aviso da
faixa, não erro. Evidência: **Referência** (ida e volta com arquivos gerados pelo DJPro; ainda
não conferido com um pendrive real do Rekordbox, e o `-wal` do `exportLibrary.db` é ignorado).

## Prévia da importação (`import_preview`, `djpro pendrive-import`)

A faixa do pendrive é uma cópia do áudio, então o casamento com a biblioteca é por conteúdo:
mesmo tamanho e hash rápido igual; sem hash na biblioteca, nome e tamanho. Mesmo nome e tamanho
com hashes diferentes é faixa nova. Faixa sem o áudio no pendrive não entra. Os cues novos são
os que `djpro_db::cues::missing` considera ausentes (hot cue de slot livre; memória sem outra a
menos de 50 ms); só os hot cues A a H cabem. A prévia não grava nada, nem no pendrive.

`djpro pendrive-import --apply --copy-new` (e o botão "Copiar também as faixas novas") copia o áudio
das faixas que a biblioteca não tem para `<primeira pasta de músicas>/Rekordbox - <pendrive>/`
(estrutura de `Contents/`, nunca sobrescreve), registra o lote como `file_op` e refaz o plano: as
cópias passam a casar como faixas existentes e recebem metadados, cues, grade e playlists. As
ondas e a análise do Rekordbox não são reaproveitadas: o DJPro recalcula as dele.

## Ida e volta (Rekordbox → DJPro → novo Pendrive DJPro)

Depois de importado, o caminho de volta é o do §14.2.8: o compositor lê a biblioteca do DJPro, não
o pendrive de origem. O teste `cues_do_rekordbox_voltam_iguais_ao_pendrive` (`pendrive_sync.rs`)
garante que hot cues A a H, cues de memória e loops voltam com o mesmo slot, posição, fim e
comentário. O que se perde no caminho: cores dos cues, hot cues I a P, ondas do Rekordbox (o DJPro
gera as dele), grades de andamento variável (a exportação grava grade constante) e playlists
inteligentes.

## Pendrive de diagnóstico (`examples/pendrive_diagnostico`)

Gera, para o teste em hardware (CDJ/XDJ), faixas de metrônomo de BPM e primeira batida conhecidos, uma por caso do checklist de compatibilidade (formatos, taxas, 24 bits EXTENSIBLE, nomes com acento/NFD/longos, grade em 350 ms, andamento variável, cues A–H/memória/laço, tons com bemol), mais um `RELATORIO.md` com hashes, a tabela "O que olhar" e a tabela em branco de resultado por aparelho e variante.

```
cargo run --release -p djpro-pendrive --example pendrive_diagnostico -- <saída> [--config <exportação real>] [--ffmpeg <caminho>] [--alterar ARQUIVO@DESLOCAMENTO=VALOR]
```

- Variante **A** (sempre): sem arquivos de configuração. **B** (`--config`): cópias idênticas de `DEVSETTING.DAT`, `MYSETTING*.DAT`, `DJMMYSETTING.DAT`, `PIONEER/USBANLZ/USBMNG.DAT` e da pasta `CDJ/`, Os arquivos que passam na conferência da #89 (`settings::SettingsFile::validate`) vão para `PIONEER/`; os recusados, `USBMNG.DAT` e `CDJ/` são copiados iguais onde estavam. **C**: a B com um byte de opção (`0x80`/`0x81`) do primeiro arquivo válido (`DEVSETTING.DAT` primeiro) trocado e o CRC16 recalculado com `settings::crc16_xmodem` (o `DJMMYSETTING.DAT` cobre cabeçalho+corpo, os outros só o corpo); o resultado é conferido de novo e, se nenhum arquivo for válido, a C não é gerada. Os bancos são compostos uma vez, então A, B e C têm `export.pdb`/`exportLibrary.db` idênticos.
- WAV e AIFF são gravados direto; MP3, FLAC, AAC e ALAC usam o `ffmpeg` (sem ele, ficam de fora e o relatório diz quais).
- **Para acrescentar um caso ou variante**, edite só `cases()` (uma linha `Case::new(...)`) ou a lista de variantes em `main`; o resto (análise, bancos, relatório) não muda.
- O pendrive **não** leva o marcador `.djpro/`: o DJPro não o abre nem grava nele (spec §14.2.8). Só leitura da pasta de `--config`; nada é gravado fora da pasta de saída.
- Evidência: o que o aparelho faz com cada variante **não foi verificado** (é o objetivo do teste). A origem dos arquivos de ajuste é a descrição de formato da comunidade (#89), sem código copiado.

