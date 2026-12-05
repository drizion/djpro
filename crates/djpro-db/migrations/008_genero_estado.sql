-- Confirmação do gênero (spec §11.2): só o gênero que o DJ confirmou ensina o módulo de gênero.
--
-- `genre_state`:
--   confirmed  o DJ escolheu o gênero ou disse "está certo";
--   file       veio da tag do arquivo (ou de importação) e ninguém confirmou;
--   unreviewed sugestão aceita em lote, sem o DJ ouvir a faixa;
--   doubtful   o DJ marcou "errado" ou "amplo demais" e ainda não corrigiu.
-- Só `confirmed` treina. Sem gênero, o valor não significa nada (fica `file`).
ALTER TABLE track ADD COLUMN genre_state TEXT NOT NULL DEFAULT 'file'
    CHECK (genre_state IN ('confirmed', 'file', 'unreviewed', 'doubtful'));

-- Evidência negativa: o gênero que o DJ trocou por outro numa faixa ("não é este").
-- Vale enquanto a ação do histórico não for desfeita; o módulo nunca sugere o par de volta.
CREATE TABLE genre_reject (
    id          INTEGER PRIMARY KEY,
    track_id    INTEGER NOT NULL REFERENCES track(id) ON DELETE CASCADE,
    genre_name  TEXT NOT NULL COLLATE NOCASE,
    action_id   INTEGER NOT NULL REFERENCES history_action(id) ON DELETE CASCADE
);
CREATE INDEX genre_reject_track ON genre_reject(track_id);

-- Faixas que já existem: vale como confirmado o que a última edição ativa do DJ pôs (edição
-- feita por ele na biblioteca ou no Garimpo). Sugestão aceita fica "sem revisão"; o resto
-- (tags dos arquivos, importações, mesclagem de gêneros) continua `file`.
UPDATE track SET genre_state = 'confirmed'
WHERE genre_id IS NOT NULL AND (
    SELECT h.origin FROM change_log c JOIN history_action h ON h.id = c.action_id
    WHERE c.entity = 'track' AND c.entity_id = track.id AND c.field = 'genre'
      AND h.kind = 'metadata' AND h.undone_at IS NULL
    ORDER BY c.id DESC LIMIT 1
) IN ('user', 'garimpo');

UPDATE track SET genre_state = 'unreviewed'
WHERE genre_id IS NOT NULL AND genre_state = 'file' AND (
    SELECT h.origin FROM change_log c JOIN history_action h ON h.id = c.action_id
    WHERE c.entity = 'track' AND c.entity_id = track.id AND c.field = 'genre'
      AND h.kind = 'metadata' AND h.undone_at IS NULL
    ORDER BY c.id DESC LIMIT 1
) LIKE 'module:%';
