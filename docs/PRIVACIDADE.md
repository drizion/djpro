# Política de privacidade do DJPro

*Última atualização: 2026-12-05 (próxima versão).*

O DJPro funciona no seu computador. Suas músicas, tags, avaliações, histórico e áreas de trabalho
(`.djpro`) **ficam nele e nunca são enviados a ninguém**. O app só usa a internet em três casos,
descritos abaixo, e dois deles só funcionam se você aceitar. Não há conta, anúncio nem análise de
comportamento: o app nunca registra o que você faz dentro dele.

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

## 3. Contagem anônima de uso (opcional, você pode recusar)

Para o projeto saber **quantas pessoas** usam o DJPro (e não quem), o passeio de boas-vindas pergunta
se você topa ser contado. A opção já vem marcada: desmarque para recusar (nada é enviado antes dessa
resposta, e concluir ou pular o passeio vale como aceitar o que está marcado). Você pode mudar a
qualquer momento em **Ajustes**. Se aceitar, uma vez por dia, enquanto o app estiver aberto, ele envia ao servidor do projeto exatamente quatro informações:

- um número aleatório da sua instalação (sorteado quando você liga a opção; não vem do seu
  computador, do seu usuário nem dos seus arquivos);
- a versão do DJPro;
- o sistema operacional (Windows, macOS ou Linux);
- a arquitetura do processador.

Com isso o projeto calcula quantas instalações estiveram ativas por dia e por versão. **Não vão**:
nomes de músicas, artistas, pastas ou arquivos; nada sobre sua biblioteca; telas que você visitou; seu
nome, o do computador, e-mail ou localização. O servidor está configurado para **não guardar o seu
endereço IP**, embora o receba, como qualquer servidor, durante a conexão.

Ao desligar a opção, o número aleatório é apagado do seu computador e nada mais é enviado; se ligar
de novo, um número novo é sorteado e não há como ligá-lo ao anterior.

Os registros do servidor têm só esses quatro campos e a data. Se quiser que o seu seja removido,
informe o número aleatório (ele fica no arquivo `uso.json` da pasta de configuração do app,
enquanto a opção estiver ligada).

Se você recusar, ou se a versão que você instalou não tiver o recurso, nada é enviado.

## 4. Rede dos aparelhos (Pro DJ Link, experimental)

Se você usar o recurso de escutar a rede dos CDJ/XDJ, o DJPro apenas **recebe** os pacotes que os
aparelhos já mandam na rede local (nome do aparelho, número do player, endereço IP e o estado da
reprodução) e guarda no seu computador a lista do que tocou. Ele não envia nada pela rede dos
aparelhos e **nada disso sai do seu computador**: não entra em relatórios de erro nem na contagem de
uso. O recurso só funciona quando você o liga.

## Seus direitos

Como não há cadastro, não há dados pessoais associados a você para consultar ou apagar. Se você
quiser que um relatório ou o seu registro de contagem seja removido, ou tiver qualquer dúvida de privacidade, abra uma issue em
`github.com/drizion/djpro` sem dados sensíveis ou escreva ao mantenedor pelo perfil do GitHub.

## Mudanças

Mudanças nesta política aparecem neste arquivo, com a data no topo.
