//! Listas de cues dos arquivos de análise: `PCOB` (formato antigo, no `.DAT` e no `.EXT`) e
//! `PCO2` (estendido, no `.EXT`: cor e comentário por cue).
//!
//! Cada arquivo tem **duas listas de cada tipo**: uma de cues de memória (tipo 0) e outra de
//! hot cues (tipo 1), mesmo vazias. Os layouts estão documentados pelo rbxport e pelo
//! pyrekordbox; aqui valem para o Rekordbox 7.2 e foram conferidos remontando as listas de uma
//! exportação real (veja `tests/exportacao_real.rs`).
//!
//! O número do hot cue vai de 1 (A) a 16 (P); 0 é cue de memória. Esse número **não é** o
//! `Kind` do `master.db`: lá o 4 é pulado (veja `RbCue::slot` no leitor).

use crate::anlz::{AnlzError, Section};

/// Que lista é: de memória ou de hot cues.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    Memory,
    Hot,
}

impl ListKind {
    fn code(self) -> u32 {
        match self {
            Self::Memory => 0,
            Self::Hot => 1,
        }
    }

    fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Memory),
            1 => Some(Self::Hot),
            _ => None,
        }
    }
}

/// Um cue. Reúne o que as duas versões do registro guardam; a antiga não tem cor nem comentário.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Cue {
    /// 0 = cue de memória; 1 a 16 = hot cue A a P.
    pub slot: u8,
    /// Posição, em milissegundos.
    pub start_ms: u32,
    /// Fim do loop, em milissegundos (`None` se for um cue simples).
    pub end_ms: Option<u32>,
    /// Campos do registro antigo sem significado confirmado, guardados para remontar igual.
    pub legacy: LegacyFields,
    /// Código de cor da paleta e RGB gravados depois do comentário (só no registro estendido;
    /// 2 de 249 registros reais não os têm).
    pub color: Option<(u8, [u8; 3])>,
    /// Identificador de cor dos cues de memória (só no registro estendido).
    pub memory_color: u8,
    /// Tamanho do loop em batidas, numerador e denominador (só no registro estendido).
    pub beat_loop: (u16, u16),
    /// Nome dado pelo DJ (só no registro estendido).
    pub comment: String,
    /// Bytes de significado desconhecido do registro estendido, guardados para remontar igual:
    /// os seis em `0x1e..0x24` e tudo que vem depois da cor. Num banco real, 11 de 249
    /// registros têm 40 bytes extras no fim (alguns diferentes de zero) e 1 tem `0x0252` em
    /// `0x1e`. Cues novos deixam tudo zerado/vazio, como a maioria dos registros do Rekordbox.
    pub unknown: ExtendedUnknown,
}

/// Campos do registro `PCPT` (antigo) que não entendemos por completo. Num banco real, hot cues
/// comuns têm `status = 0` e `flags = 0x0001_0000`; os poucos cues fora do padrão (loop de
/// hot cue E em diante) têm `status = 1`, `flags = 0` e às vezes `0` no lugar do fim do loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegacyFields {
    /// Quatro bytes em `0x10` do registro.
    pub status: u32,
    /// Quatro bytes em `0x14` do registro.
    pub flags: u32,
    /// Byte de tipo em `0x1c` quando não é o que se deduz do cue (1 simples, 2 loop).
    pub kind_byte: Option<u8>,
}

impl Default for LegacyFields {
    fn default() -> Self {
        Self {
            status: 0,
            flags: 0x0001_0000,
            kind_byte: None,
        }
    }
}

/// Bytes do registro `PCP2` (estendido) de significado desconhecido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtendedUnknown {
    /// Byte de tipo em `0x10` quando não é o que se deduz do cue (1 simples, 2 loop).
    pub kind_byte: Option<u8>,
    /// Byte em `0x1d`: 1 na grande maioria, 3 em um cue real.
    pub byte_1d: u8,
    /// Seis bytes em `0x1e..0x24` (zeros, exceto `0x0252` em um cue real).
    pub middle: [u8; 6],
    /// O que vem depois da cor: 40 bytes extras em alguns registros reais (alguns não zerados).
    pub tail: Vec<u8>,
}

impl Default for ExtendedUnknown {
    fn default() -> Self {
        Self {
            kind_byte: None,
            byte_1d: 1,
            middle: [0; 6],
            tail: Vec::new(),
        }
    }
}

impl Cue {
    #[must_use]
    pub fn is_loop(&self) -> bool {
        self.end_ms.is_some()
    }
}

const NO_LOOP: u32 = 0xffff_ffff;
const KIND_BYTES: [u8; 3] = [0x00, 0x03, 0xe8];

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn slot_of(raw: u32) -> Option<u8> {
    u8::try_from(raw).ok().filter(|s| *s <= 16)
}

/// Paleta de hot cues do Rekordbox usada na exportação: (código gravado no `PCP2`, RGB de
/// referência). Só o par `46 → #FF005C` foi conferido numa exportação real (hot cue A, exemplo do
/// rbxport); **os demais códigos vêm de pesquisa e não foram validados em aparelho** (teste em
/// 14/12/2026). Se um aparelho mostrar a cor errada, basta corrigir o código aqui.
pub const HOT_CUE_PALETTE: [(u8, [u8; 3]); 8] = [
    (46, [0xff, 0x00, 0x5c]), // vermelho/rosa (confirmado)
    (40, [0xff, 0x7a, 0x00]), // laranja
    (27, [0xe1, 0xaa, 0x00]), // amarelo
    (14, [0x28, 0xe2, 0x14]), // verde
    (21, [0x00, 0xe0, 0xc8]), // água
    (3, [0x50, 0x8c, 0xff]),  // azul
    (54, [0xb4, 0x32, 0xff]), // roxo
    (50, [0xde, 0x44, 0xcf]), // magenta
];

/// Cor da paleta mais próxima de `rgb` (distância no espaço RGB), com o RGB original mantido:
/// aparelhos novos leem o RGB, os antigos o código.
#[must_use]
pub fn nearest_palette_color(rgb: [u8; 3]) -> (u8, [u8; 3]) {
    let dist = |p: [u8; 3]| -> i32 {
        p.iter()
            .zip(rgb)
            .map(|(a, b)| (i32::from(*a) - i32::from(b)).pow(2))
            .sum()
    };
    let code = HOT_CUE_PALETTE
        .iter()
        .min_by_key(|(_, p)| dist(*p))
        .map_or(HOT_CUE_PALETTE[0].0, |(c, _)| *c);
    (code, rgb)
}

/// Lê `#RRGGBB`.
#[must_use]
pub fn parse_hex_color(s: &str) -> Option<[u8; 3]> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    let b = v.to_be_bytes();
    Some([b[1], b[2], b[3]])
}

/// Lista no formato antigo (`PCOB`, registros `PCPT` de 56 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyCueList {
    pub kind: ListKind,
    pub cues: Vec<Cue>,
}

impl LegacyCueList {
    const ENTRY: usize = 56;

    pub fn from_section(section: &Section) -> Result<Self, AnlzError> {
        let bad = || AnlzError::BadSection {
            fourcc: section.name(),
        };
        let h = &section.header_extra;
        if &section.fourcc != b"PCOB" || h.len() != 12 {
            return Err(bad());
        }
        let kind = ListKind::from_code(u32_at(h, 0).ok_or_else(bad)?).ok_or_else(bad)?;
        let count = usize::from(u16_at(h, 6).ok_or_else(bad)?);
        if section.payload.len() != count * Self::ENTRY {
            return Err(bad());
        }
        let mut cues = Vec::with_capacity(count);
        for e in section.payload.as_chunks::<{ Self::ENTRY }>().0 {
            if &e[..4] != b"PCPT" || u32_at(e, 4) != Some(28) || u32_at(e, 8) != Some(56) {
                return Err(bad());
            }
            let end = u32_at(e, 36).ok_or_else(bad)?;
            let mut cue = Cue {
                slot: slot_of(u32_at(e, 12).ok_or_else(bad)?).ok_or_else(bad)?,
                start_ms: u32_at(e, 32).ok_or_else(bad)?,
                end_ms: (end != NO_LOOP).then_some(end),
                ..Cue::default()
            };
            cue.legacy = LegacyFields {
                status: u32_at(e, 16).ok_or_else(bad)?,
                flags: u32_at(e, 20).ok_or_else(bad)?,
                kind_byte: Some(e[28]).filter(|&b| b != if cue.is_loop() { 2 } else { 1 }),
            };
            cues.push(cue);
        }
        Ok(Self { kind, cues })
    }

    #[must_use]
    pub fn to_section(&self) -> Section {
        let count = self.cues.len();
        let mut header_extra = Vec::with_capacity(12);
        header_extra.extend_from_slice(&self.kind.code().to_be_bytes());
        header_extra.extend_from_slice(&[0, 0]);
        header_extra.extend_from_slice(&u16::try_from(count).unwrap_or(u16::MAX).to_be_bytes());
        // Cues de memória guardam "quantidade − 1"; hot cues e lista vazia, tudo em 1.
        let tail = if self.kind == ListKind::Memory && count > 0 {
            u32::try_from(count - 1).unwrap_or(u32::MAX)
        } else {
            NO_LOOP
        };
        header_extra.extend_from_slice(&tail.to_be_bytes());

        let mut payload = Vec::with_capacity(count * Self::ENTRY);
        for (i, c) in self.cues.iter().enumerate() {
            let (prev, next) = if self.kind == ListKind::Memory {
                (
                    i.checked_sub(1)
                        .map_or(0xffff, |p| u16::try_from(p).unwrap_or(0xffff)),
                    if i + 1 < count {
                        u16::try_from(i + 1).unwrap_or(0xffff)
                    } else {
                        0xffff
                    },
                )
            } else {
                (0xffff, 0xffff)
            };
            payload.extend_from_slice(b"PCPT");
            payload.extend_from_slice(&28u32.to_be_bytes());
            payload.extend_from_slice(&56u32.to_be_bytes());
            payload.extend_from_slice(&u32::from(c.slot).to_be_bytes());
            payload.extend_from_slice(&c.legacy.status.to_be_bytes());
            payload.extend_from_slice(&c.legacy.flags.to_be_bytes());
            payload.extend_from_slice(&prev.to_be_bytes());
            payload.extend_from_slice(&next.to_be_bytes());
            payload.push(
                c.legacy
                    .kind_byte
                    .unwrap_or(if c.is_loop() { 2 } else { 1 }),
            );
            payload.extend_from_slice(&KIND_BYTES);
            payload.extend_from_slice(&c.start_ms.to_be_bytes());
            payload.extend_from_slice(&c.end_ms.unwrap_or(NO_LOOP).to_be_bytes());
            payload.extend_from_slice(&[0; 16]);
        }
        Section {
            fourcc: *b"PCOB",
            header_extra,
            payload,
        }
    }
}

/// Lista no formato estendido (`PCO2`, registros `PCP2` de `88 + L` bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtendedCueList {
    pub kind: ListKind,
    pub cues: Vec<Cue>,
}

impl ExtendedCueList {
    pub fn from_section(section: &Section) -> Result<Self, AnlzError> {
        let bad = || AnlzError::BadSection {
            fourcc: section.name(),
        };
        let h = &section.header_extra;
        if &section.fourcc != b"PCO2" || h.len() != 8 {
            return Err(bad());
        }
        let kind = ListKind::from_code(u32_at(h, 0).ok_or_else(bad)?).ok_or_else(bad)?;
        let count = usize::from(u16_at(h, 4).ok_or_else(bad)?);
        let p = &section.payload;
        let mut cues = Vec::with_capacity(count);
        let mut at = 0;
        for _ in 0..count {
            let e = p.get(at..).ok_or_else(bad)?;
            if e.get(..4) != Some(b"PCP2") || u32_at(e, 4) != Some(16) {
                return Err(bad());
            }
            let total = usize::try_from(u32_at(e, 8).ok_or_else(bad)?).map_err(|_| bad())?;
            let comment_len = usize::try_from(u32_at(e, 40).ok_or_else(bad)?).map_err(|_| bad())?;
            if total < 44 + comment_len || e.len() < total {
                return Err(bad());
            }
            let comment_bytes = e.get(44..44 + comment_len).ok_or_else(bad)?;
            let units: Vec<u16> = comment_bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_be_bytes(*c))
                .take_while(|&u| u != 0)
                .collect();
            let tail = 44 + comment_len;
            let rest = e.get(tail..total).ok_or_else(bad)?;
            let (color, extra) = if rest.len() >= 4 {
                (
                    Some((rest[0], [rest[1], rest[2], rest[3]])),
                    rest[4..].to_vec(),
                )
            } else {
                (None, rest.to_vec())
            };
            let end = u32_at(e, 24).ok_or_else(bad)?;
            cues.push(Cue {
                slot: slot_of(u32_at(e, 12).ok_or_else(bad)?).ok_or_else(bad)?,
                start_ms: u32_at(e, 20).ok_or_else(bad)?,
                end_ms: (end != NO_LOOP).then_some(end),
                legacy: LegacyFields::default(),
                memory_color: *e.get(28).ok_or_else(bad)?,
                beat_loop: (
                    u16_at(e, 36).ok_or_else(bad)?,
                    u16_at(e, 38).ok_or_else(bad)?,
                ),
                comment: String::from_utf16(&units).map_err(|_| bad())?,
                color,
                unknown: ExtendedUnknown {
                    kind_byte: Some(e[16]).filter(|&b| b != if end == NO_LOOP { 1 } else { 2 }),
                    byte_1d: *e.get(29).ok_or_else(bad)?,
                    middle: e
                        .get(30..36)
                        .ok_or_else(bad)?
                        .try_into()
                        .map_err(|_| bad())?,
                    tail: extra,
                },
            });
            at += total;
        }
        if at != p.len() {
            return Err(bad());
        }
        Ok(Self { kind, cues })
    }

    #[must_use]
    pub fn to_section(&self) -> Section {
        let mut header_extra = Vec::with_capacity(8);
        header_extra.extend_from_slice(&self.kind.code().to_be_bytes());
        header_extra.extend_from_slice(
            &u16::try_from(self.cues.len())
                .unwrap_or(u16::MAX)
                .to_be_bytes(),
        );
        header_extra.extend_from_slice(&[0, 0]);

        let mut payload = Vec::new();
        for c in &self.cues {
            let comment: Vec<u8> = if c.comment.is_empty() {
                Vec::new()
            } else {
                c.comment
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .flat_map(u16::to_be_bytes)
                    .collect()
            };
            let color_len = if c.color.is_some() { 4 } else { 0 };
            let total = 44 + comment.len() + color_len + c.unknown.tail.len();
            let start = payload.len();
            payload.extend_from_slice(b"PCP2");
            payload.extend_from_slice(&16u32.to_be_bytes());
            payload.extend_from_slice(&u32::try_from(total).unwrap_or(u32::MAX).to_be_bytes());
            payload.extend_from_slice(&u32::from(c.slot).to_be_bytes());
            payload.push(
                c.unknown
                    .kind_byte
                    .unwrap_or(if c.is_loop() { 2 } else { 1 }),
            );
            payload.extend_from_slice(&KIND_BYTES);
            payload.extend_from_slice(&c.start_ms.to_be_bytes());
            payload.extend_from_slice(&c.end_ms.unwrap_or(NO_LOOP).to_be_bytes());
            payload.push(c.memory_color);
            payload.push(c.unknown.byte_1d);
            payload.extend_from_slice(&c.unknown.middle);
            payload.extend_from_slice(&c.beat_loop.0.to_be_bytes());
            payload.extend_from_slice(&c.beat_loop.1.to_be_bytes());
            payload.extend_from_slice(
                &u32::try_from(comment.len())
                    .unwrap_or(u32::MAX)
                    .to_be_bytes(),
            );
            payload.extend_from_slice(&comment);
            if let Some((code, rgb)) = c.color {
                payload.push(code);
                payload.extend_from_slice(&rgb);
            }
            payload.extend_from_slice(&c.unknown.tail);
            debug_assert_eq!(payload.len(), start + total);
        }
        Section {
            fourcc: *b"PCO2",
            header_extra,
            payload,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn hot_a() -> Cue {
        Cue {
            slot: 1,
            start_ms: 83_032,
            color: Some((46, [0xff, 0x00, 0x5c])),
            ..Cue::default()
        }
    }

    /// Exemplo de 88 bytes publicado no documento do rbxport (hot cue A em 83.032 ms).
    const PCP2_EXEMPLO: [u8; 88] = {
        let mut b = [0u8; 88];
        let cabecalho = *b"PCP2\0\0\0\x10\0\0\0\x58\0\0\0\x01\x01\0\x03\xe8\0\x01\x44\x58\xff\xff\xff\xff\0\x01\0\0";
        let mut i = 0;
        while i < cabecalho.len() {
            b[i] = cabecalho[i];
            i += 1;
        }
        b[44] = 0x2e;
        b[45] = 0xff;
        b[46] = 0x00;
        b[47] = 0x5c;
        b
    };

    #[test]
    fn o_exemplo_publicado_do_pcp2_ida_e_volta_byte_a_byte() {
        let secao = ExtendedCueList {
            kind: ListKind::Hot,
            cues: vec![hot_a()],
        }
        .to_section();
        // Cue novo: registro mínimo de 48 bytes, como a maioria dos reais.
        assert_eq!(secao.payload.len(), 48);
        // Só o campo de tamanho total (bytes 8..12) muda entre as duas variantes.
        assert_eq!(secao.payload[..8], PCP2_EXEMPLO[..8]);
        assert_eq!(secao.payload[12..48], PCP2_EXEMPLO[12..48]);
        // O registro de 88 bytes do exemplo (40 bytes a mais) é lido e remontado igual.
        let grande = Section {
            fourcc: *b"PCO2",
            header_extra: secao.header_extra.clone(),
            payload: PCP2_EXEMPLO.to_vec(),
        };
        let lida = ExtendedCueList::from_section(&grande).unwrap();
        assert_eq!(lida.cues[0].unknown.tail.len(), 40);
        assert_eq!(lida.to_section(), grande);
    }

    #[test]
    fn extendido_ida_e_volta_com_comentario_e_loop() {
        let lista = ExtendedCueList {
            kind: ListKind::Memory,
            cues: vec![
                Cue {
                    comment: "Drop é aqui".into(),
                    start_ms: 1000,
                    ..Cue::default()
                },
                Cue {
                    start_ms: 5000,
                    end_ms: Some(9000),
                    beat_loop: (4, 1),
                    memory_color: 3,
                    ..Cue::default()
                },
            ],
        };
        let s = lista.to_section();
        assert_eq!(ExtendedCueList::from_section(&s).unwrap(), lista);
    }

    #[test]
    fn antigo_ida_e_volta() {
        let lista = LegacyCueList {
            kind: ListKind::Hot,
            cues: vec![
                Cue {
                    slot: 1,
                    start_ms: 13,
                    ..Cue::default()
                },
                Cue {
                    slot: 3,
                    start_ms: 29_552,
                    end_ms: Some(30_000),
                    legacy: LegacyFields {
                        status: 1,
                        flags: 0,
                        kind_byte: Some(1),
                    },
                    ..Cue::default()
                },
            ],
        };
        let s = lista.to_section();
        assert_eq!(s.header_extra.len(), 12);
        assert_eq!(s.payload.len(), 112);
        assert_eq!(LegacyCueList::from_section(&s).unwrap(), lista);
    }

    #[test]
    fn cor_mais_proxima_da_paleta() {
        assert_eq!(nearest_palette_color([0xff, 0x4d, 0x5e]).0, 46);
        assert_eq!(parse_hex_color("#FF4D5E"), Some([0xff, 0x4d, 0x5e]));
        assert_eq!(parse_hex_color("vermelho"), None);
        assert_eq!(parse_hex_color("#12345"), None);
    }

    #[test]
    fn lista_vazia_tem_so_cabecalho() {
        let vazia = LegacyCueList {
            kind: ListKind::Memory,
            cues: vec![],
        };
        let s = vazia.to_section();
        assert_eq!(s.payload.len(), 0);
        assert_eq!(&s.header_extra[8..], &[0xff; 4]);
        assert_eq!(LegacyCueList::from_section(&s).unwrap(), vazia);
    }

    #[test]
    fn registro_com_tamanho_errado_e_rejeitado() {
        let mut s = ExtendedCueList {
            kind: ListKind::Hot,
            cues: vec![hot_a()],
        }
        .to_section();
        s.payload.truncate(40);
        assert!(ExtendedCueList::from_section(&s).is_err());
    }
}
