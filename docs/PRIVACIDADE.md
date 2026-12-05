# Política de privacidade do DJPro

*Última atualização: 2026-12-05 (versão 0.1.4).*

O DJPro funciona no seu computador. Suas músicas, tags, avaliações, histórico e áreas de trabalho
(`.djpro`) **ficam nele e nunca são enviados a ninguém**. O app só usa a internet em dois casos,
descritos abaixo. Não há conta, anúncio, rastreamento de uso nem análise de comportamento.

## 1. Procurar atualizações (sempre ativo)

Ao abrir o app, e a cada 6 horas, o DJPro baixa o arquivo `latest.json` das Releases do projeto no
GitHub (`github.com/drizion/djpro`). Para baixar uma versão nova, ele busca o instalador no mesmo
lugar e confere a assinatura antes de instalar. Nenhum dado seu ou da sua biblioteca é enviado; o
GitHub recebe apenas o que recebe em qualquer download (seu endereço IP e dados técnicos da
conexão), conforme a [política de privacidade do GitHub](https://docs.github.com/pt/site-policy/privacy-policies/github-general-privacy-statement).

## 2. Relatórios de erro (opcional, desligado até você escolher)

Na primeira abertura o app pergunta se você quer enviar relatórios de erro anônimos. Você pode mudar a
qualquer momento em **Ajustes**. Se você aceitar, quando algo dá errado o DJPro envia ao serviço
[Sentry](https://sentry.io) (plano gratuito):

- a mensagem do erro e o ponto do programa onde ocorreu (sem o conteúdo dos seus arquivos);
- a versão do DJPro, o sistema operacional e sua versão, a arquitetura do processador e a versão do
  componente de janelas (WebView);
- a data e a hora.

**Não são enviados**: nomes de músicas, artistas, pastas ou arquivos; caminhos (o app troca por
`<caminho>`); seu nome de usuário ou do computador; e-mail; conteúdo da biblioteca ou das tags. O
Sentry pode ver o endereço IP da conexão, como qualquer servidor; o projeto está configurado para
não guardá-lo. Os relatórios são usados só para corrigir problemas, ficam guardados pelo prazo de
retenção do plano gratuito do Sentry e não são vendidos nem compartilhados.

Se você recusar, ou se a versão que você instalou não tiver o recurso, nada é enviado.

## Seus direitos

Como não há cadastro, não há dados pessoais associados a você para consultar ou apagar. Se você
quiser que um relatório seja removido, ou tiver qualquer dúvida de privacidade, abra uma issue em
`github.com/drizion/djpro` sem dados sensíveis ou escreva ao mantenedor pelo perfil do GitHub.

## Mudanças

Mudanças nesta política aparecem neste arquivo, com a data no topo.
