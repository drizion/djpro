//! Estrutura da música (`PSSI`, as "frases" do CDJ-3000/3000X): o formato da seção.
//!
//! Layout da seção (big-endian), como o Rekordbox 6 e 7 a gravam:
//!
//! ```text
//! "PSSI" | len_header u32 (=32) | len_seção u32
//! len_entrada u32 (=24) | n_entradas u16
//! ── a partir daqui o Rekordbox "embaralha" os bytes (veja `mask`) ──
//! mood u16 | 6 bytes | fim_batida u16 | 2 bytes | banco u8 | 1 byte      (14 bytes)
//! n_entradas × entrada de 24 bytes
//! ```
//!
//! Entrada: `índice u16 | batida u16 | tipo u16 | 0 | k1 | 0 | k2 | 0 | b | batida2 u16 |
//! batida3 u16 | batida4 u16 | 0 | k3 | 0 | fill | batida_fill u16`.
//!
//! **Estado de validação:** o layout vem da documentação pública do formato (não há exemplo real de
//! `PSSI` no repositório) e só foi conferido por ida e volta (gravar e ler). Não foi validado em
//! aparelho: por isso a gravação é opcional e nasce desligada (spec §14.2.8, "Frases").
//!
//! Só o humor **alto** (`mood` 1) é gerado: é o que tem os tipos mais simples e conhecidos
//! (Intro, Up, Down, Chorus, Outro). Números de batida são 1-based, sobre a grade (`PQTZ`).

use crate::anlz::{AnlzError, Section};

/// Humor do arranjo, que muda o significado de `kind` nas entradas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    High = 1,
    Mid = 2,
    Low = 3,
}

/// Tipo de uma frase no humor alto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HighKind {
    Intro,
    Up,
    Down,
    Chorus,
    Outro,
}

impl HighKind {
    /// Valor gravado em `kind`.
    #[must_use]
    pub fn code(self) -> u16 {
        match self {
            Self::Intro => 1,
            Self::Up => 2,
            Self::Down => 3,
            Self::Chorus => 5,
            Self::Outro => 6,
        }
    }
}

/// Uma frase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PhraseEntry {
    /// De 1 em diante.
    pub index: u16,
    /// Batida (1-based, na grade) em que a frase começa; vai até a batida da próxima.
    pub beat: u16,
    pub kind: u16,
    pub k1: u8,
    pub k2: u8,
    pub k3: u8,
    /// Só em "Up 3": se 1, há as batidas extras `beat3` e `beat4`.
    pub b: u8,
    pub beat2: u16,
    pub beat3: u16,
    pub beat4: u16,
    /// Diferente de zero se há batidas de transição (fill) depois da frase.
    pub fill: u8,
    pub beat_fill: u16,
}

impl PhraseEntry {
    /// Frase de humor alto sem variantes extras (`Up 1`, `Chorus 1`…).
    #[must_use]
    pub fn high(index: u16, beat: u16, kind: HighKind) -> Self {
        // Variante "1" de cada tipo, pelas regras da documentação: Intro 1 = k1 1, Chorus 1 = k1 0,
        // Outro 1 = k1 1, Up 1 = k2 0 e k3 0.
        let k1 = u8::from(matches!(kind, HighKind::Intro | HighKind::Outro));
        Self {
            index,
            beat,
            kind: kind.code(),
            k1,
            ..Self::default()
        }
    }
}

/// A estrutura de uma faixa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SongStructure {
    pub mood: Mood,
    /// Batida (1-based) em que a última frase termina.
    pub end_beat: u16,
    /// Estilo de luz do usuário (0 = padrão).
    pub bank: u8,
    pub entries: Vec<PhraseEntry>,
}

const HEADER_EXTRA: usize = 20;
const ENTRY: usize = 24;
const _: () = assert!(ENTRY == 24);
/// Padrão do embaralhamento (soma-se `n_entradas` a cada byte).
const MASK: [u8; 19] = [
    0xCB, 0xE1, 0xEE, 0xFA, 0xE5, 0xEE, 0xAD, 0xEE, 0xE9, 0xD2, 0xE9, 0xEB, 0xE1, 0xE9, 0xF3, 0xE8,
    0xE9, 0xF4, 0xE1,
];

/// Aplica (ou desfaz: é um XOR) o embaralhamento sobre `body`, que começa no `mood`.
fn mask(body: &mut [u8], n_entries: u16) {
    let add = n_entries.to_be_bytes()[1];
    for (i, b) in body.iter_mut().enumerate() {
        *b ^= MASK[i % MASK.len()].wrapping_add(add);
    }
}

impl SongStructure {
    /// Monta a seção. `masked` embaralha como o Rekordbox faz.
    #[must_use]
    pub fn to_section(&self, masked: bool) -> Section {
        let n = u16::try_from(self.entries.len()).unwrap_or(u16::MAX);
        let mut body = Vec::with_capacity(14 + self.entries.len() * ENTRY);
        body.extend_from_slice(&(self.mood as u16).to_be_bytes());
        body.extend_from_slice(&[0; 6]);
        body.extend_from_slice(&self.end_beat.to_be_bytes());
        body.extend_from_slice(&[0; 2]);
        body.push(self.bank);
        body.push(0);
        for e in self.entries.iter().take(usize::from(n)) {
            body.extend_from_slice(&e.index.to_be_bytes());
            body.extend_from_slice(&e.beat.to_be_bytes());
            body.extend_from_slice(&e.kind.to_be_bytes());
            body.extend_from_slice(&[0, e.k1, 0, e.k2, 0, e.b]);
            body.extend_from_slice(&e.beat2.to_be_bytes());
            body.extend_from_slice(&e.beat3.to_be_bytes());
            body.extend_from_slice(&e.beat4.to_be_bytes());
            body.extend_from_slice(&[0, e.k3, 0, e.fill]);
            body.extend_from_slice(&e.beat_fill.to_be_bytes());
        }
        if masked {
            mask(&mut body, n);
        }
        let mut header_extra = Vec::with_capacity(HEADER_EXTRA);
        header_extra.extend_from_slice(&24u32.to_be_bytes());
        header_extra.extend_from_slice(&n.to_be_bytes());
        header_extra.extend_from_slice(&body[..14]);
        Section {
            fourcc: *b"PSSI",
            header_extra,
            payload: body.split_off(14),
        }
    }

    /// Lê uma seção `PSSI`, embaralhada ou não (o `mood` só vale 1 a 3 quando está em claro).
    pub fn from_section(section: &Section) -> Result<Self, AnlzError> {
        let bad = || AnlzError::BadSection {
            fourcc: section.name(),
        };
        let h = &section.header_extra;
        if &section.fourcc != b"PSSI" || h.len() != HEADER_EXTRA {
            return Err(bad());
        }
        let n = u16::from_be_bytes([h[4], h[5]]);
        if u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as usize != ENTRY
            || section.payload.len() != usize::from(n) * ENTRY
        {
            return Err(bad());
        }
        let mut body: Vec<u8> = h[6..].iter().chain(&section.payload).copied().collect();
        if !matches!(u16::from_be_bytes([body[0], body[1]]), 1..=3) {
            mask(&mut body, n);
        }
        let mood = match u16::from_be_bytes([body[0], body[1]]) {
            1 => Mood::High,
            2 => Mood::Mid,
            3 => Mood::Low,
            _ => return Err(bad()),
        };
        let u16_at = |b: &[u8], i: usize| u16::from_be_bytes([b[i], b[i + 1]]);
        let entries = body[14..]
            .as_chunks::<ENTRY>()
            .0
            .iter()
            .map(|e| PhraseEntry {
                index: u16_at(e, 0),
                beat: u16_at(e, 2),
                kind: u16_at(e, 4),
                k1: e[7],
                k2: e[9],
                b: e[11],
                beat2: u16_at(e, 12),
                beat3: u16_at(e, 14),
                beat4: u16_at(e, 16),
                k3: e[19],
                fill: e[21],
                beat_fill: u16_at(e, 22),
            })
            .collect();
        Ok(Self {
            mood,
            end_beat: u16_at(&body, 8),
            bank: body[12],
            entries,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn exemplo() -> SongStructure {
        SongStructure {
            mood: Mood::High,
            end_beat: 129,
            bank: 0,
            entries: vec![
                PhraseEntry::high(1, 1, HighKind::Intro),
                PhraseEntry::high(2, 33, HighKind::Up),
                PhraseEntry::high(3, 65, HighKind::Chorus),
                PhraseEntry::high(4, 97, HighKind::Outro),
            ],
        }
    }

    #[test]
    fn ida_e_volta_com_e_sem_embaralhar() {
        for masked in [true, false] {
            let s = exemplo().to_section(masked);
            assert_eq!(s.header_extra.len(), 20);
            assert_eq!(s.payload.len(), 4 * 24);
            assert_eq!(SongStructure::from_section(&s).unwrap(), exemplo());
        }
    }

    #[test]
    fn embaralhado_difere_do_claro_e_tamanho_igual() {
        let a = exemplo().to_section(true);
        let b = exemplo().to_section(false);
        assert_ne!(a.payload, b.payload);
        assert_eq!(a.payload.len(), b.payload.len());
        // O `len_entrada` e o número de entradas ficam sempre em claro.
        assert_eq!(a.header_extra[..6], b.header_extra[..6]);
    }

    #[test]
    fn cabecalho_da_secao_mede_32_bytes() {
        let s = exemplo().to_section(false);
        assert_eq!(12 + s.header_extra.len(), 32);
    }

    #[test]
    fn recusa_secao_com_tamanho_errado() {
        let mut s = exemplo().to_section(false);
        s.payload.pop();
        assert!(SongStructure::from_section(&s).is_err());
    }
}
