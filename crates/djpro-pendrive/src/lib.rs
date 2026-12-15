//! Formatos de biblioteca dos equipamentos Pioneer, para o **Pendrive DJPro** (spec §14.2.8,
//! experimental).
//!
//! Este crate só entende **bytes**: lê e monta os arquivos, sem abrir pendrive nenhum. Decidir
//! *qual* pendrive pode ser aberto (só o marcado como Pendrive DJPro) é regra de quem chama,
//! nunca deste crate.
//!
//! - [`anlz`]: arquivos de análise (`ANLZ0000.DAT/.EXT/.2EX`): moldura genérica que preserva
//!   tudo que não conhece, lendo e remontando byte a byte.
//! - [`onelibrary`]: `exportLibrary.db` (`SQLCipher`), o banco dos aparelhos novos.
//! - [`pdb`]: `export.pdb` (`DeviceSQL`), o banco que CDJ/XDJ antigos leem.
//! - [`compose`]: junta tudo na lista de arquivos e cópias de áudio de um pendrive.
//! - [`import_preview`]: casa as faixas lidas com a biblioteca do DJPro (já tem / nova).
//! - [`reader`]: lê uma biblioteca pronta (banco + análises), só com bytes.
//! - [`phrases`] e [`structure`]: frases (`PSSI`) do CDJ-3000/3000X: formato e detector.
//! - [`settings`]: arquivos `MYSETTING`/`DEVSETTING` do aparelho, conferidos e copiados sem alterar.
//! - [`validate`]: validador estrito de pendrive (lê como um aparelho leria; issue #105).
//! - [`tempo_map`] e [`vbr`]: grade de andamento variável e tabela de busca `PVBR` (hipótese).
//! - [`analysis_path`]: em que pasta do pendrive o player procura o ANLZ de um áudio.
//!
//! Os formatos não têm documentação oficial. O que sabemos vem de engenharia reversa da
//! comunidade (Deep Symmetry `crate-digger`, pyrekordbox, rbxport) e de conferência contra
//! uma exportação real do Rekordbox 7.2; cada módulo diz o que foi conferido.

pub mod analysis;
pub mod analysis_path;
pub mod anlz;
pub mod compose;
pub mod cues;
pub mod import_preview;
pub mod model;
pub mod mp3;
pub mod onelibrary;
pub mod pdb;
pub mod phrases;
pub mod playlists;
pub mod props;
pub mod reader;
pub mod settings;
pub mod structure;
pub mod tempo_map;
pub mod validate;
pub mod vbr;
pub mod waveform;
