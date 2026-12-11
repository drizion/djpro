## Pacote portátil (.djpropack, spec §7.10): levar a biblioteca para outro computador.

pkg-title = Pacote portátil para trocar de computador
pkg-explain = Um único arquivo com a biblioteca já analisada: BPM, tom, cues, grade, notas, playlists e a configuração. Abra-o no computador novo e a biblioteca aparece sem reanalisar.
pkg-export = Criar pacote
pkg-variant-light = Só as análises (leve)
pkg-variant-light-hint = Não leva as músicas: elas precisam estar no computador novo. O arquivo fica pequeno.
pkg-variant-full = Análises e músicas (completo)
pkg-variant-full-hint = Leva também todas as músicas de todas as pastas do projeto (HD, SSD, pendrive). O arquivo fica do tamanho da sua coleção.
pkg-estimate-full = Tamanho estimado: { $size }, com { $tracks } faixas.
pkg-estimate-light = Cerca de { $tracks } faixas, sem as músicas.
pkg-fat32 = Passa de 4 GB: o pacote não cabe num pendrive FAT32. Grave num disco exFAT ou NTFS, ou use a variante leve.
pkg-nosig-light = { $count } faixas ainda não têm assinatura e ficarão de fora do pacote leve. Deixe o app calcular as assinaturas e crie o pacote de novo.
pkg-nosig-full = { $count } faixas ainda não têm assinatura: vão com a música e serão reconhecidas pelo arquivo.
pkg-export-button = Escolher onde salvar…
pkg-exported-full = Pacote criado. As músicas ESTÃO incluídas: { $files ->
    [one] 1 arquivo
   *[other] { $files } arquivos
} ({ $size }).
pkg-exported-light = Pacote criado. As músicas NÃO estão incluídas: só as análises de { $tracks } faixas.
pkg-unreadable = { $count } músicas não puderam ser lidas e ficaram fora do pacote.
pkg-import = Abrir um pacote
pkg-import-hint = Mostra o que há no pacote antes de copiar qualquer coisa.
pkg-import-choose = Escolher pacote…
pkg-summary = Pacote de “{ $name }”: { $tracks } faixas e { $playlists } playlists.
pkg-has-music = As músicas ESTÃO incluídas: { $files ->
    [one] 1 arquivo
   *[other] { $files } arquivos
} ({ $size }).
pkg-no-music = As músicas NÃO estão incluídas. Escolha a pasta onde elas estão neste computador; as faixas são reconhecidas pela assinatura do áudio.
pkg-folder-full = Pasta onde copiar as músicas
pkg-folder-light = Pasta onde as músicas já estão
pkg-folder-choose = Escolher pasta…
pkg-overwrite = Trocar também valores diferentes (padrão: só preencher o que está vazio)
pkg-run = Importar
pkg-running-extract = Copiando as músicas…
pkg-running-audio = Gravando as músicas no pacote…
pkg-running = Trabalhando…
pkg-cancel = Parar
pkg-imported = Importação concluída.
pkg-imported-music = { $written } músicas copiadas, { $reused } já estavam lá, { $renamed } com nome trocado para não sobrescrever outro arquivo.
pkg-imported-changes = { $fields } campos, { $cues } cues e { $grids } grades trazidos. { $playlists } playlists criadas.
pkg-missing = { $count } faixas do pacote não estão nesta biblioteca. O projeto abre assim mesmo; use Reconectar pastas para procurá-las pelo áudio sem copiar de novo.
pkg-signature-missing = { $count } faixas daqui ainda não têm assinatura. Deixe o app analisar o áudio e importe o pacote de novo: nada será duplicado.
pkg-undo = Dá para desfazer com Ctrl+Z.
mf-no-music = Atenção: o manifesto leva só as análises, sem as músicas. Para levar também as músicas, use o pacote portátil acima.
