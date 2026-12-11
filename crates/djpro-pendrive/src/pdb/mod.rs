//! `export.pdb`: o banco **`DeviceSQL`** que CDJ/XDJ antigos leem (`PIONEER/rekordbox/export.pdb`).
//!
//! O arquivo é uma sequência de páginas de tamanho fixo (4096 bytes nos exports reais):
//!
//! ```text
//! página 0 : cabeçalho do arquivo, com a lista de tabelas (tipo, candidata, primeira, última)
//! página N : "página de índice" da tabela (flag 0x40) ou "página de dados" (flag 0x24)
//! ```
//!
//! Numa página de dados as linhas ficam num monte que cresce a partir do byte `0x28`, e o índice
//! delas cresce de trás para a frente a partir do fim da página, em grupos de 16 (36 bytes cada:
//! 16 posições, máscara de presença, máscara repetida). Linha apagada deixa a posição no índice
//! com o bit de presença zerado — ler sem olhar o bit devolve lixo.
//!
//! Este módulo tem três camadas:
//!
//! - [`strings`]: o texto `DeviceSQL` (ASCII curto com tamanho "dobrado", ASCII longo, UTF-16);
//! - [`file`]: ler o arquivo em tabelas de linhas cruas e remontá-lo ([`file::FileBuilder`]);
//! - [`library`]: montar o arquivo todo a partir de uma biblioteca (e lê-lo de volta);
//! - [`ext`]: o `exportExt.pdb` (My Tags), só quando há My Tags;
//! - [`reference`]: linhas fixas (colunas, categorias, ordenações) que todo export traz;
//! - [`rows`]: o que cada tabela guarda (faixa, artista, álbum, playlist…).
//!
//! # Evidência
//!
//! Os layouts vêm da especificação Kaitai da comunidade (`rekordbox_pdb.ksy`), de `rbxport` e de
//! `rekordcrate`, e foram conferidos aqui contra o `export.pdb` de um pendrive real exportado
//! pelo Rekordbox 7.2. Nenhum aparelho físico validou o que o DJPro grava: o que se sabe vem de
//! um emulador (CDJ-3000, firmware 3.20) usado pelo `rbxport`. Quando houver pendrive de teste e
//! aparelho, a conferência de verdade é tocar.

pub mod ext;
pub mod file;
pub mod library;
pub mod reference;
pub mod rows;
pub mod strings;

/// Erros ao ler um `export.pdb`.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PdbError {
    #[error("arquivo pequeno demais para ser um banco `DeviceSQL`")]
    TooSmall,
    #[error("tamanho de página implausível: {0}")]
    BadPageSize(u32),
    #[error("a página {0} está além do fim do arquivo")]
    PageOutOfRange(u32),
    #[error("a cadeia de páginas da tabela {0} não termina (ciclo ou ponteiro quebrado)")]
    BrokenChain(u32),
    #[error("linha inválida na tabela {table}: {motivo}")]
    BadRow { table: u32, motivo: &'static str },
}
