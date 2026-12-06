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
- Geração de grade (`PQTZ`) e ondas (`PWAV`/`PWV*`) para faixas do DJPro: **ainda não implementada**.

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

## O que falta antes de prometer "toca no CDJ"

1. Gerar ANLZ (grade e ondas) para faixas sem análise do Rekordbox.
2. Montar a pasta do pendrive (copiar áudio, marcador, backup automático).
3. Testar em aparelhos reais (CDJ/XDJ) e no Rekordbox do PC; hoje só o emulador do rbxport serviu de
   referência.

## Licenças

DJPro é GPL-3.0-or-later. `rbxport` (GPL-2.0-or-later) e `pyrekordbox` (MIT) foram usados apenas
como referência de formato; `rekordcrate` (MPL-2.0) também. Nenhum código foi copiado.
