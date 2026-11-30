-- Pasta tirada do fluxo de trabalho: as faixas e as análises continuam no banco (se a pasta
-- voltar, tudo reaparece), mas nenhuma tela ou job as considera enquanto `excluded = 1`.
ALTER TABLE source ADD COLUMN excluded INTEGER NOT NULL DEFAULT 0;
