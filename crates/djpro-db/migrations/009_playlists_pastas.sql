-- Playlists manuais (spec §10): uma linha de `playlist` sem `smart_query` é manual.
-- `is_folder = 1` marca uma pasta de playlists (só agrupa outras; não tem faixas).
ALTER TABLE playlist ADD COLUMN is_folder INTEGER NOT NULL DEFAULT 0;
