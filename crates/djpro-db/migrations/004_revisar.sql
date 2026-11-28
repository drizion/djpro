-- "Marcar para remover" do Garimpo (spec §12.3): não apaga nada, só põe a faixa na lista
-- "Para revisar/remover", tratada depois. Não é metadado do arquivo: não deixa a faixa pendente.
ALTER TABLE track ADD COLUMN review INTEGER NOT NULL DEFAULT 0;
