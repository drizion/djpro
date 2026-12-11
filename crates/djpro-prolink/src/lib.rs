//! Pro DJ Link, fase 1 (`docs/PRO_DJ_LINK.md`): **só escuta** a rede dos players e registra o que
//! tocou.
//!
//! Regras que este crate não quebra:
//!
//! - **somente leitura**: nenhum pacote é enviado. Não existe função de envio aqui; os soquetes
//!   só recebem (`recv`). O DJPro não se anuncia na rede nem ocupa número de player;
//! - os pacotes vêm de fora, então o [`packet`] nunca entra em pânico: pacote curto, truncado ou
//!   desconhecido vira `None`;
//! - o layout dos pacotes segue a documentação pública do protocolo e **não foi validado em
//!   aparelho** (teste em CDJ/XDJ previsto para 2026-12-14). Por isso cada campo lido fica em uma
//!   constante nomeada em [`packet`].

#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod link;
pub mod listener;
pub mod live;
pub mod packet;
pub mod recorder;

pub use link::{Resolved, SetEntry, build_set, library_ids};
pub use live::{Deck, LiveState, TrackRef};
pub use packet::{Announce, Packet, PlayState, Status, parse};
pub use recorder::{PlayedTrack, SetRecorder, parse_jsonl};
