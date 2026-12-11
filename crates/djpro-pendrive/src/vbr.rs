//! Tabela de busca (`PVBR`) de MP3 de taxa variável. **Hipótese, não validada em aparelho.**
//!
//! Nos arquivos reais de MP3 de taxa constante a seção `PVBR` tem 401 palavras: 400 zeros e, na
//! última, o total de amostras. Para taxa variável o Rekordbox preenche as 400 primeiras, mas o
//! formato nunca foi publicado. Como o aparelho precisa saltar para um instante sem ler o arquivo
//! todo, a hipótese de trabalho é a mais simples que serve a esse fim: a entrada `i` guarda a
//! posição em bytes (desde o começo do arquivo) do quadro que começa em `i/400` da duração.
//!
//! Só deve ir para o pendrive se o teste em hardware mostrar busca ruim em MP3 de taxa variável
//! com a tabela zerada; por isso fica **desligada por padrão** (veja `ComposeOptions::vbr_seek`).
//! Se o teste mostrar que o layout é outro, só este módulo muda.

/// Quantidade de entradas da tabela (mesma da `PVBR` dos arquivos reais).
pub const ENTRIES: usize = 400;

/// As 400 posições de busca mais o total de amostras.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VbrSeekTable {
    pub offsets: [u32; ENTRIES],
    pub total_samples: u32,
}

impl VbrSeekTable {
    /// Monta a tabela a partir da posição de cada quadro (veja [`crate::mp3::frame_offsets`]).
    /// `None` se não há quadros.
    #[must_use]
    pub fn from_frame_offsets(frames: &[u32], samples_per_frame: u32) -> Option<Self> {
        if frames.is_empty() {
            return None;
        }
        let n = frames.len();
        let mut offsets = [0; ENTRIES];
        for (i, slot) in offsets.iter_mut().enumerate() {
            // Quadro que começa em i/400 da duração; `i * n / 400 < n`, então o índice existe.
            *slot = frames[i * n / ENTRIES];
        }
        let total_samples = u32::try_from(n)
            .unwrap_or(u32::MAX)
            .saturating_mul(samples_per_frame);
        Some(Self {
            offsets,
            total_samples,
        })
    }

    /// A carga da seção `PVBR` (1604 bytes, big-endian).
    #[must_use]
    pub fn payload(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(ENTRIES * 4 + 4);
        for o in &self.offsets {
            out.extend_from_slice(&o.to_be_bytes());
        }
        out.extend_from_slice(&self.total_samples.to_be_bytes());
        out
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn entradas_crescem_e_cobrem_o_arquivo() {
        let frames: Vec<u32> = (0..1000).map(|i| 100 + i * 417).collect();
        let t = VbrSeekTable::from_frame_offsets(&frames, 1152).unwrap();
        assert_eq!(t.offsets[0], 100);
        assert!(t.offsets.windows(2).all(|w| w[0] <= w[1]));
        assert!(t.offsets[ENTRIES - 1] < *frames.last().unwrap());
        assert_eq!(t.total_samples, 1_152_000);
        assert_eq!(t.payload().len(), 1604);
        assert_eq!(&t.payload()[1600..], &1_152_000u32.to_be_bytes());
    }

    #[test]
    fn faixa_curta_repete_quadros_e_vazia_nao_tem_tabela() {
        let t = VbrSeekTable::from_frame_offsets(&[7, 9], 1152).unwrap();
        assert!(t.offsets.iter().all(|&o| o == 7 || o == 9));
        assert!(VbrSeekTable::from_frame_offsets(&[], 1152).is_none());
    }
}
