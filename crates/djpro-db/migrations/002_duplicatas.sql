-- Grupos de duplicatas que o usuário mandou ignorar (spec §7.5). A chave é o nível mais os
-- ids das faixas do grupo, então o grupo volta a aparecer se ganhar um membro novo.
CREATE TABLE duplicate_ignored (
    group_key  TEXT PRIMARY KEY,
    at         INTEGER NOT NULL
);
