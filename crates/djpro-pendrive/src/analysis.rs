//! Os três arquivos de análise de uma faixa (`ANLZ0000.DAT`, `.EXT` e `.2EX`).
//!
//! Reúne caminho do áudio, grade de batidas, cues e ondas na ordem de seções que o Rekordbox usa
//! (conferida nos 4881 arquivos reais):
//!
//! - `.DAT`: `PPTH`, `PVBR`, `PQTZ`, `PWAV`, `PWV2`, `PCOB` (hot cues A–C), `PCOB` (memória);
//! - `.EXT`: `PPTH`, `PWV3`, `PCOB` (hot cues D–P), `PCOB` (vazia), `PCO2` ×2, `PWV5`, `PWV4`;
//! - `.2EX`: `PPTH`, `PWV7`, `PWV6`, `PWVC`.
//!
//! Ficam de fora o que o Rekordbox gera e o DJPro ainda não: `PQT2` (cópia da grade com mais
//! precisão; 36 de 400 arquivos de referência do `rbxport` também não a têm), `PSSI` (frases),
//! `PVB2` e `PVDI`. A tabela `PVBR` leva só o total de amostras de um MP3 de taxa constante; as
//! posições de busca de MP3 de taxa variável ainda não foram decifradas (há uma hipótese em
//! [`crate::vbr`], opcional, via [`AnalysisFiles::with_vbr_seek`]).

use crate::anlz::{AnlzFile, BeatGrid, Section};
use crate::cues::{Cue, ExtendedCueList, LegacyCueList, ListKind};
use crate::waveform::Waveforms;

/// Tudo que se sabe de uma faixa para montar seus arquivos de análise.
#[derive(Debug, Clone, Copy)]
pub struct TrackAnalysis<'a> {
    /// Caminho do áudio dentro do pendrive, como no `PPTH` (ex.: `/Contents/Artista/faixa.mp3`).
    pub audio_path: &'a str,
    pub grid: &'a BeatGrid,
    /// Hot cues (`slot` 1 a 16) e cues de memória (`slot` 0), em qualquer ordem.
    pub cues: &'a [Cue],
    pub waveforms: &'a Waveforms,
    /// Total de amostras de um MP3 de taxa constante (`mp3::scan(..).total_samples()`); vai na
    /// última palavra do `PVBR`. `None` para MP3 de taxa variável e para outros formatos.
    pub mp3_samples: Option<u32>,
}

/// Os três arquivos já montados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisFiles {
    pub dat: AnlzFile,
    pub ext: AnlzFile,
    pub ex2: AnlzFile,
}

impl AnalysisFiles {
    /// Monta os arquivos de uma faixa.
    #[must_use]
    pub fn build(track: &TrackAnalysis<'_>) -> Self {
        let (hot, memory) = split_cues(track.cues);
        // Regra do Rekordbox (conferida: 1517 faixas sem cues, o resto sem exceção): o `.DAT`
        // guarda os hot cues A a C e todos os de memória no formato antigo; o `.EXT` guarda no
        // formato antigo só os hot cues D a P e, no estendido, todos.
        let (hot_ac, hot_dp): (Vec<Cue>, Vec<Cue>) = hot.iter().cloned().partition(|c| c.slot <= 3);
        let legacy = |kind, cues: &[Cue]| {
            LegacyCueList {
                kind,
                cues: cues.to_vec(),
            }
            .to_section()
        };
        let extended = |kind, cues: &[Cue]| {
            ExtendedCueList {
                kind,
                cues: cues.to_vec(),
            }
            .to_section()
        };
        let [pwav, pwv2] = track.waveforms.dat_sections();

        let dat = file(vec![
            Section::ppth(track.audio_path),
            vbr_table(track.mp3_samples),
            track.grid.to_section(),
            pwav,
            pwv2,
            legacy(ListKind::Hot, &hot_ac),
            legacy(ListKind::Memory, &memory),
        ]);
        let ext = file(vec![
            Section::ppth(track.audio_path),
            track.waveforms.pwv3_section(),
            legacy(ListKind::Hot, &hot_dp),
            legacy(ListKind::Memory, &[]),
            extended(ListKind::Hot, &hot),
            extended(ListKind::Memory, &memory),
            track.waveforms.pwv5_section(),
            track.waveforms.pwv4_section(),
        ]);
        let mut ex2 = vec![Section::ppth(track.audio_path)];
        ex2.extend(track.waveforms.extra_sections());
        Self {
            dat,
            ext,
            ex2: file(ex2),
        }
    }
}

impl AnalysisFiles {
    /// Troca a `PVBR` do `.DAT` pela tabela de busca de um MP3 de taxa variável (veja
    /// [`crate::vbr`]: hipótese, desligada por padrão, não validada em aparelho).
    #[must_use]
    pub fn with_vbr_seek(mut self, table: &crate::vbr::VbrSeekTable) -> Self {
        if let Some(s) = self.dat.sections.iter_mut().find(|s| &s.fourcc == b"PVBR") {
            s.payload = table.payload();
        }
        self
    }

    /// Acrescenta as frases (`PSSI`) ao fim do `.EXT`, onde o Rekordbox as grava (depois de `PWV4`).
    /// `masked` embaralha como o Rekordbox (veja [`crate::phrases`]).
    #[must_use]
    pub fn with_phrases(mut self, structure: &crate::phrases::SongStructure, masked: bool) -> Self {
        self.ext.sections.push(structure.to_section(masked));
        self
    }
}

fn file(sections: Vec<Section>) -> AnlzFile {
    AnlzFile {
        header_extra: AnlzFile::REKORDBOX_HEADER_EXTRA.to_vec(),
        sections,
    }
}

/// Separa hot cues (na ordem recebida: o Rekordbox grava na ordem das linhas do banco, que não é a
/// do slot nem a do tempo) dos cues de memória (ordenados por posição).
fn split_cues(cues: &[Cue]) -> (Vec<Cue>, Vec<Cue>) {
    let hot: Vec<Cue> = cues.iter().filter(|c| c.slot != 0).cloned().collect();
    let mut memory: Vec<Cue> = cues.iter().filter(|c| c.slot == 0).cloned().collect();
    memory.sort_by_key(|c| c.start_ms);
    (hot, memory)
}

/// `PVBR`: uma palavra zero no cabeçalho e 401 palavras na carga. Os arquivos reais têm tudo zero,
/// menos a última palavra de um MP3 de taxa constante, que traz o total de amostras.
fn vbr_table(mp3_samples: Option<u32>) -> Section {
    let mut payload = vec![0; 1604];
    if let Some(samples) = mp3_samples {
        payload[1600..].copy_from_slice(&samples.to_be_bytes());
    }
    Section {
        fourcc: *b"PVBR",
        header_extra: vec![0; 4],
        payload,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::anlz::Beat;
    use crate::waveform::WaveformBuilder;

    fn ondas() -> Waveforms {
        let mut b = WaveformBuilder::new(44100).unwrap();
        b.push(&vec![0.3; 44100 * 3]);
        b.finish().unwrap()
    }

    fn grade() -> BeatGrid {
        BeatGrid {
            offset_ms: 0,
            beats: (0..8)
                .map(|i| Beat {
                    number: (i % 4) as u16 + 1,
                    tempo_x100: 12800,
                    time_ms: 100 + 469 * i,
                })
                .collect(),
        }
    }

    fn cue(slot: u8, ms: u32) -> Cue {
        Cue {
            slot,
            start_ms: ms,
            ..Cue::default()
        }
    }

    fn nomes(f: &AnlzFile) -> Vec<String> {
        f.sections.iter().map(Section::name).collect()
    }

    #[test]
    fn ordem_das_secoes_como_no_rekordbox() {
        let w = ondas();
        let g = grade();
        let a = AnalysisFiles::build(&TrackAnalysis {
            audio_path: "/Contents/A/b.mp3",
            grid: &g,
            cues: &[],
            waveforms: &w,
            mp3_samples: None,
        });
        assert_eq!(
            nomes(&a.dat),
            "PPTH PVBR PQTZ PWAV PWV2 PCOB PCOB"
                .split(' ')
                .collect::<Vec<_>>()
        );
        assert_eq!(
            nomes(&a.ext),
            "PPTH PWV3 PCOB PCOB PCO2 PCO2 PWV5 PWV4"
                .split(' ')
                .collect::<Vec<_>>()
        );
        assert_eq!(
            nomes(&a.ex2),
            "PPTH PWV7 PWV6 PWVC".split(' ').collect::<Vec<_>>()
        );
    }

    #[test]
    fn arquivos_remontam_e_trazem_caminho_grade_e_cues() {
        let w = ondas();
        let g = grade();
        let cues = [
            cue(2, 5000),
            cue(0, 9000),
            cue(1, 1000),
            cue(0, 3000),
            cue(5, 7000),
        ];
        let a = AnalysisFiles::build(&TrackAnalysis {
            audio_path: "/Contents/A/b.mp3",
            grid: &g,
            cues: &cues,
            waveforms: &w,
            mp3_samples: None,
        });
        for f in [&a.dat, &a.ext, &a.ex2] {
            let bytes = f.build();
            let lido = AnlzFile::parse(&bytes).unwrap();
            assert_eq!(&lido, f);
            assert_eq!(
                lido.audio_path().unwrap().as_deref(),
                Some("/Contents/A/b.mp3")
            );
        }
        assert_eq!(a.dat.beat_grid().unwrap().unwrap(), g);

        let hot = LegacyCueList::from_section(&a.dat.sections[5]).unwrap();
        assert_eq!(hot.kind, ListKind::Hot);
        assert_eq!(hot.cues.iter().map(|c| c.slot).collect::<Vec<_>>(), [2, 1]);
        let hot_ext = LegacyCueList::from_section(&a.ext.sections[2]).unwrap();
        assert_eq!(hot_ext.cues.iter().map(|c| c.slot).collect::<Vec<_>>(), [5]);
        let todos = ExtendedCueList::from_section(&a.ext.sections[4]).unwrap();
        assert_eq!(
            todos.cues.iter().map(|c| c.slot).collect::<Vec<_>>(),
            [2, 1, 5]
        );
        let memory = ExtendedCueList::from_section(&a.ext.sections[5]).unwrap();
        assert_eq!(memory.kind, ListKind::Memory);
        assert_eq!(
            memory.cues.iter().map(|c| c.start_ms).collect::<Vec<_>>(),
            [3000, 9000]
        );
    }
}
