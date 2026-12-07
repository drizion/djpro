## Geral do aplicativo. Convenção de chaves: <tela>-<elemento>[-<variação>], em kebab-case.

app-name = DJPro
app-tagline = Organize sua biblioteca de músicas

nav-library = Biblioteca
nav-garimpo = Garimpo
nav-conversion = Conversão
nav-export = Exportação
nav-duplicates = Duplicatas
nav-integrations = Integrações
nav-settings = Ajustes
nav-history = Histórico

jobs-running = { $count ->
    [one] { $count } tarefa
   *[other] { $count } tarefas
}

scan-result = { $count ->
    [one] { $count } música encontrada
   *[other] { $count } músicas encontradas
}

action-undo = Desfazer
action-redo = Refazer
action-cancel = Cancelar
action-back = Voltar

soon = Em breve
tema-estudio-escuro = Estúdio Escuro
tema-estudio-claro = Estúdio Claro
tema-alto-contraste = Alto Contraste
tema-cabine = Cabine

## Atualização do app (pelas Releases do GitHub)
update-title = DJPro { $version } disponível
update-text = Você está na versão { $current }. A atualização é baixada do GitHub e instalada por aqui mesmo.
update-manual = Esta instalação é feita por pacote do sistema, então o app não se atualiza sozinho. Baixe o pacote novo na página das versões.
update-install = Atualizar agora
update-later = Depois
update-open-page = Abrir página da versão
update-downloading = Baixando a atualização…
update-ready = Pronto! Reinicie o DJPro para usar a versão nova.
update-restart = Reiniciar agora
update-uptodate = Você já está na versão mais recente.
update-check-failed = Não foi possível procurar atualizações. Confira sua conexão com a internet.
update-install-failed = Não foi possível instalar a atualização. Tente de novo ou baixe a versão nova na página das versões.

## Ajustes: versão, atualização, relatórios de erro e passeio
settings-about-title = Sobre e atualizações
settings-version = DJPro, versão { $version }
settings-update-check = Procurar atualização
settings-update-checking = Procurando…
settings-update-available = Versão { $version } disponível.
settings-update-hint = O DJPro procura versões novas sozinho ao abrir e avisa quando houver. A atualização é baixada das versões publicadas no GitHub e conferida antes de instalar.
settings-reports-hint = Quando algo dá errado, o DJPro envia um relatório anônimo com a mensagem do erro, a versão do app, o sistema e a arquitetura do computador. Nunca vão nomes de músicas, de pastas ou de arquivos.
settings-usage-hint = Uma vez por dia o DJPro envia um número aleatório da instalação, a versão do app, o sistema e a arquitetura, só para o projeto saber quantas pessoas usam. Nada da sua biblioteca, nome ou endereço vai junto. Ao desligar, o número é apagado.
settings-tour-title = Passeio de boas-vindas
settings-tour-hint = Reveja uma explicação rápida de gêneros, BPM, Garimpo e treino do modelo.
settings-tour-open = Ver o passeio

## Passeio de boas-vindas (só o que já funciona)
tour-aria = Passeio de boas-vindas
tour-count = Passo { $n } de { $total }
tour-start = Vamos lá
tour-next = Próximo
tour-back = Voltar
tour-skip = Pular
tour-finish = Concluir
tour-reports = Enviar relatórios de erro anônimos
tour-reports-hint = Ajuda a corrigir problemas do seu sistema. Nunca inclui nomes de músicas nem de pastas. Dá para mudar em Ajustes.
tour-usage = Contar que estou usando o DJPro (anônimo)
tour-usage-hint = Um aviso por dia, com um número aleatório, a versão e o sistema, só para saber quantas pessoas usam. Sem nomes, músicas ou pastas. Dá para mudar em Ajustes.
tour-welcome-title = Bem-vindo ao DJPro
tour-welcome-text = Um passeio de um minuto pelo que já dá para usar: gêneros, BPM, Garimpo e o treino que ensina o DJPro a reconhecer o seu gosto.
tour-genres-title = Seus gêneros
tour-genres-text = Este botão abre o gerenciador: crie gêneros, marque os favoritos com a estrela (eles ficam sempre à mão) e apague os que estão sem música. Gêneros vazios ficam escondidos da lista.
tour-groups-title = Grupos e subgêneros
tour-groups-text = Junte gêneros parecidos em um grupo, como House com Deep House e Tech House dentro. O grupo aparece com uma setinha: clique nela para ver os subgêneros. As faixas dos subgêneros também contam para o grupo.
tour-bpm-title = BPM
tour-bpm-text = Analisar BPM calcula o BPM das faixas que ainda não têm. Quando o DJPro tem bastante certeza, um botão aceita tudo de uma vez. Seus BPMs favoritos ficam em Ajustes.
tour-garimpo-title = Garimpo
tour-garimpo-text = Ouça as faixas uma a uma e decida rápido: gênero, BPM e estrelas com um toque. O DJPro já sugere o gênero e o BPM e mostra os 3 gêneros mais prováveis.
tour-train-title = O DJPro aprende com você
tour-train-text = Cada gênero que você confirma ensina o modelo, e quanto mais você confirma, mais ele acerta. Dentro do Garimpo, a aba Treinar confirma faixas em lote e a aba Revisar mostra o que ele sugeriu.
tour-done-title = Tudo pronto
tour-done-text = Para rever este passeio, abra Ajustes e escolha Ver o passeio. Boas garimpadas!

## Menus de contexto (clique direito)
menu-cut = Recortar
menu-copy = Copiar
menu-paste = Colar
menu-select-all = Selecionar tudo
menu-tracks = { $count } faixas selecionadas
menu-play = Tocar
menu-similar = Encontrar parecidas
menu-reanalyze-bpm = Reanalisar BPM e grade
menu-reanalyze-bpm-many = Reanalisar BPM e grade ({ $count })
menu-history = Histórico do arquivo
menu-reveal = Mostrar na pasta
menu-confirm-genre = Confirmar o gênero
menu-mark-review = Marcar para remover
menu-unmark-review = Tirar de Para revisar
menu-marked-review = { $count ->
    [one] 1 faixa foi para a lista Para revisar. Nada foi apagado.
   *[other] { $count } faixas foram para a lista Para revisar. Nada foi apagado.
  }
menu-unmarked-review = { $count ->
    [one] 1 faixa saiu da lista Para revisar.
   *[other] { $count } faixas saíram da lista Para revisar.
  }
menu-genre-favorite = Favoritar gênero
menu-genre-unfavorite = Tirar dos favoritos
menu-genre-show = Mostrar as faixas
menu-genre-manage = Gerenciar gêneros…
menu-smart-open = Abrir lista
menu-smart-rename = Renomear
menu-smart-delete = Excluir lista
menu-folder-show = Mostrar as faixas da pasta
menu-folder-reveal = Abrir no gerenciador de arquivos
menu-folder-remove = Remover da biblioteca…

settings-analysis-auto = Analisar o som automaticamente ao adicionar músicas
settings-analysis-hint = Mantém as faixas novas analisadas em segundo plano, para achar músicas parecidas, a mesma música em outros formatos e melhorar as sugestões de gênero.
