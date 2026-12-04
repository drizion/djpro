-- Perfis de exportação (spec §9.4): configurações nomeadas ("Pendrive XDJ", "Backup HD")
-- guardadas na área de trabalho. `config` é o JSON da configuração da tela de Exportação
-- (pastas e nome do arquivo); `destination` é a última pasta de destino usada (pode ser vazia).
CREATE TABLE export_profile (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL,
    config      TEXT NOT NULL,
    destination TEXT NOT NULL DEFAULT ''
);
