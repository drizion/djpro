## Fila de processos: tudo o que roda em segundo plano (escaneamento, análises, exportação…).
## Convenção de chaves: queue-<elemento>[-<variação>], em kebab-case.

queue-title = Fila de processos
queue-nav = Fila
queue-nav-queued = { $count ->
    [one] 1 esperando na fila
   *[other] { $count } esperando na fila
}
queue-nav-running = { $count ->
    [one] Fila: 1 processo em andamento
   *[other] Fila: { $count } processos em andamento
}
queue-subtitle = Acompanhe aqui tudo o que o DJPro está processando, de qualquer tela.

queue-section-running = Em andamento
queue-section-queued = Na fila
queue-queued-hint = As análises pesadas rodam uma de cada vez. Estas começam sozinhas, na ordem, quando a anterior terminar.
queue-position = { $position }º da fila
queue-status-queued = Esperando a vez
queue-section-finished = Recentes
queue-empty-title = Nada em processamento
queue-empty-hint = Quando você analisar BPM, exportar, converter ou aplicar no pendrive, o andamento aparece aqui.
queue-running-none = Nada em andamento agora.
queue-clear = Limpar concluídos
queue-dismiss = Dispensar
queue-open = Abrir tela
queue-cancel = Cancelar
queue-canceling = Cancelando…
queue-count = { $done } de { $total }
queue-count-open = { $done } feitas
queue-took = em { $time }
queue-elapsed = há { $time }

queue-status-done = Concluído
queue-status-canceled = Cancelado
queue-status-failed = Falhou
queue-failures = { $count ->
    [one] 1 item falhou
   *[other] { $count } itens falharam
}

## Nomes dos trabalhos
queue-job-scan = Escaneamento da biblioteca
queue-job-bpm = Análise de BPM e grade
queue-job-key = Análise de tom
queue-job-energy = Análise de energia e loudness
queue-job-signature = Assinatura de áudio (duplicatas e parecidas)
queue-job-duplicates = Duplicatas: aplicar todas
queue-job-convert = Conversão para MP3 320
queue-job-export = Exportação de faixas
queue-job-tags = Gravação de tags nos arquivos
queue-job-artwork = Leitura das capas
queue-job-pendrive-plan = Prévia do pendrive
queue-job-pendrive-apply = Aplicação no pendrive

## Resultado de cada trabalho
queue-done-scan = { $found } arquivos de áudio encontrados, { $changed } novos ou alterados
queue-done-bpm = BPM sugerido para { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
queue-done-key = Tom detectado em { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
queue-done-energy = Energia e loudness medidos em { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
queue-done-signature = Assinatura de áudio calculada para { $count ->
    [one] 1 faixa
   *[other] { $count } faixas
}
queue-done-duplicates = { $count ->
    [one] 1 cópia na lixeira
   *[other] { $count } cópias na lixeira
} em { $groups ->
    [one] 1 grupo
   *[other] { $groups } grupos
}
queue-done-duplicates-convert = { $converted ->
    [one] 1 MP3 320 criado
   *[other] { $converted } MP3 320 criados
}, { $count ->
    [one] 1 arquivo na lixeira
   *[other] { $count } arquivos na lixeira
}
queue-done-convert = { $count ->
    [one] 1 faixa convertida
   *[other] { $count } faixas convertidas
}
queue-done-export = { $copied ->
    [one] 1 faixa copiada
   *[other] { $copied } faixas copiadas
}, { $unchanged } já estavam em dia
queue-done-tags = Tags gravadas em { $count ->
    [one] 1 arquivo
   *[other] { $count } arquivos
}
queue-done-artwork = { $found } capas encontradas em { $checked } faixas verificadas
queue-done-pendrive-plan = Prévia pronta: { $added } novas, { $replaced } trocadas, { $trash } para a lixeira
queue-done-pendrive-apply = Pendrive atualizado: { $added } novas, { $replaced } trocadas, { $trashed } na lixeira
