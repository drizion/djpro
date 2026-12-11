# Pro DJ Link, fase 4: Load Settings (issue #95)

> **Experimental, desligado por padrão e NÃO validado em aparelho.** É a única parte do DJPro
> que **envia** um pacote a um CDJ/XDJ. Teste previsto para 2026-12-14. Layout a partir da
> documentação pública do protocolo (Deep Symmetry); nenhum código copiado.
>
> Este arquivo é a seção "Fase 4" de `docs/PRO_DJ_LINK.md` (fases 1 a 3, PRs #121, #123 e #124).
> Foi escrito à parte para não conflitar com aquele arquivo enquanto os PRs não são mesclados;
> depois, o conteúdo pode ser movido para lá.

## O que faz

Aplica opções de **player** (My Settings) a um aparelho pela rede, com o comando Load Settings
(tipo `0x34`, UDP porta 50002), sem mexer no pendrive. Só opções de player: segundo o autor do
protocolo, as de **mixer** não têm efeito.

## Regras de segurança

1. **Desligado por padrão.** `SendPolicy::default()` não envia. A CLI só mostra o pacote (prévia).
2. **Confirmação explícita do mesmo player**: `--enviar --confirmo <N>` com `N` igual ao alvo.
3. O DJPro **não se passa por um aparelho que existe**: o número de remetente (`--como`, padrão
   5) é recusado se for igual ao alvo ou estiver em `--ocupados` (players vistos na fase 1).
4. **Tudo ou nada**: o comando troca todas as opções de uma vez, então um perfil só é aceito se
   trouxer **todas** (sem valor padrão chutado) e dentro dos limites.
5. Nenhum dado da biblioteca vai no pacote; só os bytes das opções. Nada sai da rede local.

## O perfil

JSON com 26 opções, cada uma o **índice da escolha** (0 = primeira): `on_air_display`,
`lcd_brightness`, `quantize`, `auto_cue_level`, `language`, `jog_ring_brightness`,
`jog_ring_indicator`, `slip_flashing`, `disc_slot_brightness`, `eject_load_lock`, `sync`,
`autoplay`, `quantize_beat`, `hot_cue_auto_load`, `hot_cue_color`, `needle_lock`, `time_mode`,
`jog_mode`, `auto_cue`, `master_tempo`, `tempo_range`, `phase_meter`, `vinyl_speed_adjust`,
`jog_display`, `pad_brightness`, `jog_lcd_brightness`. A tabela completa (posição no pacote,
base e limite de cada uma) está em `FIELDS`, em `crates/djpro-prolink-settings/src/lib.rs`.

**Ligação com os arquivos My Settings (#89)**: ainda **não** há conversão de `MYSETTING.DAT` para
este perfil, porque a etapa 1 da #89 ainda não nomeia os campos do arquivo (`KNOWN_FIELDS` está
vazio). Quando nomear, a conversão é um mapa campo do arquivo → opção do perfil.

## Pacote (116 bytes)

Cabeçalho `Qspt1WmJOL`, tipo `0x34` em `0x0a`, nome do remetente (`DJPro`) em `0x0b`, `0x1f = 0x02`,
remetente em `0x20`, player alvo em `0x21`, tamanho `0x0050` em `0x22`, opções em `0x2c` a `0x4f`.
**Bytes sem explicação na documentação ficam em zero.** Os papéis de `0x20`/`0x21` e dos bytes
`0x24` a `0x2b` são a leitura mais provável do texto, **não conferida**.

## Limitações conhecidas

- O DJPro **não se anuncia na rede** como um CDJ virtual (a escuta da fase 1 nunca envia). Os
  players costumam ignorar comandos de quem não se anunciou; é provável que o primeiro teste só
  funcione com o anúncio, que é uma etapa à parte (fase 4b).
- A documentação não descreve resposta do aparelho: o DJPro não sabe se o comando foi aceito. O
  teste é olhar o display.

## Como testar em aparelho (2026-12-14)

1. Capturar (Wireshark, porta 50002) o Rekordbox ou o beat-link enviando Load Settings a um player
   e comparar byte a byte com `djpro prolink-load-settings perfil.json --player 1`.
2. Só então: `djpro prolink-load-settings perfil.json --player 1 --ip <IP> --enviar --confirmo 1`.
3. Conferir no display as opções trocadas. Anotar modelo e firmware.

## Privacidade

O comando vai só para o aparelho, na rede local, por ação explícita. O `PRIVACIDADE.md` (seção 4,
no PR #121) deve ganhar uma frase dizendo isso quando as fases forem unidas.
