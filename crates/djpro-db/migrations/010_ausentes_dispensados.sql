-- Faixas ausentes que o usuário dispensou da lista "Ausentes" (spec §7.8). A faixa continua
-- `missing` (some de todas as telas); só deixa de ser cobrada. Dispensar se desfaz com Ctrl+Z.
CREATE TABLE missing_dismissed (
    track_id INTEGER PRIMARY KEY REFERENCES track(id) ON DELETE CASCADE,
    at       INTEGER NOT NULL
);
