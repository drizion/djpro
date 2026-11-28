-- O hash do arquivo e a assinatura acústica têm ciclos de vida diferentes: o primeiro só
-- depende dos bytes, a segunda da versão do algoritmo. Cada um guarda a própria data.
ALTER TABLE track_signature ADD COLUMN file_hash_at INTEGER;
UPDATE track_signature SET file_hash_at = computed_at WHERE file_hash IS NOT NULL;
