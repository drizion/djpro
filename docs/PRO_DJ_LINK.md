# Pro DJ Link (spec §14.4)

> **Estado: experimental e não validado em aparelho.** Tudo aqui foi escrito a partir da
> documentação pública do protocolo (Deep Symmetry: dysentery e beat-link) e de testes com pacotes
> sintéticos. O teste com CDJ/XDJ está previsto para 2026-12-14. Nenhum código da Deep Symmetry nem
> de outros projetos foi copiado; só a documentação serviu de referência.

Pro DJ Link é a rede (Ethernet, UDP e TCP) em que CDJ, XDJ e mixers Pioneer trocam estado. O
DJPro entra nela em quatro fases, cada uma com PR próprio. As três primeiras **só escutam**; a
quarta é a única que **envia** algo a um aparelho.

## Princípios

1. **Fases 1 a 3 não enviam nenhum pacote.** O DJPro não se anuncia, não ocupa número de player e
   não consulta o aparelho. O código dessas fases não tem chamada de envio (um teste confere).
2. **Nada sobre a rede sai do computador** (ver `PRIVACIDADE.md`, seção "Rede dos aparelhos").
3. **Pacote de fora é dado, não instrução**: o leitor nunca entra em pânico com pacote curto,
   truncado ou desconhecido; ele é descartado.
4. **Tudo que envia comando a aparelho vem desligado** e só liga com confirmação explícita.
5. Convive com o Rekordbox e o beat-link no mesmo computador (`SO_REUSEADDR`).

## Fase 1 — escutar e registrar o que tocou (crate `djpro-prolink`)

- Portas 50000 (anúncio dos aparelhos), 50001 (batidas e posição) e 50002 (estado dos players).
- `packet`: leitura pura dos pacotes (anúncio, estado do player, batida, posição precisa). Cada
  deslocamento é uma constante nomeada, para corrigir em um lugar só depois do teste em aparelho.
- `recorder`: junta os estados de cada deck e produz a lista de **faixas tocadas**.
  - Uma faixa só conta se teve som saindo (tocando ou em loop) por **30 s** no total (ajustável
    por `--min-audible`). Procurar a faixa no deck ou ouvir em prévia não conta.
  - Silêncio da rede (mais de 2 s sem estado) não soma tempo.
  - Guarda também o tempo com o canal aberto no mixer (`on_air_ms`), a origem (player e slot) e o
    BPM.
  - A identificação é só pelo id do aparelho de origem (`rekordbox_id`). **A fase 1 não descobre
    título nem artista**: isso exigiria consultar o aparelho (TCP), que é envio. A ligação com a
    biblioteca é a fase 3.
- CLI: `djpro prolink-listen [--seconds N] [--out set.jsonl] [--min-audible 30]`. Mostra os
  aparelhos que aparecem e grava uma faixa tocada por linha (JSON) assim que ela termina.

### Como testar em aparelho (2026-12-14)

1. Computador no mesmo switch dos aparelhos, com o Rekordbox fechado (ou aberto: deve conviver).
2. `djpro prolink-listen --seconds 600 --out set.jsonl` e tocar duas ou três faixas.
3. Conferir: os aparelhos aparecem com nome e número de player corretos; `rekordbox_id` bate com
   o id da faixa no pendrive; `audible_ms` ≈ tempo ouvido; BPM e pitch coerentes.
4. Se algum campo vier errado, ajustar a constante em `packet.rs` e anotar o modelo do aparelho.

## Fase 2 — faixa atual, BPM e posição

Estado ao vivo de cada deck (`djpro_prolink::live`), puro e testável, sem enviar nada:

- por player: aparelho (nome, IP), faixa carregada (`rekordbox_id`, de qual player e slot), estado
  (tocando, pausada, cue…), master, sync, canal aberto no mixer, BPM, pitch em %, batida no compasso
  e duração.
- **Posição**: o aparelho informa a posição só de vez em quando (CDJ-3000 e similares, pacote de
  posição precisa). Entre dois pacotes o DJPro **estima**: última posição + tempo decorrido na
  velocidade do pitch, parando na duração da faixa. Se o aparelho para de mandar estado por 5 s, o
  deck vira `offline` e a posição congela. Trocar de faixa descarta posição e duração antigas.
  Aparelhos que não mandam posição ficam sem ela (campo vazio, nunca inventado).
- CLI: `djpro prolink-listen --live` imprime os decks a cada segundo em que algo mudou.
- **Interface (tela dentro do app): fica para depois do teste em aparelho**, para não construir tela
  sobre campos ainda não conferidos. O módulo já entrega o necessário para ela (`LiveState::decks`).

## Fase 3 — ligação com a biblioteca e histórico do set

Liga o que tocou à biblioteca e monta o histórico do set. Continua sem enviar nada.

1. `prolink-listen --out set.jsonl` grava as faixas tocadas (fase 1).
2. `djpro prolink-set <área.djpro> set.jsonl --pendrive <raiz do pendrive>` mostra o set em ordem
   de início do som, com artista e título.
3. A ligação usa o **mesmo casamento da importação de pendrive** (`djpro-device-import`: nome,
   tamanho e hash rápido do áudio), então o id do pendrive vira a faixa da biblioteca sem
   adivinhar por título. O id do pendrive (`rekordbox_id`) só vale para o pendrive informado; faixa
   de CD, de outro pendrive ou com id que o pendrive não tem continua no set, marcada "fora da
   biblioteca" ou "faixa desconhecida".
4. Com `--apply`, cria a playlist `Sets/<nome>` na biblioteca (padrão `Set AAAA-MM-DD HH:MM (UTC)`,
   ou `--name`) com as faixas ligadas, na ordem em que tocaram e sem repetir. Passa pelo histórico
   do DJPro (desfazer com Ctrl+Z) e **nunca escreve no pendrive**.

"Faixa tocada" é, portanto, "faixa que está numa playlist de set" (sem coluna nova no banco, para
não disputar número de migração com outras mudanças). Contador de execuções e "última vez tocada"
dependem de uma tabela própria e ficam para depois do teste em aparelho.

## Fase 4 — Load Settings (envia comando ao aparelho)

*(PR empilhado na edição de My Settings, #89; esta seção é preenchida por ele.)*
