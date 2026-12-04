-- Capa (spec §10.5). As imagens ficam no cache (`artwork/<hash>.<ext>` e a miniatura
-- `artwork/<hash>.thumb.jpg`); a tabela `artwork` (migração 001) guarda hash e dimensões.
--
-- `artwork_checked`: a capa embutida no arquivo já foi lida para o cache (0 = falta ler;
--   volta a 0 quando o escaneamento vê o arquivo mudar).
-- `artwork_edited`: a capa foi trocada/removida no DJPro e ainda não foi gravada no arquivo.
--   Sem isso, gravar as tags não mexe nas imagens do arquivo.
ALTER TABLE track ADD COLUMN artwork_checked INTEGER NOT NULL DEFAULT 0;
ALTER TABLE track ADD COLUMN artwork_edited INTEGER NOT NULL DEFAULT 0;
