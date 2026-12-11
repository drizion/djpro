## Tela inicial e assistente de primeira execução (spec §6).

home-new-workspace = Nova área de trabalho
home-new-workspace-hint = Escolha uma pasta e comece a organizar
home-open-workspace = Abrir área existente
home-open-workspace-hint = Arquivo .djpro com suas configurações
home-recent = Recentes
home-recent-empty = Nenhuma área de trabalho recente
home-drop-hint = Arraste um arquivo .djpro ou uma pasta de músicas para cá
home-tracks = { $count ->
    [one] { $count } faixa
   *[other] { $count } faixas
}

wizard-step-workspace = Área
wizard-step-folder = Pasta
wizard-step-scan = Escanear
wizard-step-next = Próximos passos

## Passo 2 — pasta de músicas
folder-title = Onde estão suas músicas?
folder-subtitle = Subpastas também serão escaneadas
folder-drop = Arraste uma pasta aqui
folder-choose = Escolher pasta…
folder-selected = Pastas selecionadas
folder-add-another = + Adicionar outra pasta
folder-counting = contando…
folder-audio-files = { $count ->
    [one] ≈ { $count } arquivo de áudio
   *[other] ≈ { $count } arquivos de áudio
}
folder-subfolders = Subpastas
folder-remove = Remover pasta
devices-title = De onde vêm as suas músicas
devices-explain = O projeto guarda onde cada música está, não a música. Estes são os dispositivos de que ele depende:
devices-removable = Removível
devices-fixed = Fixo
devices-folders = { $count ->
    [one] { $count } pasta
   *[other] { $count } pastas
}
devices-warn = { $count ->
    [one] Um dispositivo removível faz parte do projeto. Sem ele ligado, as faixas dele aparecem como ausentes (nada se perde: ao reconectar, tudo volta).
   *[other] { $count } dispositivos removíveis fazem parte do projeto. Sem eles ligados, as faixas deles aparecem como ausentes (nada se perde: ao reconectar, tudo volta).
}
devices-tip = Para levar o projeto a outro computador, junte as músicas num disco só ou mantenha o dispositivo junto. Se as músicas já foram copiadas, o DJPro religa tudo pelo conteúdo, sem copiar de novo (Biblioteca › Ausentes › Reconectar).
folder-scan = { $count ->
    [one] Escanear 1 pasta
   *[other] Escanear { $count } pastas
}

## Passo 3 — escaneando
scan-title = Escaneando sua biblioteca
scan-stage-discover = Procurando arquivos de áudio
scan-stage-read = Lendo tags e propriedades
scan-stage-done = Concluído
scan-found = { $count ->
    [one] { $count } arquivo encontrado
   *[other] { $count } arquivos encontrados
}
scan-progress = { $done } de { $total }
scan-cancel = Parar escaneamento
scan-canceled = Escaneamento interrompido. O que já foi lido está salvo.
scan-unreachable = Pasta inacessível: { $path }
scan-relocated = { $count ->
    [one] 1 arquivo foi movido de pasta e foi religado sozinho, sem perder nota, cues nem histórico.
   *[other] { $count } arquivos foram movidos de pasta e foram religados sozinhos, sem perder nota, cues nem histórico.
}

## Passo 4 — resultado
result-songs-found = { $count ->
    [one] música encontrada
   *[other] músicas encontradas
}
result-title = O que deseja fazer?
result-missing-artist = { $count } sem artista
result-missing-genre = { $count } sem gênero
result-missing-bpm = { $count } sem BPM
result-duplicates = { $count } possíveis duplicatas
result-unreadable = { $count } ilegíveis
result-convert = Converter
result-convert-hint = { $count } WAV → MP3 320 kbps compatível com XDJ
result-analyze = Analisar BPM
result-analyze-hint = { $count ->
    [one] { $count } faixa sem BPM
   *[other] { $count } faixas sem BPM
}
result-classify = Classificar
result-classify-hint = Ouça e dê nota e gênero no modo Garimpo
result-go-library = Ir para a biblioteca
result-convert-button = { $count ->
    [one] Converter 1 faixa
   *[other] Converter { $count } faixas
}
home-recent-forget = Tirar da lista (não apaga o arquivo)
