//! Arquivos de análise (`ANLZ0000.DAT`, `.EXT`, `.2EX`).
//!
//! Estrutura (tudo em big-endian, sem preenchimento nem alinhamento):
//!
//! ```text
//! arquivo : "PMAI" | len_header u32 | len_arquivo u32 | resto do cabeçalho | seções…
//! seção   : fourcc | len_header u32 | len_seção u32   | resto do cabeçalho | carga
//! ```
//!
//! A armadilha clássica é que `len_header` **muda de seção para seção** (16 em `PPTH`, 20 em
//! `PWAV`, 24 em `PQTZ`…); ler esses campos como carga come dados de verdade.
//!
//! A moldura é genérica: guarda o cabeçalho e a carga de cada seção como bytes e **não perde
//! nada** do que não conhece (campos de significado ainda desconhecido, seções novas). Ler e
//! remontar devolve o arquivo idêntico, conferido em todos os ANLZ de uma exportação real do
//! Rekordbox 7.2. As seções que o DJPro entende têm acessores tipados ([`Section::path`],
//! [`BeatGrid`]).

use std::fmt;

/// Erros ao ler um arquivo de análise.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum AnlzError {
    #[error("arquivo de análise truncado")]
    Truncated,
    #[error("não é um arquivo de análise (faltou a assinatura PMAI)")]
    BadMagic,
    #[error("tamanho de cabeçalho ou de seção inválido em {at:#x}")]
    BadLength { at: usize },
    #[error("o tamanho gravado no cabeçalho ({declared}) não é o do arquivo ({actual})")]
    FileLength { declared: usize, actual: usize },
    #[error("seção {fourcc} com conteúdo inválido")]
    BadSection { fourcc: String },
}

/// Uma seção etiquetada: quatro letras, cabeçalho e carga.
#[derive(Clone, PartialEq, Eq)]
pub struct Section {
    /// Código de quatro letras (`PPTH`, `PQTZ`, `PWAV`…).
    pub fourcc: [u8; 4],
    /// Cabeçalho depois dos 12 primeiros bytes (fourcc, `len_header`, `len_seção`).
    pub header_extra: Vec<u8>,
    /// Bytes depois do cabeçalho até o fim da seção.
    pub payload: Vec<u8>,
}

impl fmt::Debug for Section {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Section")
            .field("fourcc", &self.name())
            .field("header_extra", &self.header_extra.len())
            .field("payload", &self.payload.len())
            .finish()
    }
}

impl Section {
    /// O código de quatro letras como texto.
    #[must_use]
    pub fn name(&self) -> String {
        String::from_utf8_lossy(&self.fourcc).into_owned()
    }

    fn bad(&self) -> AnlzError {
        AnlzError::BadSection {
            fourcc: self.name(),
        }
    }

    /// Caminho do áudio de uma seção `PPTH` (UTF-16 big-endian, terminado em NUL).
    ///
    /// Devolve `None` se a seção não é `PPTH`; erro se o conteúdo é inválido.
    pub fn path(&self) -> Result<Option<String>, AnlzError> {
        if &self.fourcc != b"PPTH" {
            return Ok(None);
        }
        let units: Vec<u16> = self
            .payload
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .take_while(|&u| u != 0)
            .collect();
        String::from_utf16(&units).map(Some).map_err(|_| self.bad())
    }

    /// Monta uma seção `PPTH` com o caminho do áudio no pendrive.
    #[must_use]
    pub fn ppth(path: &str) -> Self {
        let mut payload: Vec<u8> = path.encode_utf16().flat_map(u16::to_be_bytes).collect();
        payload.extend_from_slice(&[0, 0]);
        let len = u32::try_from(payload.len()).unwrap_or(u32::MAX);
        Self {
            fourcc: *b"PPTH",
            header_extra: len.to_be_bytes().to_vec(),
            payload,
        }
    }
}

/// Uma batida da grade (`PQTZ`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Beat {
    /// Posição no compasso, de 1 a 4 (1 é o tempo forte).
    pub number: u16,
    /// BPM × 100 **naquela batida** (uma mudança de andamento é a próxima batida com outro valor).
    pub tempo_x100: u16,
    /// Instante em milissegundos, a 100 % de pitch.
    pub time_ms: u32,
}

/// Grade de batidas (`PQTZ`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BeatGrid {
    /// Correção da grade, em milissegundos, com sinal. É o que o "deslocar grade" do Rekordbox
    /// grava: move a grade inteira sem mexer em nenhuma batida. Quem lê e ignora erra por isso.
    pub offset_ms: i16,
    pub beats: Vec<Beat>,
}

impl BeatGrid {
    const HEADER_EXTRA: usize = 12;
    const BEAT: usize = 8;

    /// Lê uma seção `PQTZ`.
    pub fn from_section(section: &Section) -> Result<Self, AnlzError> {
        let h = &section.header_extra;
        if &section.fourcc != b"PQTZ"
            || h.len() != Self::HEADER_EXTRA
            || !section.payload.len().is_multiple_of(Self::BEAT)
        {
            return Err(section.bad());
        }
        let count = u32::from_be_bytes([h[8], h[9], h[10], h[11]]);
        if usize::try_from(count).ok() != Some(section.payload.len() / Self::BEAT) {
            return Err(section.bad());
        }
        let beats = section
            .payload
            .as_chunks::<{ Self::BEAT }>()
            .0
            .iter()
            .map(|b| Beat {
                number: u16::from_be_bytes([b[0], b[1]]),
                tempo_x100: u16::from_be_bytes([b[2], b[3]]),
                time_ms: u32::from_be_bytes([b[4], b[5], b[6], b[7]]),
            })
            .collect();
        Ok(Self {
            offset_ms: i16::from_be_bytes([h[6], h[7]]),
            beats,
        })
    }

    /// Grade de andamento fixo, como a que o Rekordbox grava para quase todas as faixas.
    ///
    /// `downbeat_ms` é um tempo 1 (qualquer um: a grade se estende para trás e para a frente a
    /// partir dele). Começa na primeira batida a partir de 0 ms (nas 1612 grades de andamento fixo
    /// da exportação real a primeira batida cai sempre dentro do primeiro período) e vai até a
    /// última batida que não passa de `duration_ms`. Os instantes saem do BPM exato, arredondados
    /// para o milissegundo; o BPM gravado em cada batida tem só duas casas (`bpm × 100`), e por isso
    /// uma conta feita só com ele desvia ~2 ms ao fim de 200 batidas.
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "BPM limitado a 20–300 e instantes a partir de 0: as conversões cabem"
    )]
    pub fn constant(bpm: f64, downbeat_ms: f64, duration_ms: u32) -> Self {
        if !(bpm.is_finite() && (20.0..=300.0).contains(&bpm)) {
            return Self::default();
        }
        let tempo_x100 = (bpm * 100.0).round() as u16;
        let period = 60_000.0 / bpm;
        let first = ((-0.5 - downbeat_ms) / period).ceil();
        let last = ((f64::from(duration_ms) - downbeat_ms) / period).floor();
        let mut beats = Vec::new();
        let mut k = first;
        while k <= last {
            // `k` é inteiro de valor pequeno; a conversão não perde nada.
            beats.push(Beat {
                number: (k as i64).rem_euclid(4) as u16 + 1,
                tempo_x100,
                time_ms: (downbeat_ms + k * period).round().max(0.0) as u32,
            });
            k += 1.0;
        }
        Self {
            offset_ms: 0,
            beats,
        }
    }

    /// Monta a seção `PQTZ`.
    #[must_use]
    pub fn to_section(&self) -> Section {
        let count = u32::try_from(self.beats.len()).unwrap_or(u32::MAX);
        let mut header_extra = Vec::with_capacity(Self::HEADER_EXTRA);
        header_extra.extend_from_slice(&0u32.to_be_bytes());
        header_extra.extend_from_slice(&[0x00, 0x08]);
        header_extra.extend_from_slice(&self.offset_ms.to_be_bytes());
        header_extra.extend_from_slice(&count.to_be_bytes());
        let mut payload = Vec::with_capacity(self.beats.len() * Self::BEAT);
        for b in &self.beats {
            payload.extend_from_slice(&b.number.to_be_bytes());
            payload.extend_from_slice(&b.tempo_x100.to_be_bytes());
            payload.extend_from_slice(&b.time_ms.to_be_bytes());
        }
        Section {
            fourcc: *b"PQTZ",
            header_extra,
            payload,
        }
    }
}

/// Um arquivo de análise inteiro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnlzFile {
    /// Cabeçalho do arquivo depois dos 12 primeiros bytes. O Rekordbox usa sempre a constante
    /// `00000001 00010000 00010000 00000000`, reproduzida em vez de derivada.
    pub header_extra: Vec<u8>,
    pub sections: Vec<Section>,
}

fn be32(bytes: &[u8], at: usize) -> Result<usize, AnlzError> {
    let raw = bytes.get(at..at + 4).ok_or(AnlzError::Truncated)?;
    usize::try_from(u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]))
        .map_err(|_| AnlzError::BadLength { at })
}

impl AnlzFile {
    /// Cabeçalho que o Rekordbox grava em todo arquivo de análise.
    pub const REKORDBOX_HEADER_EXTRA: [u8; 16] = [0, 0, 0, 1, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];

    /// Lê um arquivo. Estrito: tamanho inconsistente é erro, não é consertado em silêncio.
    pub fn parse(bytes: &[u8]) -> Result<Self, AnlzError> {
        if bytes.len() < 12 {
            return Err(AnlzError::Truncated);
        }
        if &bytes[..4] != b"PMAI" {
            return Err(AnlzError::BadMagic);
        }
        let len_header = be32(bytes, 4)?;
        let declared = be32(bytes, 8)?;
        if len_header < 12 || len_header > bytes.len() {
            return Err(AnlzError::BadLength { at: 4 });
        }
        if declared != bytes.len() {
            return Err(AnlzError::FileLength {
                declared,
                actual: bytes.len(),
            });
        }
        let header_extra = bytes[12..len_header].to_vec();

        let mut sections = Vec::new();
        let mut at = len_header;
        while at < bytes.len() {
            let fourcc: [u8; 4] = bytes
                .get(at..at + 4)
                .ok_or(AnlzError::Truncated)?
                .try_into()
                .map_err(|_| AnlzError::Truncated)?;
            let header = be32(bytes, at + 4)?;
            let total = be32(bytes, at + 8)?;
            if header < 12 || total < header || at + total > bytes.len() {
                return Err(AnlzError::BadLength { at });
            }
            sections.push(Section {
                fourcc,
                header_extra: bytes[at + 12..at + header].to_vec(),
                payload: bytes[at + header..at + total].to_vec(),
            });
            at += total;
        }
        Ok(Self {
            header_extra,
            sections,
        })
    }

    /// Remonta os bytes, recalculando os tamanhos.
    #[must_use]
    pub fn build(&self) -> Vec<u8> {
        let to_u32 = |n: usize| u32::try_from(n).unwrap_or(u32::MAX).to_be_bytes();
        let body: usize = self
            .sections
            .iter()
            .map(|s| 12 + s.header_extra.len() + s.payload.len())
            .sum();
        let head = 12 + self.header_extra.len();
        let mut out = Vec::with_capacity(head + body);
        out.extend_from_slice(b"PMAI");
        out.extend_from_slice(&to_u32(head));
        out.extend_from_slice(&to_u32(head + body));
        out.extend_from_slice(&self.header_extra);
        for s in &self.sections {
            let header = 12 + s.header_extra.len();
            out.extend_from_slice(&s.fourcc);
            out.extend_from_slice(&to_u32(header));
            out.extend_from_slice(&to_u32(header + s.payload.len()));
            out.extend_from_slice(&s.header_extra);
            out.extend_from_slice(&s.payload);
        }
        out
    }

    /// Primeira seção com esse código.
    #[must_use]
    pub fn section(&self, fourcc: &[u8; 4]) -> Option<&Section> {
        self.sections.iter().find(|s| &s.fourcc == fourcc)
    }

    /// Caminho do áudio gravado no `PPTH`, se houver.
    pub fn audio_path(&self) -> Result<Option<String>, AnlzError> {
        self.section(b"PPTH").map_or(Ok(None), Section::path)
    }

    /// Grade de batidas (`PQTZ`), se houver.
    pub fn beat_grid(&self) -> Result<Option<BeatGrid>, AnlzError> {
        self.section(b"PQTZ")
            .map(BeatGrid::from_section)
            .transpose()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn exemplo() -> AnlzFile {
        AnlzFile {
            header_extra: AnlzFile::REKORDBOX_HEADER_EXTRA.to_vec(),
            sections: vec![
                Section::ppth("/Contents/A/B/música.mp3"),
                BeatGrid {
                    offset_ms: -12,
                    beats: vec![
                        Beat {
                            number: 1,
                            tempo_x100: 12800,
                            time_ms: 250,
                        },
                        Beat {
                            number: 2,
                            tempo_x100: 12800,
                            time_ms: 719,
                        },
                    ],
                }
                .to_section(),
                Section {
                    fourcc: *b"XXXX",
                    header_extra: vec![1, 2, 3, 4],
                    payload: vec![9, 9, 9],
                },
            ],
        }
    }

    #[test]
    fn grade_constante_numera_a_partir_do_tempo_um() {
        // 120 BPM = 500 ms por batida. O tempo 1 está em 1250 ms; duas batidas antes, em 250 ms,
        // fica a primeira a partir de 0 e, contando para trás, é a de número 3.
        let g = BeatGrid::constant(120.0, 1250.0, 3000);
        let tempos: Vec<u32> = g.beats.iter().map(|b| b.time_ms).collect();
        let numeros: Vec<u16> = g.beats.iter().map(|b| b.number).collect();
        assert_eq!(tempos, [250, 750, 1250, 1750, 2250, 2750]);
        assert_eq!(numeros, [3, 4, 1, 2, 3, 4]);
        assert!(g.beats.iter().all(|b| b.tempo_x100 == 12000));
        assert_eq!(BeatGrid::constant(0.0, 0.0, 1000), BeatGrid::default());
    }

    #[test]
    fn remontar_devolve_os_mesmos_bytes() {
        let bytes = exemplo().build();
        let lido = AnlzFile::parse(&bytes).unwrap();
        assert_eq!(lido, exemplo());
        assert_eq!(lido.build(), bytes);
    }

    #[test]
    fn secoes_desconhecidas_sobrevivem() {
        let lido = AnlzFile::parse(&exemplo().build()).unwrap();
        let x = lido.section(b"XXXX").unwrap();
        assert_eq!(x.header_extra, [1, 2, 3, 4]);
        assert_eq!(x.payload, [9, 9, 9]);
    }

    #[test]
    fn caminho_e_grade_tipados() {
        let lido = AnlzFile::parse(&exemplo().build()).unwrap();
        assert_eq!(
            lido.audio_path().unwrap().as_deref(),
            Some("/Contents/A/B/música.mp3")
        );
        let grade = lido.beat_grid().unwrap().unwrap();
        assert_eq!(grade.offset_ms, -12);
        assert_eq!(grade.beats.len(), 2);
        assert_eq!(grade.beats[1].time_ms, 719);
    }

    #[test]
    fn o_cabecalho_da_secao_ppth_tem_16_bytes() {
        let bytes = exemplo().build();
        // Primeira seção começa depois dos 28 bytes do cabeçalho do arquivo.
        assert_eq!(&bytes[28..32], b"PPTH");
        assert_eq!(u32::from_be_bytes(bytes[32..36].try_into().unwrap()), 16);
    }

    #[test]
    fn entradas_invalidas_viram_erro() {
        assert_eq!(AnlzFile::parse(b"PMA"), Err(AnlzError::Truncated));
        assert_eq!(
            AnlzFile::parse(b"XXXX\0\0\0\x0c\0\0\0\x0c"),
            Err(AnlzError::BadMagic)
        );
        let mut bytes = exemplo().build();
        bytes.push(0);
        assert!(matches!(
            AnlzFile::parse(&bytes),
            Err(AnlzError::FileLength { .. })
        ));
        let mut cortado = exemplo().build();
        cortado.truncate(cortado.len() - 2);
        assert!(AnlzFile::parse(&cortado).is_err());
    }

    #[test]
    fn grade_com_contagem_errada_e_rejeitada() {
        let mut s = BeatGrid {
            offset_ms: 0,
            beats: vec![Beat {
                number: 1,
                tempo_x100: 9000,
                time_ms: 0,
            }],
        }
        .to_section();
        s.payload.extend_from_slice(&[0; 8]);
        assert!(BeatGrid::from_section(&s).is_err());
    }
}
