## Biblioteca (spec §10).

lib-section-library = Biblioteca
lib-section-genres = Gêneros
lib-section-folders = Pastas
lib-view-all = Todas
lib-view-no-genre = Sem gênero
lib-view-genre-unconfirmed = Gênero não confirmado
lib-view-no-bpm = Sem BPM
lib-view-unreadable = Ilegíveis
lib-view-missing = Ausentes
lib-view-dirty = Não gravadas
lib-search-placeholder = Buscar…  ex.: bpm:124-128 genero:house nota>=3
lib-count = { $shown } de { $total }
lib-selected = { $count ->
    [one] 1 selecionada
   *[other] { $count } selecionadas
}
lib-empty = Nenhuma faixa aqui.
lib-empty-scan = Escaneie uma pasta para começar.
lib-rescan = Escanear de novo

col-title = Título
col-artist = Artista
col-genre = Gênero
col-bpm = BPM
col-key = Tom
col-energy = Energia
col-rating = Nota
col-duration = Tempo
col-format = Formato

## Campos (inspetor e histórico)
field-title = Título
field-artist = Artista
field-album = Álbum
field-version = Versão
field-genre = Gênero
field-rating = Nota
field-bpm = BPM
field-key = Tom
field-energy = Energia
field-lufs = Loudness (LUFS)
field-year = Ano
field-comment = Comentário
field-artwork = Capa

inspector-batch = Edição em lote
inspector-tracks = { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
inspector-various = ‹vários›
inspector-empty = Selecione uma ou mais faixas
inspector-file = Arquivo
inspector-history = Histórico do arquivo
inspector-not-written = Alteração ainda não gravada no arquivo

## Histórico (spec §4.4)
history-edit = { $fields } em { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
history-undone = Desfeito: { $what }
history-redone = Refeito: { $what }
history-nothing-undo = Nada para desfazer
history-nothing-redo = Nada para refazer
history-empty = Nenhuma alteração registrada
history-origin-user = Você
history-origin-garimpo = Garimpo
history-origin-external = Fora do app
history-undone-tag = desfeito
history-close = Fechar

## Painel de waveform (spec §10.7)
wave-empty = Selecione uma faixa para ver a waveform
wave-analyzing = Analisando a faixa…
wave-analyzing-hint = Gerando a waveform. Na primeira vez leva alguns segundos; depois fica salva.
wave-overview = Visão geral da faixa
wave-detail = Detalhe da waveform
wave-zoom-in = Aproximar
wave-zoom-out = Afastar
wave-zoom = { $seconds } s

## Gravação nas tags (spec §10.6)
tags-write = Gravar tags ({ $count })
tags-writing = Gravando…
tags-auto = Automático
tags-auto-hint = Grava sozinho { $seconds } segundos depois da última edição
tags-written = { $count ->
    [one] Tags de 1 arquivo gravadas
   *[other] Tags de { $count } arquivos gravadas
}
tags-write-failed = { $count ->
    [one] Não foi possível gravar 1 arquivo
   *[other] Não foi possível gravar { $count } arquivos
}
history-tag-write = Tags gravadas em { $count ->
    [one] 1 arquivo
   *[other] { $count } arquivos
}
field-file-tags = Tags do arquivo
history-written = gravadas

## Extrair do nome do arquivo (spec §10.4)
filename-open = Extrair do nome
filename-title = Extrair do nome do arquivo
filename-pattern = Padrão
filename-auto = Detectar automaticamente (ex.: {"{artist} - {title} ({version})"})
filename-track = Nº da faixa
filename-overwrite = Sobrescrever campos já preenchidos
filename-col-file = Arquivo
filename-col-before = Antes
filename-col-after = Depois
filename-nomatch = Nome não casa com o padrão
filename-summary = { $changes } com mudanças · { $matched } de { $total } casam
filename-cancel = Cancelar
filename-apply = Aplicar
filename-nothing = Nada para alterar
history-filename = Extraído do nome do arquivo: { $fields } em { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}

## Capa (spec §10.5)
cover-none = Sem capa
cover-various = { $count } de { $total } com capa
cover-choose = Escolher…
cover-filter = Imagens
cover-paste = Colar
cover-paste-hint = Clique para escolher uma imagem, ou selecione e cole (Ctrl+V)
cover-paste-none = Não há imagem na área de transferência
cover-folder = Da pasta
cover-folder-hint = Usa cover.jpg, folder.jpg ou parecida da pasta da faixa
cover-folder-none = Nenhuma imagem de capa na pasta da faixa
cover-remove = Remover
cover-normalize = Normalizar
cover-normalize-hint = JPEG quadrado de até 800 px, o que CDJ e XDJ leem melhor
cover-normalize-new = Normalizar capas novas para CDJ/XDJ
cover-normalize-none = As capas já estão normalizadas
cover-cdj-ready = pronta para CDJ
cover-use-for-all = { $count ->
    [one] Usar esta capa
   *[other] Usar esta capa nas { $count }
}
history-artwork-normalize = Capa normalizada em { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}

## Gerenciador de gêneros (spec §11)
genres-manage = Gerenciar gêneros
genres-title = Gêneros
genres-new = Novo gênero
genres-new-placeholder = Nome do novo gênero
genres-add = Adicionar
genres-tracks = Faixas
genres-aliases = Apelidos
genres-none = Nenhum gênero ainda
genres-favorite = Favorito
genres-color = Cor
genres-merge = Mesclar em…
genres-delete = Excluir
genres-merge-into = Mesclar em
genres-delete-to = Mover as faixas para
genres-no-genre = Deixar sem gênero
genres-confirm = Confirmar
genres-cancel = Cancelar
genres-show-empty = Mostrar os sem música ({ $count })
genres-delete-empty = Apagar gêneros sem música ({ $count })
genres-delete-empty-hint = Apaga os gêneros sem nenhuma faixa. Os favoritos (com estrela) ficam, e dá para desfazer.
genres-hint = Mesclar guarda o nome antigo como apelido: novos arquivos com esse nome caem no gênero certo.
history-genre-create = Gênero criado: { $name }
history-genre-rename = Gênero renomeado: { $from } → { $to }
history-genre-color = Cor alterada: { $name }
history-genre-favorite = Favorito alterado: { $name }
history-genre-merge = Gêneros mesclados: { $from } em { $into }
history-genre-delete = Gênero excluído: { $name }
history-genre-delete-to = Gênero excluído: { $name } (faixas movidas para { $into })

## Prévia (spec §10.7)
player-play = Tocar
player-pause = Pausar
player-read-failed = A leitura do arquivo foi interrompida (o disco pode estar ocupado ou desconectado). Tente tocar de novo.
player-unsupported = Não foi possível tocar este arquivo aqui (o formato pode não ser suportado pelo player).

## Central de duplicatas (spec §7.5)
dup-title = Duplicatas
dup-summary = { $groups } grupos · { $files } arquivos · { $size } recuperáveis
dup-scanning = Procurando duplicatas…
dup-refreshing = Conferindo mudanças…
dup-empty = Nenhuma duplicata encontrada
dup-level-identical = Idêntico
dup-level-version = Versão?
dup-hint-identical = Arquivos com exatamente o mesmo conteúdo. Mantenha um e mande o resto para a lixeira.
dup-hint-version = Mesmo artista e título, mas o áudio é diferente. Podem ser versões intencionais: confira antes de resolver.
dup-keep = Manter
dup-trash = Lixeira
dup-resolve = Resolver
dup-ignore = Ignorar grupo
dup-resolved = { $count ->
    [one] 1 arquivo foi para a lixeira
   *[other] { $count } arquivos foram para a lixeira
}
dup-failed = { $count ->
    [one] 1 arquivo não pôde ser movido
   *[other] { $count } arquivos não puderam ser movidos
}
dup-changed = { $count ->
    [one] 1 arquivo não era mais cópia (mudou desde a busca) e ficou de fora. A lista foi atualizada.
   *[other] { $count } arquivos não eram mais cópias (mudaram desde a busca) e ficaram de fora. A lista foi atualizada.
}
dup-ignored = Grupo ignorado
dup-confirm = Mandar { $count ->
    [one] 1 arquivo
   *[other] { $count } arquivos
} para a lixeira?
dup-confirm-note = Dá para desfazer com Ctrl+Z.
history-dup-resolve = Duplicatas resolvidas: { $count ->
    [one] 1 arquivo na lixeira
   *[other] { $count } arquivos na lixeira
}
history-relink = Faixas religadas: { $count }
history-relink-auto = Arquivos movidos religados sozinhos: { $count }
history-consolidate = Projeto consolidado: { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
} em { $destination }
history-missing-dismiss = Faixas ausentes dispensadas: { $count }
history-missing-restore = Faixas ausentes de volta à lista: { $count }
field-status = Situação do arquivo

## Assinatura da faixa (spec §7.4)
dup-level-same-audio = Mesmo áudio
dup-level-same-song = Mesma música
dup-hint-same-audio = O áudio é idêntico; só mudam tags, capa ou o formato do arquivo. Mantenha um.
dup-hint-same-song = É a mesma gravação em formatos ou qualidades diferentes. Mantenha a de melhor qualidade.
dup-auto-title = Aplicar todas as duplicatas de áudio igual
dup-auto-summary = { $groups ->
    [one] 1 grupo
   *[other] { $groups } grupos
} com o mesmo áudio · { $files ->
    [one] 1 cópia vai
   *[other] { $files } cópias vão
} para a lixeira · { $size } recuperáveis
dup-auto-explain = Vale para "Idêntico" e "Mesmo áudio", inclusive o que está dentro de "Mesma música" (WAV e FLAC com o mesmo áudio, por exemplo). Antes de apagar, o app confere que o arquivo mantido abre e toca inteiro e que cada cópia é mesmo igual a ele. Mantém o que tem mais metadados, ou o que você marcou. Versões e gravações parecidas ficam aqui para você decidir.
dup-auto-button = Aplicar todas
dup-auto-confirm = Mandar { $files ->
    [one] 1 cópia
   *[other] { $files } cópias
} para a lixeira?
dup-auto-confirm-note = Cada lote de até 50 grupos vira uma ação no histórico (Ctrl+Z restaura).
dup-auto-cancel = Parar
dup-bulk-search = Procurando grupos de áudio igual…
dup-bulk-verify = Conferindo se os arquivos abrem e se as cópias são iguais…
dup-bulk-apply = Mandando as cópias para a lixeira…
dup-bulk-progress = { $done } de { $total }
dup-bulk-done = { $count ->
    [one] 1 cópia foi para a lixeira
   *[other] { $count } cópias foram para a lixeira
} ({ $size } liberados)
dup-bulk-canceled = Interrompido: o que já foi para a lixeira continua lá e dá para desfazer.
dup-bulk-skipped = { $count ->
    [one] 1 grupo ficou para você decidir: o arquivo a manter não passou na conferência.
   *[other] { $count } grupos ficaram para você decidir: o arquivo a manter não passou na conferência.
}
dup-bulk-failed = { $count ->
    [one] 1 arquivo não foi mexido (mudou ou não pôde ser lido).
   *[other] { $count } arquivos não foram mexidos (mudaram ou não puderam ser lidos).
}
dup-convert-title = Converter para MP3 320 e manter só ele
dup-convert-summary = { $groups ->
    [one] 1 grupo
   *[other] { $groups } grupos
} da mesma música em arquivos de formato ou qualidade diferentes · { $files ->
    [one] 1 arquivo vai
   *[other] { $files } arquivos vão
} para a lixeira
dup-convert-explain = Para cada grupo: o arquivo de melhor qualidade (ou o que você marcou) vira um MP3 320 CBR em ID3v2.3, pronto para o XDJ, com os metadados juntados (a base é o arquivo que tem mais; os outros só completam o que falta). Vale também para grupos só de MP3 com bitrates diferentes. Se o grupo já tem um MP3 320, ele fica, sem converter. O original e as outras cópias vão para a lixeira, mas só depois que o MP3 novo for conferido inteiro.
dup-convert-button = Converter todas
dup-convert-one = Converter para MP3 320
dup-convert-confirm-all = Converter { $groups ->
    [one] 1 grupo
   *[other] { $groups } grupos
} e mandar { $files ->
    [one] 1 arquivo
   *[other] { $files } arquivos
} para a lixeira?
dup-convert-confirm-note = O arquivo de origem também vai para a lixeira (converter para MP3 não melhora a qualidade e, partindo de um original sem perdas, perde um pouco). Dá para desfazer com Ctrl+Z.
dup-convert-confirm-one = Gerar o MP3 320 a partir de { $format }, juntar os metadados e mandar { $count ->
    [one] 1 arquivo
   *[other] { $count } arquivos
} para a lixeira?
dup-convert-apply = Convertendo e juntando metadados…
dup-convert-done = { $converted ->
    [one] 1 MP3 320 criado
   *[other] { $converted } MP3 320 criados
}, { $count ->
    [one] 1 arquivo foi
   *[other] { $count } arquivos foram
} para a lixeira
dup-convert-skipped = { $count ->
    [one] 1 grupo ficou para você decidir (arquivo de origem com defeito ou falha ao converter).
   *[other] { $count } grupos ficaram para você decidir (arquivo de origem com defeito ou falha ao converter).
}
dup-sig-title = Assinatura das faixas
dup-sig-progress = { $done } de { $total } faixas analisadas
dup-sig-explain = Analisar o áudio permite achar a mesma música em outros formatos (WAV e MP3, por exemplo) e as faixas que soam parecido.
dup-sig-start = Analisar áudio
dup-sig-running = Analisando…
dup-sig-cancel = Parar

## Comparar A/B (spec §7.5)
ab-open = Comparar áudio (A/B)
ab-title = Comparar as versões
ab-position = Posição na música
ab-close = Fechar a comparação
ab-versions = Versões
ab-unplayable = não toca aqui
ab-not-aligned = sem alinhamento
ab-hint = As versões tocam juntas, alinhadas pela assinatura do áudio. X alterna, 1–9 escolhe a versão, Espaço toca ou pausa, Esc fecha.

## Conversão (spec §8)
conv-title = Conversão
conv-tracks = { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
conv-target = MP3 320 kbps
conv-saving = ~{ $size } economizados
conv-source = Origem
conv-preset = Preset
conv-preset-xdj = Compatível XDJ — MP3 320 kbps CBR, 44,1 kHz, estéreo, ID3v2.3
conv-where = Onde salvar
conv-where-beside = Ao lado do original
conv-where-beside-example = Musica.wav → Musica.mp3
conv-original = Original
conv-original-keep = Manter o arquivo original
conv-already = { $count ->
    [one] 1 faixa já tem versão MP3 e não entra
   *[other] { $count } faixas já têm versão MP3 e não entram
}
conv-none = Nenhuma faixa para converter com esta origem
conv-start = Converter { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
conv-running = Convertendo… { $done } de { $total }
conv-cancel = Parar
conv-done = { $count ->
    [one] 1 faixa convertida
   *[other] { $count } faixas convertidas
}
conv-failed = { $count ->
    [one] 1 não pôde ser convertida
   *[other] { $count } não puderam ser convertidas
}
conv-undo-hint = Ctrl+Z manda os MP3 criados para a lixeira.
conv-retry = Tentar novamente
conv-reason-exists = já existe um arquivo com o nome do MP3
history-convert = Convertidas para MP3: { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}

## Módulo de BPM (spec §13)
bpm-analyze = Analisar BPM
bpm-range = Faixa de BPM esperada
bpm-range-default = 75–165 BPM
bpm-range-fast = 160–180 (drum & bass)
bpm-range-slow = 60–110 (lento)
bpm-running = Analisando BPM… { $done } de { $total }
bpm-accept-all = Aceitar sugestões ≥ { $percent }% ({ $count })
bpm-accept = Aceitar
bpm-reject = Recusar sugestão
bpm-use-alternative = Usar este valor (outra oitava)
bpm-done = { $analyzed ->
    [one] BPM sugerido para 1 faixa
   *[other] BPM sugerido para { $analyzed } faixas
}
bpm-done-failed = BPM sugerido para { $analyzed }; { $failed } não puderam ser analisadas
history-suggestion = Sugestões aceitas: { $fields } em { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}

history-suggestion-reject = Sugestões recusadas: { $fields } em { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}

field-export = Exportada para
history-export = Exportação: { $count ->
    [one] 1 arquivo copiado
   *[other] { $count } arquivos copiados
}

## Exportação (spec §9)
exp-folders-title = Estrutura de pastas
exp-name-title = Nome do arquivo
exp-destination = Destino
exp-choose = Escolher pasta
exp-destination-placeholder = Destino
exp-preview = Prévia
exp-view-tree = Árvore
exp-view-list = Lista de exemplo
exp-blocks-available = Blocos disponíveis
exp-drop-here = Arraste um bloco para cá ou clique em um bloco acima
exp-move-up = Subir
exp-move-down = Descer
exp-remove = Remover
exp-shortcuts = Atalhos:
exp-preset-flat = Tudo em uma pasta
exp-preset-genre = Por gênero
exp-preset-bpm = Por BPM
exp-preset-genre-bpm = Gênero/BPM
exp-name-reset = Padrão: BPM - Artista - Título
exp-example = Exemplo:
exp-loading = Calculando a prévia…
exp-summary = { $count } faixas · { $size }
exp-conflicts = { $count ->
    [one] 1 nome repetido ganhou um número.
   *[other] { $count } nomes repetidos ganharam um número.
}
exp-too-long = { $count ->
    [one] 1 caminho longo demais para alguns aparelhos.
   *[other] { $count } caminhos longos demais para alguns aparelhos.
}
exp-more = … +{ $count }
exp-fallback-hint = Faixas sem esta informação
exp-start = Exportar { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
exp-done = { $count ->
    [one] 1 arquivo copiado
   *[other] { $count } arquivos copiados
}
exp-unchanged = { $count ->
    [one] 1 já estava no destino
   *[other] { $count } já estavam no destino
}
exp-failed = { $count ->
    [one] 1 arquivo não pôde ser copiado (já existe um diferente com o nome, ou erro de leitura).
   *[other] { $count } arquivos não puderam ser copiados (já existe um diferente com o nome, ou erro de leitura).
}
exp-undo-hint = Ctrl+Z manda as cópias para a lixeira.
exp-replaced = { $count ->
    [one] { $count } cópia antiga mudou e foi trocada (a antiga foi para a lixeira)
   *[other] { $count } cópias antigas mudaram e foram trocadas (as antigas foram para a lixeira)
}
exp-update = Atualizar { $count ->
    [one] { $count } faixa
   *[other] { $count } faixas
}
exp-up-to-date = Tudo em dia neste destino
exp-inc-title = Neste destino:
exp-inc-fresh = { $count ->
    [one] { $count } nova
   *[other] { $count } novas
}
exp-inc-unchanged = { $count ->
    [one] { $count } já está lá
   *[other] { $count } já estão lá
}
exp-inc-changed = { $count ->
    [one] { $count } mudou (a cópia antiga vai para a lixeira)
   *[other] { $count } mudaram (as cópias antigas vão para a lixeira)
}
exp-inc-blocked = { $count ->
    [one] { $count } com outro arquivo no lugar: não será copiada
   *[other] { $count } com outro arquivo no lugar: não serão copiadas
}
exp-profile-title = Perfil
exp-profile-none = Sem perfil
exp-profile-save-as = Salvar como perfil
exp-profile-name-placeholder = Nome do perfil (ex.: Pendrive XDJ)
exp-profile-save = Salvar
exp-profile-cancel = Cancelar
exp-profile-update = Atualizar o perfil
exp-profile-rename = Renomear perfil
exp-profile-delete = Apagar perfil
exp-profile-changed = Alterado desde que foi salvo
history-profile-create = Perfil de exportação criado: { $name }
history-profile-rename = Perfil de exportação renomeado: { $name }
history-profile-update = Perfil de exportação atualizado: { $name }
history-profile-delete = Perfil de exportação apagado: { $name }
history-export-replace = Exportação: { $count ->
    [one] { $count } cópia antiga trocada
   *[other] { $count } cópias antigas trocadas
}
exp-bpm-size = Tamanho do intervalo de BPM
exp-bpm-step = De { $size } em { $size }
exp-bpm-format = Formato da pasta de BPM
exp-bpm-pad = Dígitos
exp-bpm-decimals = Decimais
exp-key-notation = Notação do tom
exp-text-placeholder = Nome da pasta
exp-original-hint = Repete a pasta de origem
exp-unknown-label = Sem dado:
exp-unknown-genre = Sem gênero
exp-unknown-bpm = Sem BPM
exp-unknown-artist = Sem artista
exp-unknown-rating = Sem nota
exp-unknown-key = Sem tom
exp-unknown-year = Sem ano
exp-folder-genre = Gênero
exp-folder-bpm = Faixa de BPM
exp-folder-artist = Artista
exp-folder-rating = Nota
exp-folder-key = Tom
exp-folder-year = Ano
exp-folder-original = Pasta original
exp-folder-text = Texto
exp-token-bpm = BPM
exp-token-genre = Gênero
exp-token-artist = Artista
exp-token-title = Título
exp-token-key = Tom
exp-token-rating = Nota
exp-token-year = Ano
exp-token-version = Versão
exp-token-sep = Separador
exp-token-text = Texto livre
history-rekordbox = rekordbox.xml gerado

## Integrações (spec §14)
int-available = Disponível
int-rb-explain = O DJPro gera um arquivo rekordbox.xml com suas faixas e playlists, e o Rekordbox importa. Nada é alterado dentro do Rekordbox por nós.
int-rb-generate = Gerar rekordbox.xml
int-rb-point-library = Apontar para a biblioteca
int-rb-point-library-hint = O Rekordbox usa os arquivos onde eles já estão.
int-rb-point-copies = Apontar para as cópias exportadas
int-rb-point-copies-none = Escolha antes uma pasta de destino na tela Exportação
int-rb-playlists-hint = As playlists seguem a estrutura de pastas da tela Exportação (ex.: DJPro › House › 120-129).
int-rb-button = Gerar arquivo
int-rb-done = { $tracks } faixas e { $playlists } playlists no arquivo
int-rb-how = Como importar no Rekordbox
int-rb-step-1 = No Rekordbox, abra Preferências › Avançado › Banco de dados.
int-rb-step-2 = Em "rekordbox xml", escolha o arquivo que o DJPro gerou.
int-rb-step-3 = No painel lateral, abra "rekordbox xml" e a pasta DJPro.
int-rb-step-4 = Arraste as playlists (ou a pasta inteira) para a coleção.

lib-view-review = Para revisar
field-review = Para revisar/remover
review-banner = { $count ->
    [one] 1 faixa marcada para remover. Nada foi apagado ainda.
   *[other] { $count } faixas marcadas para remover. Nada foi apagado ainda.
}
review-clear = Limpar
review-clear-hint = Manda os arquivos de todas as faixas desta lista para a lixeira
review-clear-title = Limpar Para revisar?
review-clear-body = { $count ->
    [one] O arquivo desta faixa vai para a lixeira do sistema e ela sai da biblioteca.
   *[other] Os arquivos destas { $count } faixas vão para a lixeira do sistema e elas saem da biblioteca.
}
review-clear-note = Dá para desfazer com Ctrl+Z, que traz os arquivos de volta da lixeira.
review-clear-check = Tenho certeza e quero mandar esses arquivos para a lixeira
review-clear-cancel = Cancelar
review-cleared = { $count ->
    [one] 1 arquivo foi para a lixeira
   *[other] { $count } arquivos foram para a lixeira
}
history-review-clear = Para revisar limpo: { $count ->
    [one] 1 arquivo na lixeira
   *[other] { $count } arquivos na lixeira
}

## Garimpo (spec §12)
gar-title = Garimpo
gar-filter = Filtro:
gar-filter-no-genre = Sem gênero
gar-filter-genre-unconfirmed = Gênero não confirmado
gar-filter-no-rating = Sem nota
gar-filter-no-bpm = Sem BPM
gar-filter-all = Todas
gar-autoplay = Tocar sozinho
gar-finish = Terminar
gar-loading = Montando a fila…
gar-empty = Nenhuma faixa neste filtro. Boa!
gar-marked = Para revisar
gar-next = Próxima
gar-rating-hint = Q W E R T ou Shift+0–5
gar-suggestion = Sugestão
gar-favorites = Favoritos
gar-new-genre = Gênero
gar-genre-placeholder = Buscar ou criar gênero…
gar-undo = Desfazer
gar-mark = Marcar p/ remover
gar-unmark = Tirar da revisão
gar-skip = Pular
gar-next-button = Próxima
gar-keys = Enter próxima · ↑ anterior · 1–9 gênero · Q–T nota · X remover · A aceitar BPM · S aceitar gênero · B detectar/reanalisar BPM · G novo gênero · ' 1º tempo aqui (Shift + ' mantém a grade) · Espaço tocar · ←/→ ±8 compassos · Backspace desfazer
gar-summary = Resumo da sessão
gar-sum-visited = faixas vistas
gar-sum-genres = com gênero
gar-sum-rated = com nota
gar-sum-removed = p/ revisar
gar-sum-time = no total
gar-sum-per-track = por faixa
gar-sum-by-genre = Por gênero
gar-sum-by-stars = Por nota
gar-continue = Continuar
gar-back-library = Voltar à biblioteca

history-cue-set = Hot cue { $slot } marcado
history-cue-add = Cue de memória criado
history-cue-update = Cue alterado
history-cue-delete = Cue excluído
history-beatgrid-set = 1º tempo do compasso marcado

## Cues (spec §10.7.2)
cue-hot = Hot cues
cue-memory = Memória ({ $count })
cue-jump = Ir para o hot cue { $slot }
cue-set = Marcar o hot cue { $slot } aqui
cue-delete = Excluir cue
cue-add-memory = Cue de memória no playhead (M)

## Loops (spec §10.7.2)
history-loop-add = Loop de memória criado
history-loop-set = Hot loop { $slot } marcado
loop-memory = Loops ({ $count })
loop-add = Loop { $beats }
loop-hint = Loop de memória no playhead (L, ou L + duração: L 4, L 1 6). Para desenhar, arraste na waveform segurando Alt
loop-needs-bpm = Os loops são medidos em tempos: analise o BPM da faixa primeiro
loop-halve = Metade do tamanho
loop-double = Dobro do tamanho
loop-exit = Sair do loop
loop-play = Tocar em loop
loop-delete = Excluir loop
loop-hot-jump = Tocar o hot loop { $slot }
loop-hot-set = Guardar o loop ativo no slot { $slot }
loop-seconds = { $seconds } s
history-rekordbox-import = Importado do Rekordbox: { $fields } em { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
history-cue-import = Cues importados: { $count }

int-rb-import-title = Importar do Rekordbox
int-rb-import-explain = No Rekordbox, exporte a coleção em Arquivo › Exportar coleção em formato xml. O DJPro lê as faixas que já estão na sua biblioteca: preenche campos vazios e traz os hot cues, cues de memória e loops.
int-rb-import-choose = Escolher rekordbox.xml
int-rb-import-matched = faixas encontradas na biblioteca (de { $total } no arquivo)
int-rb-import-unmatched = faixas fora das pastas desta área de trabalho (ignoradas)
int-rb-import-unmatched-hint = Para importar estas, adicione a pasta delas à área de trabalho. Exemplos:
int-rb-import-fields = campos novos em { $tracks } faixas
int-rb-import-cues = cues novos
int-rb-import-overwrite = Sobrescrever campos já preenchidos
int-rb-import-apply = Importar
int-rb-import-done = Importação concluída.
int-rb-import-undo = Ctrl+Z desfaz.

## Ajustes e temas (spec §15.2)
theme-title = Tema
theme-builtin = Embutido
theme-custom = Minha paleta
theme-customize = Paleta própria
theme-customize-hint = Os temas embutidos não mudam. Crie uma cópia do tema atual para ajustar as cores do seu jeito.
theme-create = Criar paleta a partir do tema atual
theme-contrast-ok = Contraste do texto dentro do recomendado
theme-preview-title = Prévia ao vivo
theme-preview-note = A prévia usa as cores do tema em edição
theme-preview-suggest = Tech House 87%
theme-preview-next = Próxima
theme-copy-name = { $name } (minha)
theme-name = Nome
theme-delete = Excluir paleta
theme-contrast-warning = Contraste baixo:
theme-pair-text-bg = texto sobre fundo
theme-pair-text-surface = texto sobre painel
theme-pair-muted-bg = texto secundário
theme-pair-accent-contrast = texto sobre o destaque
theme-group-surfaces = Fundos
theme-group-text = Texto
theme-group-accent = Destaque
theme-group-status = Estados
theme-group-waveform = Waveform e formatos
theme-token-bg = Fundo
theme-token-surface-1 = Painel
theme-token-surface-2 = Painel 2
theme-token-surface-3 = Painel 3
theme-token-border = Borda
theme-token-text = Texto
theme-token-text-muted = Texto secundário
theme-token-text-dim = Texto apagado
theme-token-accent = Destaque
theme-token-accent-contrast = Texto no destaque
theme-token-rating = Estrelas
theme-token-playhead = Playhead
theme-token-success = Sucesso
theme-token-warning = Aviso
theme-token-danger = Perigo
theme-token-waveform-low = Graves
theme-token-waveform-mid = Médios
theme-token-waveform-high = Agudos
theme-token-format-aiff = AIFF
theme-share = Compartilhar
theme-export = Exportar a paleta atual
theme-copy = Copiar
theme-copied = Paleta copiada
theme-import = Importar paleta
theme-imported = Paleta importada
theme-import-invalid = Esse texto não é uma paleta válida
theme-import-placeholder = Cole aqui o texto de uma paleta…

## Verificar pasta antes de importar (spec §7.5)
chk-title = Verificar pasta antes de importar
chk-explain = Compara uma pasta (um pack, os downloads) com a biblioteca sem importar nada.
chk-button = Escolher pasta
chk-summary = { $total } arquivos: { $known } já estão na biblioteca, { $better } em qualidade melhor que a sua, { $fresh } novos
chk-worse = { $count } são a mesma música em qualidade igual ou pior que a sua.
chk-new-size = Os novos ocupam { $size }.
chk-verdict-known = Já tem
chk-verdict-better = Melhor
chk-verdict-same-or-worse = Igual ou pior
chk-verdict-new = Novo

layout-views = Painéis
layout-toggle-sidebar = Mostrar ou ocultar a barra lateral
layout-toggle-wave = Mostrar ou ocultar a waveform
layout-toggle-inspector = Mostrar ou ocultar o inspetor
layout-reset = Restaurar o layout padrão
layout-resize-sidebar = Arraste para mudar a largura da barra lateral (duplo clique restaura)
layout-resize-inspector = Arraste para mudar a largura do inspetor (duplo clique restaura)
layout-resize-wave = Arraste para mudar a altura da waveform (duplo clique restaura)

grid-label = Grid
grid-show = Mostrar ou ocultar o grid de tempos e compassos
grid-snap = Quantizar
grid-snap-hint = Os cues grudam no tempo mais próximo do grid
grid-first = 1º tempo aqui
grid-first-hint = Marca o playhead como o primeiro tempo do compasso (corrige o grid). Com Quantizar ligado e a música tocando, vai para a batida mais próxima do clique e a grade não se mexe. Atalho: ' (parado, Shift + ' mantém a grade)
grid-first-kept = 1º tempo em { $time }; a grade não mudou
grid-first-already = Essa batida já é o 1º tempo

gar-bpm-placeholder = sem BPM
gar-bpm-detect = Detectar BPM
gar-bpm-detecting = Detectando BPM…

folders-add = Adicionar pasta
folders-add-hint = Escolha uma ou mais pastas de músicas; cada uma entra separada na biblioteca e é escaneada.
folders-expand = Mostrar subpastas
folders-collapse = Ocultar subpastas

settings-bpm-title = BPM
settings-bpm-confidence = Confiança mínima para aceitar BPM em lote
settings-bpm-confidence-hint = O botão "Aceitar sugestões" na Biblioteca só aplica as sugestões de BPM com confiança igual ou maior que este valor. Menor aceita mais faixas, com mais risco de erro. O padrão é 90%.
settings-bpm-reset = Voltar ao padrão (90%)
gar-bpm-redetect = Reanalisar (não é esse)
gar-bpm-redetect-hint = Procura outro andamento, diferente do sugerido e dos já recusados
gar-bpm-alternatives = Pode ser:
bpm-suggested-hint = BPM sugerido ({ $percent }% de confiança)
folders-remove = Tirar da biblioteca
folders-remove-confirm = Tirar "{ $name }" da biblioteca? Os { $count } arquivos não são apagados nem alterados. O que já foi analisado (BPM, waveform, sugestões) fica guardado e volta se você adicionar a pasta de novo.
folders-remove-yes = Tirar
folders-remove-no = Cancelar
folders-removed = Pasta "{ $name }" tirada da biblioteca
folders-remove-failed = Não foi possível tirar a pasta
history-manifest = Manifesto importado: { $fields } em { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}

mf-title = Levar análises para outra biblioteca
mf-explain = Copie BPM, beatgrid, cues, notas, gêneros e sugestões de uma biblioteca para outra, por exemplo do pendrive principal para o de backup. As faixas são reconhecidas pela assinatura do áudio, então não importa o nome do arquivo nem a pasta onde estão.
mf-export = Exportar desta biblioteca
mf-export-hint = Gera um arquivo pequeno, sem áudio e sem caminhos. Só entram faixas que já têm assinatura.
mf-export-button = Exportar manifesto
mf-export-done = { $count ->
    [one] 1 faixa exportada.
   *[other] { $count } faixas exportadas.
}
mf-export-nosig = { $count } faixas ainda sem assinatura ficaram de fora. Deixe o app calcular as assinaturas (ou abra Duplicatas) e exporte de novo.
mf-import = Importar nesta biblioteca
mf-import-hint = Escaneie as pastas desta biblioteca primeiro. Cada faixa do arquivo é procurada entre as faixas daqui.
mf-import-choose = Escolher manifesto
mf-matched = faixas reconhecidas aqui (de { $total } no arquivo)
mf-matched-by = { $audio } pelo áudio · { $file } pelo arquivo · { $fingerprint } por fingerprint (mesma música em outra codificação)
mf-unmatched = faixas do arquivo sem par nesta biblioteca (ignoradas)
mf-fields = campos a preencher em { $tracks ->
    [one] 1 faixa
   *[other] { $tracks } faixas
}
mf-cues = cues a adicionar (os que você já marcou nunca são trocados)
mf-beatgrids = beatgrids a trazer
mf-signature-missing = { $count } faixas desta biblioteca ainda não têm assinatura e podem não ser reconhecidas. Calcule as assinaturas e veja a prévia de novo.
mf-overwrite = Trocar também valores diferentes (padrão: só preencher o que está vazio)
mf-apply = Importar
mf-done = Importação concluída.
gar-show-marked = Mostrar marcadas para remover
gar-shuffle = Aleatório
gar-shuffle-hint = Embaralha a fila: as faixas aparecem em ordem aleatória, uma nova a cada vez que você liga
tags-progress = Gravando { $done } de { $total }
tags-progress-failed = { $count ->
    [one] 1 falhou
   *[other] { $count } falharam
}
tags-cancel = Parar
tags-canceled = Gravação interrompida: { $done } de { $total } arquivos. O resto continua pendente.
genres-more = Ler mais ({ $count })
genres-less = Mostrar menos
gar-options = Opções
gar-options-title = Opções do Garimpo
gar-autoplay-hint = começa a tocar a partir de um ponto do meio da faixa
gar-auto-suggest = Sugerir gênero e BPM sozinho
gar-auto-suggest-hint = já prepara a sugestão desta faixa e das próximas enquanto você ouve; nada é aplicado sem você aceitar
gar-learn = Treinar o modelo com os gêneros que eu escolho
gar-learn-hint = o gênero que você escolhe aqui já vale como confirmado. Ligado, o app refaz o treino logo depois e as próximas sugestões já aprendem com a sua escolha. Desligado, o treino só é refeito na tela Treinar
gar-genre-alt-hint = Escolher { $name } ({ $percent }% de chance)
gar-genre-analyzing = Analisando o gênero…
gar-genre-sug-label = Sugestão
gar-genre-no-sug = Sem sugestão para esta faixa
gar-show-marked-hint = ficam ocultas por padrão
gar-panel = Painel da sessão
gar-session = Nesta sessão
gar-shortcuts = Atalhos
gar-bpm-redetect-short = Reanalisar
gar-filters = Filtros
gar-filters-title = Filtros avançados
gar-f-hint = Dentro de cada grupo vale “ou”; entre grupos, “e”. Vale para esta sessão.
gar-f-genres = Gêneros
gar-f-bpm = BPM
gar-f-folder = Pasta
gar-f-artists = Artistas
gar-f-all-folders = Todas as pastas
gar-f-artist-search = Buscar artista…
gar-f-add = Adicionar
gar-f-min = BPM mínimo
gar-f-max = BPM máximo
gar-f-remove = Tirar filtro
gar-f-clear = Limpar filtros
gar-f-genre-search = Buscar gênero…
gar-f-no-genre = Nenhum gênero com esse nome
settings-bpm-favorites = BPMs favoritos
settings-bpm-favorites-hint = Os andamentos que você mais usa. Na análise, um BPM perto de um favorito ganha um pequeno desempate (ajuda a escolher entre, por exemplo, 98 e 130), um resultado muito próximo vira exatamente o favorito e os favoritos aparecem como alternativas quando a confiança é baixa.
settings-bpm-favorites-empty = Nenhum favorito ainda.
settings-bpm-favorites-add = Adicionar
settings-bpm-favorites-library = Mais comuns na sua biblioteca:

## Parecidas (spec §7.6)
sim-title = Parecidas
sim-weights = Parecida em
sim-weight-timbre = Som/timbre
sim-weight-bpm = Ritmo/BPM
sim-weight-key = Tom
sim-timbre = timbre { $pct }%
sim-bpm = { $bpm } BPM
sim-key-same = mesmo tom { $key }
sim-key-compatible = tom compatível { $from }→{ $to }
sim-key-clash = tom { $key }
sim-empty = Nenhuma faixa analisada para comparar ainda.
sim-not-analyzed = Para achar as parecidas, o DJPro precisa analisar o som desta faixa (é a mesma análise que acha duplicatas).
sim-coverage = Comparando com { $done } de { $total } faixas: analise o áudio para incluir as outras.

## Reconectar pastas (spec §5.3, §7.8)
rc-title = Reconectar pastas
rc-explain = Se a música mudou de lugar (outro computador, outra letra de unidade, HD novo), aponte onde ela está agora. Nada se perde: nota, gênero, cues e histórico continuam nas faixas, e tudo dá para desfazer com Ctrl+Z.
rc-banner = { $count ->
    [one] 1 pasta da biblioteca não foi encontrada neste computador.
   *[other] { $count } pastas da biblioteca não foram encontradas neste computador.
}
rc-missing-view = { $count ->
    [one] 1 arquivo da biblioteca não está mais nas pastas. Se ele só mudou de pasta, o DJPro religa sozinho ao escanear; se foi apagado, decida aqui.
   *[other] { $count } arquivos da biblioteca não estão mais nas pastas. Se só mudaram de pasta, o DJPro religa sozinho ao escanear; os apagados ficam aqui para você decidir.
}
rc-rescan = Escanear de novo
rc-dismiss = Dispensar { $count ->
    [0] selecionadas
    [one] 1 selecionada
   *[other] { $count } selecionadas
}
rc-dismiss-hint = Tira da lista de ausentes sem apagar nada: nota, cues e histórico da faixa ficam guardados.
rc-dismissed = { $count ->
    [one] 1 faixa dispensada
   *[other] { $count } faixas dispensadas
}
rc-sources = Pastas da biblioteca
rc-found = Encontrada
rc-not-found = Não encontrada
rc-tracks = { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
rc-missing = { $count } ausentes
rc-locate = Indicar onde está…
rc-change = Mudou de lugar?
rc-checking = Conferindo os arquivos…
rc-preview = { $found } encontradas · { $missing } não estão lá · { $changed } diferentes (ficam para revisar)
rc-apply-remap = Reconectar
rc-remapped = Pasta reconectada em { $path }
rc-lost = Faixas ausentes ({ $count })
rc-lost-explain = Escolha pastas onde as faixas podem estar. O DJPro reconhece cada arquivo pelo conteúdo, mesmo com outro nome, em outra subpasta ou com tags diferentes (pelo áudio, nas faixas já analisadas). Nada é copiado: a faixa só passa a apontar para o arquivo que já está aí.
rc-lost-hint-signature = Dica: as faixas que ainda não têm a assinatura de áudio só são reconhecidas pelo nome e pelo conteúdo do arquivo. Rode a análise de assinatura antes de trocar de computador para religar também as retagueadas.
rc-add-root = Adicionar pasta…
rc-remove-root = Tirar esta pasta da busca
rc-search = Procurar
rc-searching = Procurando…
rc-searching-audio = Conferindo o áudio dos arquivos: { $done } de { $total }
rc-none = Nenhuma faixa ausente foi encontrada nessas pastas.
rc-candidates = { $count ->
    [one] 1 arquivo encontrado
   *[other] { $count } arquivos encontrados
}
rc-relink = Religar { $count }
rc-relinked = { $count ->
    [one] 1 faixa religada
   *[other] { $count } faixas religadas
}
rc-skipped = { $count ->
    [one] 1 arquivo não foi religado (fora das pastas da biblioteca ou já usado por outra faixa)
   *[other] { $count } arquivos não foram religados (fora das pastas da biblioteca ou já usados por outras faixas)
}
rc-level-rel-path = mesmo caminho
rc-level-name-size = mesmo nome e tamanho
rc-level-audio-hash = mesmo áudio (tags ou capa diferentes)
rc-level-quick-hash = mesmo conteúdo
rc-level-file-hash = arquivo idêntico
rc-ambiguous = há outro parecido
rc-outside = fora das pastas da biblioteca
rc-outside-hint = Alguns arquivos estão fora das pastas da biblioteca. Se uma pasta inteira mudou de lugar, use "Mudou de lugar?" nela; se não, adicione a pasta nova à biblioteca e procure de novo.

## Tom (spec §13.3)
key-analyze = Analisar tom
key-running = Analisando tom… { $done } de { $total }
key-accept-all = Aceitar tons ≥ { $percent }% ({ $count })
key-suggested-hint = Tom sugerido ({ $percent }% de confiança)
key-suggestion = Tom sugerido
key-use-alternative = Usar este tom
key-reject = Recusar sugestão de tom
key-reanalyze = Analisar o tom de novo
key-done = { $analyzed ->
    [one] Tom sugerido para 1 faixa
   *[other] Tom sugerido para { $analyzed } faixas
}
key-done-failed = Tom sugerido para { $analyzed }; { $failed } não puderam ser analisadas

## Loudness e energia (spec §13.3)
energy-analyze = Analisar energia
energy-analyze-hint = Mede o loudness (LUFS) e sugere a energia (1–10) e o ponto do drop
energy-running = Analisando energia… { $done } de { $total }
energy-suggested-hint = Energia sugerida pelo volume, pela pegada e pelo fôlego da faixa
energy-reject = Recusar sugestão de energia
energy-lufs = { $lufs } LUFS
energy-lufs-hint = Loudness integrado (EBU R128): quanto mais perto de 0, mais alta a faixa soa
energy-done = { $analyzed ->
    [one] Loudness medido e energia sugerida para 1 faixa
   *[other] Loudness medido e energia sugerida para { $analyzed } faixas
}
energy-done-failed = Analisadas { $analyzed }; { $failed } não puderam ser lidas
history-loudness = Loudness medido em { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}

## Confirmação do gênero (spec §11.2): só o gênero confirmado ensina o módulo de gênero
field-genre_state = Confirmação do gênero
field-suggestion_state = Sugestão
suggestion-state-pending = Pendente
suggestion-state-rejected = Recusada
genre-state-confirmed = Confirmado
genre-state-file = Do arquivo
genre-state-unreviewed = Aceito sem revisão
genre-state-doubtful = Duvidoso
genre-state-confirmed-hint = Você confirmou este gênero: ele ensina o detector.
genre-state-file-hint = Veio das tags do arquivo e você ainda não confirmou: não ensina o detector.
genre-state-unreviewed-hint = Aceito em lote, sem você olhar a faixa: não ensina o detector até você confirmar.
genre-state-doubtful-hint = Você marcou como errado ou amplo demais: não ensina o detector até você corrigir ou confirmar.
genre-state-batch = { $count } com gênero ainda não confirmado
genre-confirm = Está certo
genre-confirm-all = Confirmar gêneros
genre-confirm-hint = Confirmar este gênero: a faixa passa a ensinar o detector
genre-doubt = Errado
genre-doubt-hint = Marcar como errado ou amplo demais: a faixa deixa de ensinar o detector até você corrigir
history-genre-confirm = Gênero confirmado em { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
history-genre-doubt = Gênero marcado como duvidoso em { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}

history-genre-untrain = Faixa tirada do treino em { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
history-genre-forget = Treino do gênero esquecido em { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}

## Treinar e revisar gêneros (spec §11.2.3 e §11.2.4)
mode-garimpar = Garimpar
mode-treinar = Treinar gênero
mode-revisar = Revisar gêneros
mode-switch = Modo do garimpo
train-title = Treinar gênero
train-progress = { $done } de { $total } neste lote
train-loading = Escolhendo as faixas que mais ensinam…
train-why-seed = Faltam exemplos deste gênero
train-why-disagree = O arquivo e o app discordam
train-why-uncertain = O app está em dúvida
train-current = Gênero atual
train-guess = Palpite do app
train-guess-none = Ainda sem palpite: confirme faixas de ao menos 2 gêneros para o app aprender.
train-alternatives = Outras opções
train-neighbors = Por quê
train-neighbors-hint = As faixas que você confirmou e que mais se parecem com esta
train-neighbors-none = Sem faixas parecidas ainda.
train-similar = { $percent }% parecida
train-accept = Aceitar palpite
train-keep = Gênero atual está certo
train-broad = Amplo demais
train-broad-hint = Marca como duvidoso, sem ensinar o app, para refinar depois
train-skip = Pular
train-skip-hint = Não treinar esta faixa agora (não é boa, não combina com o que você toca, ou o gênero não interessa). Nada muda nela e ela não volta até você fechar o app
train-undo = Desfazer
train-pick = Outro gênero
train-search-genre = Buscar gênero
train-chosen = Gênero: { $genre }
genre-picker-create = Criar gênero “{ $name }”
genre-picker-empty = Nenhum gênero na lista
train-keys = Enter aceitar palpite · C manter o atual · 1–9 gênero · G buscar · A amplo demais · S pular · Espaço tocar · Backspace desfazer
train-autoplay = Tocar ao chegar na faixa
train-model = Modelo
train-accuracy = Acerto estimado
train-accuracy-hint = Calculado só com as faixas que você confirmou. Só muda quando o app treina de novo: ao começar e ao terminar cada lote.
train-accuracy-none = Ainda sem modelo
train-gain-zero = Sem mudança no acerto neste lote
train-gain-up = +{ $points } pts de acerto neste lote
train-gain-down = −{ $points } pts de acerto neste lote
train-learned = Aprendeu com { $count ->
    [one] 1 faixa confirmada
   *[other] { $count } faixas confirmadas
}
train-genres = Gêneros
train-genre-ready = pode sugerir
train-genre-needs = faltam { $count }
train-genre-count = { $count } confirmadas
train-confusions = O app confunde
train-confusion-row = { $a } ↔ { $b }
train-confusion-tracks = { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
train-focus = Treinar só estes dois
train-focus-on = Lote focado em { $a } e { $b }
train-focus-clear = Voltar ao lote geral
train-forget = Esquecer treino deste gênero
train-forget-hint = As faixas confirmadas nele voltam a "do arquivo" (desfazível)
train-untrain = Tirar a última faixa do treino
train-untrain-hint = O gênero dela continua, mas ela deixa de ensinar o app
train-refresh = Atualizar modelo
train-refreshing = Treinando…
train-batch-done = Lote concluído
train-batch-taught = { $count ->
    [0] Nenhuma faixa ensinada neste lote.
    [one] 1 faixa ensinada neste lote.
   *[other] { $count } faixas ensinadas neste lote.
}
train-next-batch = Próximo lote
train-empty-title = Nada para ensinar agora
train-empty-no-model = O app ainda não tem exemplos para escolher o que perguntar. Confirme o gênero de ao menos 3 faixas em 2 gêneros (botão "Está certo") e analise o áudio delas (Duplicatas → Analisar áudio).
train-empty-done = Você passou por tudo que o app tinha para perguntar. Volte depois de adicionar músicas ou analisar mais áudio.
train-empty-skipped = Só restam as faixas que você pulou neste lote.
train-empty-retry = Oferecer as puladas de novo
review-title = Revisar gêneros
review-intro = As faixas agrupadas pelo gênero que têm hoje. O app só aponta divergências com o que aprendeu das faixas que você confirmou.
review-summary = { $unconfirmed } por confirmar · { $divergent } parecem de outro gênero
review-group-meta = { $total } faixas · { $unconfirmed } por confirmar
review-group-diverge = { $count } parecem de outro gênero
review-accuracy = acerto { $percent }%
review-accuracy-hint = Em { $count } faixas que você confirmou como { $genre }, o app acertaria o gênero de { $percent }% delas se não soubesse a resposta
review-accuracy-none = sem medida
review-accuracy-none-hint = Poucas faixas confirmadas neste gênero para medir o acerto. Confirme mais no Treinar gênero
review-loading = Lendo os grupos…
review-seem = { $count } parecem { $genre }
review-avg = confiança média { $percent }%
review-listen = Ouvir amostras
review-listen-close = Fechar amostras
review-play = Tocar amostra
review-pause = Pausar amostra
review-swap = Trocar { $count } para { $genre }
review-pick-all = Marcar todas
review-pick-none = Desmarcar todas
review-pick-hint = Já marcadas as com { $percent }% ou mais de confiança.
review-agree = { $count } sem divergência
review-agree-hint = O app não achou razão para trocar. Confirmar só estas deixa as divergentes para você decidir.
review-confirm-agree = Confirmar estas
review-all-ok = Está tudo certo
review-all-ok-hint = Confirma todas as faixas do gênero, as divergentes inclusive
review-unanalyzed = { $count ->
    [one] 1 faixa sem áudio analisado: o app não opina.
   *[other] { $count } faixas sem áudio analisado: o app não opina.
}
review-no-model = O app ainda não aprendeu o bastante para apontar divergências. Treine com algumas faixas primeiro.
review-empty = Todas as faixas com gênero já estão confirmadas.
review-open = Abrir grupo
review-close = Fechar grupo
review-to-train = Treinar gênero

## Sugestão de gênero (spec §13.3)
genre-sug-run = Sugerir gênero
genre-sug-running = Sugerindo…
genre-sug-hint = Gênero sugerido pelas faixas parecidas que você confirmou ({ $percent }% de confiança)
genre-sug-swap-hint = Hoje: { $current }, que você ainda não confirmou. As faixas parecidas que você confirmou apontam outro gênero ({ $percent }% de confiança)
genre-sug-swap = Trocar
genre-sug-use = Usar este gênero
genre-sug-reject = Recusar sugestão de gênero (não volta a aparecer para esta faixa)
genre-odds-agree = O modelo concorda:
genre-odds-others = Outras prováveis
genre-odds-no-model = Para o app sugerir gêneros, confirme o gênero de ao menos 3 faixas em 2 gêneros diferentes.
genre-odds-no-timbre = Analise o áudio desta faixa (Analisar) para ver as sugestões de gênero.
genre-sug-accept-all = Aceitar gêneros ≥ { $percent }% ({ $count })
genre-sug-not-enough = Para sugerir gêneros, confirme o gênero de ao menos 3 faixas em 2 gêneros diferentes (botão "Está certo") e analise o áudio delas (Duplicatas → Analisar áudio). O que veio nas tags dos arquivos não ensina até você confirmar.
genre-sug-done = { $count ->
    [0] Nenhuma faixa para sugerir.
    [one] Gênero sugerido para 1 faixa, aprendendo com { $learned } que você confirmou (acerta ~{ $accuracy }% nelas).
   *[other] Gênero sugerido para { $count } faixas, aprendendo com { $learned } que você confirmou (acerta ~{ $accuracy }% nelas).
}
genre-sug-swaps = { $count ->
    [one] 1 é troca de um gênero que você ainda não confirmou.
   *[other] { $count } são trocas de gêneros que você ainda não confirmou.
}
genre-sug-not-analyzed = { $count ->
    [one] 1 faixa sem gênero ainda precisa do áudio analisado.
   *[other] { $count } faixas sem gênero ainda precisam do áudio analisado.
}

## Listas inteligentes (spec §10.1)
smart-section = Listas inteligentes
smart-save = Salvar o filtro atual como lista inteligente
smart-save-hint = Filtre a biblioteca (busca, gênero, pasta, "Sem BPM"…) para salvar como lista inteligente
smart-name-placeholder = Nome da lista (Enter salva)
smart-rename = Renomear lista
smart-delete = Apagar lista (as faixas não são tocadas)
smart-update = Atualizar a lista com este filtro
smart-empty = Salve um filtro com + para ter uma lista que se atualiza sozinha.
history-smart-create = Lista inteligente criada: { $name }
history-smart-rename = Lista inteligente renomeada: { $name }
history-smart-update = Filtro da lista inteligente atualizado: { $name }
history-smart-delete = Lista inteligente apagada: { $name }
history-playlist-create = Playlist criada: { $name }
history-playlist-folder-create = Pasta de playlists criada: { $name }
history-playlist-rename = Playlist renomeada: { $name }
history-playlist-move = Playlist movida: { $name }
history-playlist-delete = Playlist apagada: { $name }
history-playlist-add = { $count ->
    [one] 1 faixa adicionada à playlist { $name }
   *[other] { $count } faixas adicionadas à playlist { $name }
}
history-playlist-remove = { $count ->
    [one] 1 faixa tirada da playlist { $name }
   *[other] { $count } faixas tiradas da playlist { $name }
}
history-playlist-reorder = Faixas reordenadas na playlist { $name }

# Famílias e estilos de gênero (spec §11.2.4): "Funk" é a família e "Bruxaria", "Berimbau" são estilos.

# Histórico
history-genre-delete-empty = { $count ->
    [one] 1 gênero sem música apagado
   *[other] { $count } gêneros sem música apagados
}
history-genre-group = { $family }: { $count ->
    [one] 1 gênero agrupado
   *[other] { $count } gêneros agrupados
}
history-genre-parent = { $name } agora é estilo de { $family }
history-genre-unparent = { $name } saiu da família

# Convite e diálogo de agrupar
fam-banner = Encontrei { $count } gêneros que começam com “{ $name }”. Juntos numa família, o app aprende o { $name } como um todo e depois separa o estilo.
fam-banner-group = Agrupar em { $name }…
fam-banner-later = Agora não
fam-dialog-title = Agrupar em uma família
fam-dialog-sub = Nada é renomeado nem apagado. Dá para desfazer com Ctrl+Z.
fam-dialog-enter = Gêneros que entram em “{ $name }”
fam-dialog-confirmed = { $count ->
    [one] 1 confirmada
   *[other] { $count } confirmadas
}
fam-dialog-tracks = { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
fam-dialog-duplicate = (mesmo nome)
fam-dialog-merge = mesclar com { $name }
fam-dialog-add = Adicionar outro gênero…
fam-dialog-preview = Como vai ficar
fam-dialog-family-tag = família · { $count } estilos
fam-dialog-new-tag = nova família · { $count } estilos
fam-dialog-can-suggest = pode sugerir
fam-dialog-missing = { $count ->
    [one] falta 1
   *[other] faltam { $count }
}
fam-dialog-short = Mostrar só o estilo dentro da família
fam-dialog-short-hint = “Berimbau” em vez de “{ $name } Berimbau”. O nome do gênero continua o mesmo, só a tela fica mais limpa.
fam-dialog-train = O que muda no treino
fam-dialog-train-1 = Faixa confirmada num estilo conta também para { $name }.
fam-dialog-train-2 = Faixa confirmada só como { $name } (“estilo depois”) conta para a família e não para os estilos.
fam-dialog-train-3 = O app primeiro acerta a família, depois o estilo. Trocar um estilo por outro da mesma família deixa de contar como “errou o gênero”.
fam-dialog-more = Depois dá para colocar outros gêneros na família no Gerenciador de gêneros.
fam-dialog-confirm = Agrupar { $count } em { $name }

# Gerenciador de gêneros
genres-family = Família
genres-family-none = Sem família
genres-family-aria = Família de { $name }

# Treinar
train-family-sure = Tenho certeza de que é { $family }. Entre os estilos, { $a } e { $b } estão próximos ({ $pa }% × { $pb }%).
train-family-sure-one = Tenho certeza de que é { $family } ({ $percent }%).
train-pick-style = Escolha o estilo de { $family }
train-family-only = É { $family }, estilo depois
train-family-only-hint = Confirma só a família. A faixa treina { $family } e entra na fila Refinar, para você decidir o estilo quando quiser.
train-other-genre = Outro gênero…
train-more-styles = Mais { $count }…
train-accuracy-family = Acerta a família
train-accuracy-style = Acerta o estilo
train-accuracy-split = Hoje os dois erros se misturam em um número só. Separados, dá para ver se o problema é “{ $family } ou não” ou qual estilo.
train-confusion-same = mesma família
train-confusion-cross = famílias diferentes
train-confusion-note = Confusão dentro da família é leve. Entre famílias é o erro que importa, e fica em destaque.
train-family-header = { $name } · { $styles } estilos · { $tracks } faixas
train-family-own = Só { $name }
train-family-others = { $count } outros
train-family-chosen = Gênero: { $label }

# Garimpo
gar-family-step = Estilo de { $family }
gar-family-back = Voltar
gar-family-only = Só { $family }, estilo depois
gar-family-styles = { $count } estilos
gar-family-more = Mais { $count }…

# Fila Refinar
mode-refinar = Refinar
refine-title = Refinar o estilo
refine-sub = Faixas que o app já sabe que são da família, mas ainda sem estilo. Aceite a sugestão com um toque ou troque.
refine-count = { $count ->
    [one] 1 faixa esperando estilo
   *[other] { $count } faixas esperando estilo
}
refine-family-filter = Família
refine-all = Todas as famílias
refine-accept = Aceitar
refine-pick = Escolher estilo…
refine-no-guess = sem palpite ainda
refine-accept-all = Aceitar as { $count } sugestões acima de { $percent }%
refine-empty = Nenhuma faixa esperando estilo. Quando você confirmar uma faixa só como a família, ela aparece aqui.
refine-more = Mostrando { $shown } de { $total }.
refine-accepted = Estilo: { $label }

# Revisar
review-family = família · { $tracks } faixas
review-family-accuracy = família
review-family-none = Sem estilo definido
review-family-refine = decidir na fila Refinar
review-tag-title = Etiqueta gravada no arquivo
review-tag-style = Só o estilo
review-tag-style-hint = O nome do gênero como está. É o que sempre foi gravado.
review-tag-family-style = Família e estilo
review-tag-family-style-hint = Programas que filtram pela família continuam achando a faixa.
review-tag-family = Só a família
review-tag-family-hint = A faixa perde o estilo no arquivo, mas continua com ele no DJPro.
review-tag-note = Vale só para a gravação das tags. Dentro do DJPro a faixa continua no estilo.

# Biblioteca
lib-family-toggle = Mostrar ou esconder os estilos de { $name }
genres-family-tag = família · { $count } estilos
genres-family-locked = Uma família não pode ficar dentro de outra. Tire os estilos dela antes.

# Janela "Encontrar parecidas" e convite para analisar o som das faixas
simd-with = Músicas parecidas com
simd-loading = Procurando…
simd-track-failed = Não foi possível analisar o som desta faixa. Confira se o arquivo está na pasta e abre normalmente.
sim-setup-open = Analisar o som das faixas
analysis-title = Antes, analise o som das suas músicas
analysis-why = Para achar músicas parecidas, o DJPro compara o som de cada faixa. Essa análise também acha a mesma música em outros formatos e melhora as sugestões de gênero. Roda em segundo plano e você pode seguir usando o app.
analysis-background = Pode fechar esta janela: a análise continua em segundo plano e as parecidas aparecem aqui quando terminar.
analysis-auto = Analisar todas as faixas e as novas automaticamente
analysis-recommended = Recomendado
analysis-auto-desc = Analisa agora a biblioteca inteira e, daqui em diante, cada faixa que você adicionar. Dá para desligar em Ajustes.
analysis-once = Analisar todas as faixas só agora
analysis-once-desc = As faixas que você adicionar depois ficam sem análise até você pedir de novo.
analysis-folders = Escolher as pastas para analisar
analysis-folders-desc = Analisa só as pastas marcadas abaixo.
analysis-folder-tracks = { $count ->
    [one] { $count } faixa
   *[other] { $count } faixas
}
analysis-start = Analisar
analysis-settings-hint = Você pode mudar isso depois em Ajustes.

# Playlists manuais (spec §10)
playlist-section = Playlists
playlist-new = Nova playlist
playlist-new-folder = Nova pasta de playlists
playlist-name-placeholder = Nome da playlist (Enter salva)
playlist-folder-placeholder = Nome da pasta (Enter salva)
playlist-empty = Crie uma playlist e arraste faixas para ela, sem mexer nos arquivos.
playlist-order = Ordem da playlist
menu-playlist-open = Abrir playlist
menu-playlist-new-here = Nova playlist aqui
menu-playlist-folder-here = Nova pasta aqui
menu-playlist-rename = Renomear
menu-playlist-move-root = Mover para a raiz
menu-playlist-move-to = Mover para { $name }
menu-playlist-delete = Apagar (as faixas não são tocadas)
menu-playlist-add = Adicionar à playlist
menu-playlist-new = Nova playlist com estas faixas…
menu-playlist-remove = Tirar de { $name }

## Ajustes: seções e textos novos
settings-nav-general = Geral
settings-nav-appearance = Aparência
settings-nav-automation = Automação
settings-nav-experimental = Recursos experimentais
settings-nav-key = Chave do pendrive
settings-intro-general = Versão do app, atualizações, privacidade e o passeio de boas-vindas.
settings-intro-appearance = Escolha um tema ou crie a sua paleta. A prévia ao lado mostra as cores em uso.
settings-intro-automation = As análises sugerem valores. Nada é aplicado sem você aceitar.
settings-intro-experimental = Funções ainda em teste. Todas nascem desligadas: você liga uma de cada vez, depois de ler o aviso.
settings-privacy-title = Privacidade
settings-limit-title = Como o limite funciona
settings-limit-at = Limite em { $pct }%
settings-limit-accepted = aceita em lote
settings-limit-asks = pede confirmação
settings-limit-note = Com confiança baixa o Garimpo também lista outros BPMs possíveis. As faixas acima são só um exemplo.

# ---- Barra da Biblioteca (menu Analisar, Gravar tags, Exibir e Filtros) ----
tb-search-label = Buscar nas faixas
tb-analyze = Analisar
tb-analyze-all = Analisar tudo
tb-analyze-all-hint = BPM, tom e energia de uma vez
tb-analyze-bpm = BPM
tb-analyze-key = Tom
tb-analyze-energy = Energia
tb-analyze-genre = Sugerir gênero
tb-analyze-cancel = Cancelar { $what }
tb-analyze-queued = Na fila de processos, começa quando o anterior terminar
tb-queued = { $count ->
    [one] 1 na fila
   *[other] { $count } na fila
}
tb-analyze-bpm-range = Faixa de BPM esperada
tb-running-one = { $what } { $done }/{ $total }
tb-running-many = { $count } análises
tb-sugg-ready = Sugestões prontas
tb-sugg-accept-all = Aceitar todas ≥ { $percent }%
tb-sugg-accept-one = Aceitar as sugestões de { $what } ≥ { $percent }%
tb-sugg-chip = { $what } { $count }
tb-write-options = Opções de gravação
tb-write-short = Gravar
tb-view = Exibir
tb-view-sidebar = Lateral
tb-view-wave = Waveform
tb-view-inspector = Inspetor
tb-filters = Filtros
tb-filters-title = Filtrar a lista
tb-filters-clear = Limpar filtros
tb-filters-bpm = BPM
tb-filters-bpm-min = Mínimo
tb-filters-bpm-max = Máximo
tb-filters-bpm-preset-low = até { $max }
tb-filters-bpm-preset-mid = { $min }–{ $max }
tb-filters-bpm-preset-high = { $min }+
tb-filters-key = Tom
tb-filters-key-hint = Escolha um ou mais
tb-filters-energy = Energia
tb-filters-energy-min = De
tb-filters-energy-max = Até
tb-filters-rating = Nota mínima
tb-filters-rating-any = Qualquer
tb-filters-rating-n = { $count }+ estrelas
tb-filters-genre = Gênero
tb-filters-genre-any = Qualquer
tb-filters-genre-many = { $count } gêneros
tb-chip-bpm = BPM { $range }
tb-chip-key = Tom { $keys }
tb-chip-energy = Energia { $min }–{ $max }
tb-chip-rating = Nota ≥ { $min }
tb-chip-genre = Gênero { $name }
tb-chip-genres = { $count } gêneros
tb-chip-remove = Remover o filtro { $label }
tb-sugg-reject-all = Rejeitar todas ({ $count })
tb-sugg-more = Mais opções das sugestões

## Consolidar projeto (spec §7.9)
rc-consolidate = Consolidar projeto…
rc-consolidate-hint = Junta as músicas de todas as pastas num lugar só (pendrive, SSD ou pasta), para levar o projeto inteiro.
cons-title = Consolidar projeto
cons-explain = Reúne as músicas de todas as pastas da biblioteca (HD, SSD, pendrive) num destino só. As faixas continuam as mesmas: nota, gênero, cues, análises e histórico vão junto, e só o endereço muda.
cons-step-dest = 1. Para onde levar as músicas
cons-step-preview = 2. Conferir antes de copiar
cons-pick-dest = Escolher destino…
cons-change-dest = Trocar
cons-no-dest = Nenhum destino escolhido
cons-dest-hint = Pode ser uma pasta no SSD, num HD ou num pendrive. Uma pasta que ainda não existe é criada.
cons-layout = Organização no destino
cons-layout-per-source = Uma pasta por origem
cons-layout-per-source-hint = Mantém a organização de cada pasta de origem, dentro de uma subpasta com o nome dela.
cons-layout-flat = Tudo junto
cons-layout-flat-hint = Todas as músicas direto no destino. Nomes repetidos ganham (2), (3)…
cons-disk-ssd = SSD
cons-disk-slow = HD / USB
cons-sum-copy = faixas a copiar
cons-sum-size = a copiar
cons-sum-free = livres no destino
cons-sum-already = já estão no destino
cons-sum-renamed = nomes repetidos
cons-renamed = nome mudou
cons-no-space = Não há espaço no destino: precisa de { $need } e há { $free } livres.
cons-dest-disk = Destino em { $disk }
cons-speed-parallel = origem e destino em SSD: copia várias faixas ao mesmo tempo
cons-speed-sequential = copia uma faixa por vez, em ordem, para não sobrecarregar o disco
cons-blocked-not-a-folder = O destino escolhido é um arquivo, não uma pasta.
cons-blocked-inside-source = O destino fica dentro de uma pasta da biblioteca. Escolha um lugar fora dela (ou a própria pasta da biblioteca).
cons-blocked-no-tracks = A biblioteca não tem faixas para consolidar.
cons-missing = { $count ->
    [one] 1 faixa ausente
   *[other] { $count } faixas ausentes
}
cons-missing-hint = Não há arquivo para copiar. Elas ficam onde estão e continuam em Ausentes; não são ignoradas.
cons-more = e mais { $count }
cons-start = Consolidar { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
cons-safe = Nada é apagado nem sobrescrito. Dá para desfazer com Ctrl+Z.
cons-done = Projeto consolidado
cons-done-canceled = Consolidação cancelada: o que já foi copiado foi religado
cons-done-summary = { $moved } faixas agora apontam para o destino ({ $copied } copiadas, { $size }).
cons-released = { $count ->
    [one] 1 pasta de origem saiu da biblioteca (ficou sem faixas).
   *[other] { $count } pastas de origem saíram da biblioteca (ficaram sem faixas).
}
cons-failed = { $count ->
    [one] 1 faixa não foi copiada e continua na pasta de origem.
   *[other] { $count } faixas não foram copiadas e continuam nas pastas de origem.
}
cons-left-missing = { $count ->
    [one] 1 faixa ausente continua onde estava.
   *[other] { $count } faixas ausentes continuam onde estavam.
}
cons-originals = Os arquivos originais continuam nas pastas de origem. Desfazer devolve as faixas aos caminhos de antes e mantém as cópias no destino.
