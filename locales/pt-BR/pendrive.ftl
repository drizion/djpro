# Pendrive DJPro (spec §14.2.8) e recursos experimentais.

exp-badge = Experimental
exp-title = Recursos experimentais
exp-intro = Funções ainda em teste. Todas nascem desligadas: você liga uma de cada vez, depois de ler o aviso.
exp-beta = O DJPro está em beta. Nada aqui mexe na sua biblioteca do Rekordbox do computador nem em pendrives que já passaram pelo Rekordbox. Mesmo assim, teste primeiro com um pendrive que você pode perder.
exp-on = Ligado
exp-off = Desligado
exp-soon = Em breve
exp-pendrive-name = Pendrive DJPro
exp-pendrive-desc = Cria um pendrive novo, só do DJPro, com a sua biblioteca, as análises (grade, ondas, cues) e as cópias das músicas, para tocar em CDJ, XDJ e no Rekordbox. O DJPro nunca grava num pendrive que já foi usado no Rekordbox (para trazer a biblioteca dele, use Importar pendrive do Rekordbox).
exp-pendrive-where = Aparece em Integrações › Pendrive DJPro
exp-device_library-name = Ler pendrive exportado (Device Library)
exp-device_library-desc = Lê o pendrive que o Rekordbox exportou (export.pdb ou exportLibrary.db e as análises), para trazer metadados, cues, grade e playlists das faixas que já estão na sua biblioteca. Só leitura: não grava nada no pendrive.
exp-master_db-name = Ler o master.db do computador
exp-master_db-desc = Abre o banco do Rekordbox somente para ler, a fim de trazer coleção, cues e playlists. Feche o Rekordbox antes. O DJPro nunca grava nesse banco.
exp-means-title = O que “experimental” quer dizer
exp-means-1 = Desligado por padrão. Só funciona depois que você liga e confirma o aviso.
exp-means-2 = Selo “Experimental” em toda tela do recurso, para você nunca esquecer.
exp-means-3 = Sempre com prévia e backup. Nada é gravado sem você ver o que vai mudar.
exp-means-4 = Pode mudar ou sair. Em versões novas o formato ou o comportamento podem ser ajustados.
exp-means-5 = Dá para desligar a qualquer momento; o que já foi gravado continua no lugar.

pd-warn-title = Ligar o Pendrive DJPro?
pd-warn-intro = Este recurso grava a sua biblioteca num pendrive para tocar em CDJ, XDJ e no Rekordbox. Ele ainda está em teste. Leia antes de ligar:
pd-warn-does-title = O que ele faz
pd-warn-does = Prepara um pendrive novo, que nunca passou pelo Rekordbox, só para o DJPro. Grava a biblioteca, as análises (grade, ondas e cues) e as cópias das músicas, nos dois formatos (aparelhos antigos e novos). Trabalha numa cópia no computador; só grava no pendrive quando você clica em Aplicar, depois de ver a prévia.
pd-warn-never-title = O que ele nunca faz
pd-warn-never = Gravar num pendrive que já foi usado no Rekordbox, nem na biblioteca do Rekordbox do computador. Formatar o pendrive ou apagar arquivos: o que sai da biblioteca vai para .djpro/trash, e dá para desfazer. Criar outras pastas ou arquivos na raiz além de PIONEER, Contents e .djpro.
pd-warn-risk-title = Riscos que ainda existem
pd-warn-risk = O formato foi conferido com um pendrive real e com emulador, mas ainda não foi testado em aparelhos físicos. Alguns modelos podem não ler. Antes de cada gravação o DJPro guarda um backup sozinho (os 10 mais recentes). Mesmo assim, teste primeiro com um pendrive que você pode perder.
pd-warn-ack = Entendi que o recurso é experimental e que devo testar com um pendrive descartável.
pd-warn-cancel = Cancelar
pd-warn-confirm = Ligar o recurso

pd-key-title = Chave do pendrive
pd-key-intro = A chave assina o marcador de cada Pendrive DJPro. É assim que o DJPro sabe que o pendrive foi preparado por ele. Sem a chave, este computador recusa os seus pendrives, por isso guarde uma cópia num lugar seguro.
pd-key-has = Este computador tem uma chave
pd-key-none = Este computador ainda não tem chave
pd-key-none-hint = Ela é criada na primeira vez que você prepara um pendrive. Você também pode importar a de outro computador seu.
pd-key-created = Criada em { $date } · impressão { $fingerprint }
pd-key-count = { $count ->
    [0] Nenhum pendrive assinado com ela ainda
    [one] 1 pendrive assinado com ela
   *[other] { $count } pendrives assinados com ela
}
pd-key-save-file = Salvar como arquivo…
pd-key-save-title = Salvar a chave do pendrive
pd-key-saved = Chave salva em arquivo.
pd-key-pick-file = Escolher arquivo…
pd-key-pick-title = Escolher o arquivo da chave
pd-key-known-title = Pendrives que a chave de hoje reconhece
pd-key-known-hint = Só os conectados têm a assinatura conferida agora; os outros aparecem como desconectados.
pd-key-known-empty = Nenhum pendrive ainda. Prepare um na tela Pendrive e ele aparece aqui.
pd-key-known-info = preparado em { $prepared }
pd-key-known-tracks = { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
pd-key-known-valid = ✓ assinatura válida
pd-key-known-offline = desconectado
pd-key-export-title = Exportar chave
pd-key-export-hint = Gera um texto que você guarda (gerenciador de senhas, por exemplo) ou leva para outro computador seu.
pd-key-export-show = Mostrar a chave
pd-key-copy = Copiar
pd-key-copied = Chave copiada.
pd-key-password = Trate como uma senha. Quem tem a chave consegue assinar pendrives como se fossem seus.
pd-key-import-title = Importar chave
pd-key-import-hint = Cole a chave de outro computador seu para este abrir os pendrives que aquele preparou.
pd-key-import-placeholder = DJPRO-KEY-1:…
pd-key-import-button = Importar chave
pd-key-import-replaces = Importar substitui a chave atual. Pendrives assinados pela chave de hoje passam a ser recusados até você importá-la de novo. O DJPro pede confirmação e mostra a impressão das duas chaves antes de trocar.
pd-key-confirm-title = Trocar a chave deste computador?
pd-key-confirm-current = Chave atual
pd-key-confirm-incoming = Chave nova
pd-key-confirm-yes = Trocar a chave
pd-key-imported = Chave importada.

pd-title = Pendrive DJPro
pd-intro = Escolha o pendrive. O DJPro só trabalha com pendrives novos ou que ele mesmo preparou, e nunca formata nem apaga nada.
pd-connected = Dispositivos conectados
pd-rescan = Procurar de novo
pd-none = Nenhum pendrive conectado. Conecte um e procure de novo.
pd-status-djpro = Pendrive DJPro
pd-status-new = Pode ser preparado
pd-status-refused = Recusado
pd-prepared-on = preparado em { $date }
pd-drive-tracks = { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
pd-drive-last = última aplicação { $when }
pd-when-today = hoje { $time }
pd-when-yesterday = ontem { $time }
pd-when-date-time = { $date } { $time }
pd-when-date = { $date }
pd-refused-hint = Os recusados aparecem só para você saber o motivo; não existe “forçar”.
pd-reasons-open = Ver os motivos
pd-reasons-close = Esconder os motivos
pd-prepare-label = Preparar este pendrive
pd-free = { $size } livres
pd-check-clean = Sem vestígios do Rekordbox
pd-check-clean-hint = Nenhum PIONEER, Contents, export.pdb ou configurações de aparelho na raiz.
pd-check-fs = Sistema de arquivos aceito
pd-check-fs-hint = { $fs } (o DJPro aceita FAT32 e exFAT).
pd-check-partition-gpt = Tabela de partição GPT
pd-check-partition-gpt-hint = Aparelhos Pioneer antigos podem não ler pendrive com GPT, mesmo em FAT32 ou exFAT. O DJPro não reparticiona nem formata: se o seu aparelho não enxergar o pendrive, refaça-o em MBR pelo sistema (isso apaga tudo nele).
pd-check-partition-mbr = Tabela de partição MBR
pd-check-partition-mbr-hint = A tabela que os aparelhos antigos conhecem.
pd-partition-gpt-short = GPT: aparelhos antigos podem não ler
pd-check-key = Chave do DJPro neste computador
pd-check-key-hint = Assina o marcador do pendrive. Guarde uma cópia em Ajustes › Chave do pendrive.
pd-will-create = O que vai ser criado
pd-will-create-hint = Nada mais na raiz. Nenhum arquivo seu é alterado, apagado ou movido. As músicas só são copiadas na hora de Aplicar, depois da prévia.
pd-prepare-button = Preparar Pendrive DJPro
pd-prepared = Pendrive preparado. Agora ele aparece como Pendrive DJPro.
pd-djpro-panel = Pendrive DJPro pronto
pd-djpro-hint = Este pendrive foi preparado pelo DJPro e a assinatura confere. Veja a prévia do que vai mudar antes de gravar qualquer coisa.
pd-pick = Escolha um pendrive na lista.
pd-off = O Pendrive DJPro está desligado. Ligue em Ajustes › Recursos experimentais.
pd-open-settings = Abrir Ajustes
pd-reasons-title = Por que um pendrive não é aberto
pd-reasons-intro = São as mensagens que o DJPro mostra quando recusa um pendrive. Nenhuma tem botão de “forçar” ou “abrir mesmo assim”: é uma regra de segurança, para o seu Rekordbox e os seus pendrives de palco nunca correrem risco.
pd-reason-traces-title = Já foi usado no Rekordbox
pd-reason-traces = Este pendrive tem PIONEER e export.pdb de antes do DJPro. O DJPro não abre, nem para ler, um pendrive que já passou pelo Rekordbox.
pd-reason-traces-fix = Use um pendrive novo (ou um que você já tenha esvaziado por conta própria) e deixe o DJPro prepará-lo.
pd-reason-marker-title = Sem o marcador do DJPro
pd-reason-marker = Não há .djpro/pendrive.json neste pendrive, ou o arquivo foi apagado. Sem o marcador o DJPro não sabe se foi ele que o preparou.
pd-reason-marker-fix = Se o pendrive está vazio e nunca foi usado, prepare-o de novo. Se tinha músicas suas, copie-as para o computador antes.
pd-reason-fs-title = Sistema de arquivos não aceito
pd-reason-fs = Os aparelhos Pioneer leem só FAT32 e exFAT, então o DJPro não grava em outro formato.
pd-reason-fs-fix = Formate o pendrive em exFAT pelo próprio sistema. O DJPro nunca formata nada por você.
pd-reason-key-title = Chave de outro computador
pd-reason-key = O marcador existe, mas foi assinado por uma chave que este computador não tem. Pode ser outro PC seu, ou um pendrive de outra pessoa.
pd-reason-key-fix = Importe a chave do computador que preparou o pendrive em Ajustes › Chave do pendrive.
pd-reason-tampered-title = Marcador alterado
pd-reason-tampered = A assinatura do marcador não confere com a chave: o arquivo foi modificado ou está corrompido. Por segurança o DJPro trata como se não existisse.
pd-reason-tampered-fix = Se você mesmo restaurou um backup antigo do pendrive, importe a chave que o assinou; senão, prepare outro pendrive.
pd-reason-big-title = Arquivo grande demais para FAT32
pd-reason-big = Há áudios com mais de 4 GB. O FAT32 não guarda arquivos desse tamanho. Isso é avisado antes de copiar, na prévia, e o pendrive continua aberto.
pd-reason-big-fix = Converta esses arquivos (Conversão › MP3 320) ou use um pendrive em exFAT.
pd-reason-what = O que fazer:
pd-reasons-footer = O DJPro também nunca abre, em nenhuma hipótese, a biblioteca do Rekordbox do seu computador (master.db, ANLZ, share) para escrever. A leitura do master.db só existe como recurso experimental, desligado por padrão.
pd-card-title = Pendrive DJPro
pd-card-text = Prepare um pendrive só do DJPro para tocar em CDJ, XDJ e no Rekordbox.
pd-card-open = Abrir

erro-experimental-off = Este recurso experimental está desligado. Ligue em Ajustes › Recursos experimentais.
erro-pendrive-not-a-directory = O caminho do pendrive não é uma pasta.
erro-pendrive-filesystem = O pendrive não está em FAT32 nem exFAT. O DJPro não formata: formate pelo sistema em exFAT.
erro-pendrive-rekordbox-traces = Este pendrive já foi usado no Rekordbox. O DJPro não o abre.
erro-pendrive-already-prepared = Este pendrive já tem a pasta do DJPro.
erro-pendrive-no-marker = Este pendrive não tem o marcador do DJPro.
erro-pendrive-no-key = Este computador ainda não tem a chave do DJPro. Importe a chave em Ajustes › Chave do pendrive.
erro-pendrive-marker-unreadable = O marcador do pendrive não pôde ser lido.
erro-pendrive-marker-format = O marcador foi criado por uma versão mais nova do DJPro.
erro-pendrive-marker-signature = A assinatura do marcador não confere: o pendrive é de outra chave ou foi alterado.
erro-pendrive-marker-field = O marcador do pendrive está incompleto ou inválido.
erro-pendrive-key-random = Não foi possível gerar a chave: o sistema não forneceu aleatoriedade.
erro-pendrive-key-format = Isto não parece uma chave do DJPro. Ela começa com DJPRO-KEY-1:.
erro-pendrive-key-checksum = A chave está incompleta ou com erro de digitação. Copie de novo.
erro-pendrive-key-exists = Este computador já tem outra chave. Confirme a troca para importar.

job-pendrive-plan = Preparando a prévia do pendrive

pda-title = Aplicar no pendrive
pda-title-done = Aplicado ao pendrive
pda-title-backups = Backups do pendrive
pda-planning = Analisando as faixas e comparando com o pendrive. Nada é gravado agora.
pda-preview-hint = Prévia do que vai mudar no pendrive. Nada foi gravado ainda.
pda-new = novas
pda-updated = atualizadas
pda-trash = vão para .djpro/trash
pda-unchanged = sem mudança
pda-what-changes = O que muda
pda-kind-new = Nova
pda-kind-updated = Atualizada
pda-kind-trash = Lixeira
pda-kind-conflict = Conflito
pda-conflict-note = Já existe um arquivo com esse nome no pendrive. A nova entra como { $name }.
pda-ck-conflicts = { $count ->
    [one] 1 nome em conflito
   *[other] { $count } nomes em conflito
  }
pda-ck-conflicts-hint = Ficam com o sufixo (2). Nenhum arquivo existente é sobrescrito.
pda-more = + { $count } outras linhas
pda-trash-title = Lixeira do DJPro no pendrive
pda-trash-summary = { $count ->
    [one] 1 faixa · { $size } · { $dates } data(s)
   *[other] { $count } faixas · { $size } · { $dates } data(s)
  }
pda-trash-empty = Vazia.
pda-trash-hint = Fora de PIONEER e Contents: os aparelhos e o Rekordbox não listam.
pda-trash-open = Ver e restaurar
pda-trash-hide = Esconder
pda-trash-restore = Trazer de volta
pda-trash-restored = Arquivo de volta ao pendrive.
pda-trash-note = Um arquivo trazido de volta passa a ser seu: o DJPro não o move nem o descarta de novo. Se o lugar de origem estiver ocupado, ele fica na lixeira.
pda-ck-backup = Backup automático antes de gravar
pda-ck-backup-hint = Guarda o que vai ser alterado, sem perguntar. Ficam os 10 mais recentes deste pendrive.
pda-ck-fits = Cabe no pendrive
pda-ck-fits-hint = Usa { $used } dos { $free } livres.
pda-ck-nothing = Nada é apagado
pda-ck-nothing-hint = O que sai vai para .djpro/trash, com a data no caminho.
pda-ck-undo = Dá para desfazer
pda-ck-undo-hint = Depois de aplicar, “Desfazer” restaura o backup e traz de volta o que foi para a lixeira.
pda-ck-gpt = O pendrive usa partição GPT
pda-ck-gpt-hint = Aparelhos Pioneer antigos podem não ler pendrive com GPT. Isto não impede de aplicar, e modelos novos leem normalmente. Se o seu aparelho não enxergar o pendrive, refaça-o em MBR pelo sistema (apaga tudo nele; o DJPro nunca formata sozinho).
pda-ck-external = O pendrive foi alterado fora do DJPro
pda-ck-external-hint = Provavelmente o Rekordbox gravou nele ao tocar. Isto não impede de aplicar: o que o DJPro tem vale e o que o Rekordbox gravou vai para o backup, então dá para desfazer.
pda-rekordbox-note = Não altere a biblioteca do pendrive pelo Rekordbox (playlists, cues, faixas): essas mudanças não voltam para o DJPro e são substituídas na próxima aplicação. Para tocar, tudo bem.
pda-ck-skipped = { $count } faixas ficaram de fora
pda-ck-skipped-hint = Não foi possível ler o áudio delas. As outras seguem normalmente.
pda-compat-title = Aparelhos que você quer atender
pda-compat-hint = A prévia avisa quais faixas não tocam em cada um. É só um aviso: nada é bloqueado nem tirado do pendrive.
pda-compat-all-ok = { $name }: todas as faixas tocam
pda-compat-some = { $name }: { $count ->
    [one] 1 faixa não toca
   *[other] { $count } faixas não tocam
}
pda-compat-show = Ver faixas
pda-compat-hide = Esconder
pda-compat-why-format = formato não suportado
pda-compat-why-rate = taxa de amostragem alta demais
pda-compat-why-depth = mais de 24 bits (inclui WAV de 32 bits)
pda-compat-fs = { $name }: pode não ler pendrive em { $fs }. Para atender este aparelho, formate em FAT32 (o DJPro nunca formata por você).
pda-compat-source-terceiros = limites de manuais e de terceiros, não testados em aparelho
pda-compat-source-estimado = estimado pela família do aparelho
pda-compat-note = Os limites de cada aparelho vêm de manuais e de fontes que divergem entre si e ainda não foram conferidos em aparelho. Trate como pista, não como garantia.
pda-before = Antes de aplicar: feche o pendrive no Rekordbox e não retire o pendrive durante a gravação.
pda-apply = Aplicar no pendrive
pda-applying = Gravando no pendrive, com backup automático…
pda-dont-remove = Não retire o pendrive durante a gravação. Se algo falhar, o DJPro volta ao que estava antes.
pda-failed-items = Estes arquivos precisam de atenção:
pda-back = Voltar
pda-done-title = Tudo gravado em { $name }
pda-done-detail = Levou { $time } · conferido depois de gravar
pda-time-seconds = { $s } s
pda-time-minutes = { $m } min { $s } s
pda-step-backup = Fazendo o backup do que vai ser substituído…
pda-step-trash = Movendo o que saiu para a lixeira do DJPro…
pda-step-flush = Descarregando no pendrive (não retire)…
pda-step-verify = Conferindo o que foi gravado…
pda-step-audio = Cópia dos áudios
pda-step-library = Biblioteca (export.pdb e exportLibrary.db)
pda-step-analysis = Análises (grade, ondas e cues)
pda-step-count = { $done } / { $total }
pda-step-count-size = { $done } / { $total } · { $size }
pda-step-written = ✓ gravada
pda-step-waiting = aguardando
pda-step-none = nada a gravar
pda-eject = Teste em um aparelho de verdade antes de um set importante: o recurso ainda é experimental.
pda-backups = Backups deste pendrive
pda-backups-open = Backups e desfazer
pda-items = { $count } itens
pda-no-backups = Ainda não há backups. Eles aparecem depois da primeira aplicação.
pda-restore = Desfazer
pda-restored = Backup restaurado. O pendrive voltou ao que estava.
pda-excess-title = Passou de 10 backups
pda-excess-text = O DJPro guarda os 10 mais recentes. O mais antigo ({ $stamp } · { $size }) só é apagado se você confirmar.
pda-excess-confirm = Apagar o backup é definitivo: ele não vai para a lixeira.
pda-keep = Manter por enquanto
pda-delete-oldest = Apagar o mais antigo
pda-delete-yes = Apagar definitivamente

erro-pendrive-unsafe-path = Um caminho gerado para o pendrive não é permitido.
erro-pendrive-duplicate-path = Duas faixas caíram no mesmo caminho do pendrive.
erro-pendrive-source-missing = O arquivo de áudio de uma faixa sumiu antes de copiar.
erro-pendrive-conflicts = Já existem arquivos seus com esses nomes no pendrive. O DJPro não sobrescreve arquivos que não são dele.
erro-pendrive-too-large = Há arquivos grandes demais para este sistema de arquivos. Converta-os ou use exFAT.
erro-pendrive-changed = O pendrive mudou entre a prévia e a gravação (por exemplo, foi ligado no Rekordbox). Nada foi gravado: gere a prévia de novo e aplique.
erro-pendrive-bad-stamp = Identificador de backup inválido.
erro-pendrive-backup-exists = Já existe um backup com este identificador.
erro-pendrive-bad-backup = O backup não é deste pendrive ou está ilegível.
erro-pendrive-rolled-back = A gravação falhou e o DJPro voltou o pendrive ao que estava antes.
erro-pendrive-rollback-failed = A gravação falhou e não foi possível voltar tudo. Os backups estão guardados; use Desfazer.
erro-pendrive-trash-bad-item = Este item da lixeira não é válido.
erro-pendrive-trash-missing = O arquivo não está mais na lixeira do pendrive.
erro-pendrive-trash-occupied = Já existe um arquivo no lugar de origem. Nada foi sobrescrito.
erro-pendrive-track-limit = O catálogo tem mais de 10.000 faixas, o limite do Pendrive DJPro. Acima disso o índice dos aparelhos (export.pdb) pode ficar inválido. Exporte uma seleção menor (por exemplo, por playlist) e tente de novo.
erro-pendrive-compose =Não foi possível montar a biblioteca do pendrive.

pda-ck-in-place = { $count } músicas já estão no pendrive e não serão copiadas
pda-ck-in-place-hint = O Rekordbox e os aparelhos vão apontar para a pasta onde elas estão. Nada é duplicado em Contents e a exportação fica bem mais rápida.
pda-ck-limit-depth = { $count ->
    [one] 1 música está em pastas fundas demais e será copiada para Contents
   *[other] { $count } músicas estão em pastas fundas demais e serão copiadas para Contents
}
pda-ck-limit-depth-hint = Os aparelhos não navegam mais de 8 níveis de pasta. A música original continua onde está; o pendrive ganha uma cópia em Contents.
pda-ck-limit-items = { $count ->
    [one] 1 música está numa pasta com itens demais e será copiada para Contents
   *[other] { $count } músicas estão em pastas com itens demais e serão copiadas para Contents
}
pda-ck-limit-items-hint = Os aparelhos listam até 10.000 itens por pasta. A música original continua onde está; o pendrive ganha uma cópia em Contents.
pda-ck-cache = { $count } análises reaproveitadas
pda-ck-cache-hint = Faixas que não mudaram não são analisadas de novo; por isso as próximas prévias são bem mais rápidas.

exp-device_library-where = Aparece em Integrações › Importar pendrive do Rekordbox

dl-warn-title = Ligar a importação de pendrive do Rekordbox?
dl-warn-intro = Este recurso lê um pendrive que o Rekordbox exportou e traz o que ele sabe para a sua biblioteca do DJPro. Ele ainda está em teste. Leia antes de ligar:
dl-warn-does-title = O que ele faz
dl-warn-does = Abre o pendrive somente para leitura e mostra uma prévia. Depois que você confirma, traz para as faixas que já estão na sua biblioteca os campos que estiverem vazios, os hot cues, cues de memória e loops, a grade e as playlists. Tudo fica no histórico e dá para desfazer.
dl-warn-never-title = O que ele nunca faz
dl-warn-never = Gravar, renomear ou apagar qualquer coisa no pendrive do Rekordbox, nem na biblioteca do Rekordbox do computador. Sobrescrever um cue ou uma grade que você já marcou.
dl-warn-risk-title = Riscos que ainda existem
dl-warn-risk = O formato do Rekordbox não é documentado e a leitura ainda não foi conferida com muitos pendrives reais. Faixas que não estão na biblioteca só entram se você marcar a opção de copiá-las. As alterações entram em várias ações do histórico, que você desfaz uma a uma.
dl-warn-ack = Entendi que o recurso é experimental e que o pendrive não é alterado.

di-card-title = Importar pendrive do Rekordbox
di-card-text = Traga cues, grade, metadados e playlists de um pendrive exportado pelo Rekordbox para a sua biblioteca.
di-title = Importar pendrive do Rekordbox
di-intro = Escolha o pendrive que o Rekordbox exportou. O DJPro só lê: nada é gravado nele. Antes de importar, você vê o que vai mudar.
di-off = A importação de pendrive do Rekordbox está desligada. Ligue em Ajustes › Recursos experimentais.
di-connected = Pendrives com biblioteca do Rekordbox
di-none = Nenhum pendrive com biblioteca do Rekordbox foi encontrado. Conecte o pendrive e atualize.
di-formats = Formatos: { $formats }
di-format-pdb = export.pdb
di-format-one = exportLibrary.db
di-pick = Escolha um pendrive à esquerda.
di-read = Ver o que será importado
di-reading = Lendo o pendrive…
di-summary-title = O que a importação traria
di-tracks = { $count ->
    [one] 1 faixa no pendrive
   *[other] { $count } faixas no pendrive
}
di-existing = { $count } já estão na sua biblioteca
di-new = { $count } não estão na biblioteca
di-new-hint = Para trazê-las, marque a opção de copiar as faixas novas ({ $size }). Exemplos: { $samples }
di-copy = Copiar também as { $count } faixas novas para a biblioteca ({ $size })
di-copy-hint = O áudio vai para uma pasta “Rekordbox - nome do pendrive” dentro da sua pasta de músicas, sem sobrescrever nada, e as faixas entram na biblioteca com cues, grade e playlists. O pendrive não é alterado. Dá para desfazer a cópia pelo histórico.
di-copied = { $count } faixas copiadas para a biblioteca
di-no-audio = { $count } sem o arquivo de áudio no pendrive
di-fields = { $fields } campos vazios preenchidos em { $count } faixas
di-cues = { $count } cues novos (hot cues, memória e loops)
di-grids = { $count } grades novas (só em faixas sem grade)
di-playlists = { $count } playlists, em uma pasta nova “Rekordbox: nome do pendrive”
di-warnings = { $count } faixas com aviso na análise (entram mesmo assim, sem o que faltou)
di-overwrite = Trocar também valores diferentes dos que já estão na biblioteca
di-overwrite-hint = Por padrão só os campos vazios são preenchidos. Cues e grade que você já marcou nunca são trocados.
di-never-writes = O pendrive não é alterado em nenhum momento.
di-import = Importar para a biblioteca
di-done-title = Importação concluída
di-done = Tudo foi gravado na biblioteca do DJPro e está no histórico. Você pode desfazer pelo histórico (cada passo é uma ação).
di-back = Voltar
di-again = Ver de novo
di-open-library = Abrir a biblioteca

history-device-import-copy = Faixas do pendrive do Rekordbox copiadas para a biblioteca: { $count }

pda-dont-remove-yet = Não retire o pendrive ainda
pda-dont-remove-yet-hint = Tudo já foi gravado e descarregado, mas o sistema ainda pode estar finalizando. Ejete com segurança e espere o aviso “pode retirar”.
pda-eject-button = Ejetar com segurança
pda-ejecting = Ejetando…
pda-eject-retry = Tentar ejetar de novo
pda-eject-unsupported = Este sistema não permite ejetar por aqui. Ejete o pendrive pelo próprio sistema (ícone de remoção segura ou “Ejetar” no Finder) e só retire quando ele avisar.
pda-eject-failed = O sistema não conseguiu ejetar, provavelmente porque algum programa ainda usa o pendrive. Feche o que estiver aberto nele e tente de novo; não retire antes.
pda-can-remove = Pode retirar o pendrive
pda-can-remove-hint = O sistema confirmou a ejeção: tudo está gravado e nenhum arquivo está em uso.

compat-title = Aparelhos testados
compat-count = { $tested } de { $total }
compat-none = Nenhum aparelho foi testado ainda. O formato foi conferido com exportações reais do Rekordbox, mas não prova que toca no seu CDJ ou XDJ.
compat-some = Só os aparelhos marcados abaixo foram vistos funcionando. Nos outros, o resultado é desconhecido.
compat-result-untested = Não testado
compat-result-ok = Testado: funciona
compat-result-warn = Testado: funciona com ressalva
compat-result-fail = Testado: não funciona
compat-firmware = firmware { $version }
compat-note = O resultado vale só para o firmware indicado. Em outra versão, trate como não testado.
