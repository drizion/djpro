//! `exportLibrary.db` (`OneLibrary`): o banco `SQLCipher` que os aparelhos novos (Opus Quad, Omnis
//! Duo, XDJ-AZ…) leem do pendrive, no lugar do `export.pdb`.
//!
//! - [`db`]: esquema, tabelas e a montagem/leitura da biblioteca;
//! - [`inspect`]: retrato estrutural e comparação com um banco do Rekordbox;
//! - [`key`]: a senha, igual em todo pendrive;
//! - [`sqlcipher`]: cifrar e decifrar a imagem do banco, em memória.

pub mod db;
pub mod inspect;
pub mod key;
pub mod sqlcipher;
