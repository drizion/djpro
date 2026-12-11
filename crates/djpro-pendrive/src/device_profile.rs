//! Perfil por aparelho (spec §14.2.8): o que cada CDJ/XDJ consegue tocar.
//!
//! A tabela fica em `profiles/aparelhos.toml` (dados, não código), um perfil por modelo mais
//! "Todos os aparelhos" (o mínimo comum). A prévia do pendrive usa este módulo para dizer
//! "N faixas não tocam no CDJ-2000" e avisar do sistema de arquivos. **Só informa**: nunca
//! bloqueia nem tira faixa do pendrive.
//!
//! Os limites vêm de manuais e de fontes de terceiros que divergem; nenhum foi conferido em
//! aparelho (campo `fonte` de cada perfil). Na dúvida, o perfil é conservador e avisa.

use std::sync::OnceLock;

use serde::Deserialize;

/// Tabela embutida no programa.
const TABLE: &str = include_str!("../profiles/aparelhos.toml");

/// Como o áudio é codificado, do ponto de vista do que o aparelho aceita.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    Mp3,
    Aac,
    Alac,
    Wav,
    Aiff,
    Flac,
}

impl Codec {
    /// Descobre o codec pela extensão guardada no catálogo (`mp3`, `m4a`, `flac`…).
    ///
    /// `m4a` pode ser AAC ou ALAC. O catálogo só guarda a profundidade em bits para o ALAC
    /// (AAC não tem), então `m4a` com profundidade é ALAC. Extensão que nenhum aparelho Pioneer
    /// toca (`ogg`, `wma`, `opus`…) devolve `None`.
    #[must_use]
    pub fn detect(format: &str, bit_depth: Option<u8>) -> Option<Self> {
        match format.trim().to_ascii_lowercase().as_str() {
            "mp3" => Some(Self::Mp3),
            "m4a" | "mp4" => Some(if bit_depth.is_some() {
                Self::Alac
            } else {
                Self::Aac
            }),
            "aac" => Some(Self::Aac),
            "wav" | "wave" => Some(Self::Wav),
            "aif" | "aiff" => Some(Self::Aiff),
            "flac" => Some(Self::Flac),
            _ => None,
        }
    }

    /// Só os formatos sem perda têm profundidade de bits que importa para o aparelho.
    const fn has_bit_depth(self) -> bool {
        matches!(self, Self::Wav | Self::Aiff | Self::Flac | Self::Alac)
    }
}

/// Sistema de arquivos como a tabela os nomeia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fs {
    Fat32,
    Exfat,
}

/// Quanto se pode confiar nos limites do perfil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Conferido em aparelho pelo DJ.
    Testado,
    /// Manual do fabricante ou sites de terceiros, sem teste nosso.
    Terceiros,
    /// Sem fonte direta: deduzido da família do aparelho.
    Estimado,
}

/// Um modelo de aparelho (ou o mínimo comum "todos").
#[derive(Debug, Clone, Deserialize)]
pub struct Profile {
    pub id: String,
    /// Nome próprio do modelo (não se traduz).
    #[serde(rename = "nome")]
    pub name: String,
    #[serde(rename = "fonte")]
    pub source: Source,
    #[serde(rename = "formatos")]
    pub codecs: Vec<Codec>,
    /// Maior taxa de amostragem, em Hz.
    #[serde(rename = "taxa_max")]
    pub max_sample_rate: u32,
    /// Maior profundidade, em bits.
    #[serde(rename = "profundidade_max")]
    pub max_bit_depth: u8,
    #[serde(rename = "sistemas")]
    pub filesystems: Vec<Fs>,
}

/// Por que uma faixa não toca num aparelho.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Problem {
    /// O formato (ou codec) não é lido pelo aparelho.
    Format,
    /// Taxa de amostragem acima do limite.
    SampleRate,
    /// Profundidade acima do limite (inclui WAV float de 32 bits).
    BitDepth,
}

impl Problem {
    /// Código estável usado na interface (`pda-compat-why-<código>`).
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Format => "format",
            Self::SampleRate => "rate",
            Self::BitDepth => "depth",
        }
    }
}

#[derive(Deserialize)]
struct Table {
    aparelho: Vec<Profile>,
}

/// Todos os perfis da tabela embutida, na ordem do arquivo ("todos" primeiro).
///
/// A tabela é arquivo do próprio programa e um teste a confere; se estiver inválida, a lista
/// vem vazia (a prévia fica sem avisos de aparelho em vez de quebrar).
#[must_use]
pub fn profiles() -> &'static [Profile] {
    static CELL: OnceLock<Vec<Profile>> = OnceLock::new();
    CELL.get_or_init(|| toml::from_str::<Table>(TABLE).map_or_else(|_| Vec::new(), |t| t.aparelho))
}

/// Procura um perfil pelo id.
#[must_use]
pub fn find(id: &str) -> Option<&'static Profile> {
    profiles().iter().find(|p| p.id == id)
}

impl Profile {
    /// Motivos pelos quais a faixa não toca neste aparelho (vazio = toca).
    ///
    /// Dados que o catálogo não tem (taxa ou profundidade `None`) não geram aviso: só avisamos
    /// do que sabemos.
    #[must_use]
    pub fn check(
        &self,
        format: &str,
        sample_rate: Option<u32>,
        bit_depth: Option<u8>,
    ) -> Vec<Problem> {
        let Some(codec) = Codec::detect(format, bit_depth) else {
            return vec![Problem::Format];
        };
        if !self.codecs.contains(&codec) {
            return vec![Problem::Format];
        }
        let mut out = Vec::new();
        if sample_rate.is_some_and(|r| r > self.max_sample_rate) {
            out.push(Problem::SampleRate);
        }
        if codec.has_bit_depth() && bit_depth.is_some_and(|b| b > self.max_bit_depth) {
            out.push(Problem::BitDepth);
        }
        out
    }

    /// O sistema de arquivos serve a este aparelho? `None` = não é FAT32 nem exFAT (a guarda
    /// do pendrive já recusa esses antes de chegar aqui).
    #[must_use]
    pub fn accepts(&self, fs: Fs) -> bool {
        self.filesystems.contains(&fs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(id: &str) -> &'static Profile {
        find(id).unwrap_or_else(|| panic!("perfil {id}"))
    }

    #[test]
    fn table_loads_and_ids_are_unique() {
        let all = profiles();
        assert_eq!(all[0].id, "todos");
        assert_eq!(all.len(), 9);
        let mut ids: Vec<_> = all.iter().map(|x| x.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), all.len());
        // O mínimo comum nunca é mais permissivo que um modelo.
        let min = &all[0];
        for m in &all[1..] {
            assert!(min.codecs.iter().all(|c| m.codecs.contains(c)), "{}", m.id);
            assert!(min.max_sample_rate <= m.max_sample_rate, "{}", m.id);
            assert!(min.max_bit_depth <= m.max_bit_depth, "{}", m.id);
        }
    }

    #[test]
    fn m4a_with_depth_is_alac() {
        assert_eq!(Codec::detect("m4a", None), Some(Codec::Aac));
        assert_eq!(Codec::detect("m4a", Some(16)), Some(Codec::Alac));
        assert_eq!(Codec::detect("ogg", None), None);
    }

    #[test]
    fn flac_only_on_newer_players() {
        for id in ["cdj-2000", "cdj-2000nxs", "xdj-rx2", "xdj-rr", "todos"] {
            assert_eq!(
                p(id).check("flac", Some(44_100), Some(16)),
                [Problem::Format],
                "{id}"
            );
        }
        for id in ["cdj-2000nxs2", "cdj-3000", "cdj-3000x", "xdj-rx3"] {
            assert!(
                p(id).check("flac", Some(44_100), Some(16)).is_empty(),
                "{id}"
            );
        }
    }

    #[test]
    fn alac_is_not_assumed_on_rx3() {
        assert_eq!(
            p("xdj-rx3").check("m4a", Some(44_100), Some(16)),
            [Problem::Format]
        );
        assert!(
            p("cdj-3000")
                .check("m4a", Some(44_100), Some(16))
                .is_empty()
        );
    }

    #[test]
    fn high_sample_rate_only_on_nxs2_and_3000() {
        assert_eq!(
            p("cdj-2000nxs").check("wav", Some(96_000), Some(24)),
            [Problem::SampleRate]
        );
        assert_eq!(
            p("xdj-rx3").check("flac", Some(88_200), Some(24)),
            [Problem::SampleRate]
        );
        assert!(
            p("cdj-3000x")
                .check("wav", Some(96_000), Some(24))
                .is_empty()
        );
        assert_eq!(
            p("cdj-3000").check("wav", Some(192_000), Some(24)),
            [Problem::SampleRate]
        );
    }

    #[test]
    fn thirty_two_bit_is_flagged_everywhere() {
        for x in profiles() {
            let r = x.check("wav", Some(44_100), Some(32));
            assert_eq!(r, [Problem::BitDepth], "{}", x.id);
        }
    }

    #[test]
    fn lossy_ignores_depth_and_unknown_data_is_not_flagged() {
        assert!(p("todos").check("mp3", Some(44_100), None).is_empty());
        assert!(p("todos").check("wav", None, None).is_empty());
        assert!(p("todos").check("mp3", Some(48_000), Some(32)).is_empty());
    }

    #[test]
    fn ogg_and_unknown_never_play() {
        for x in profiles() {
            assert_eq!(
                x.check("ogg", Some(44_100), None),
                [Problem::Format],
                "{}",
                x.id
            );
            assert_eq!(x.check("wma", None, None), [Problem::Format], "{}", x.id);
        }
    }

    #[test]
    fn exfat_only_where_listed() {
        assert!(!p("cdj-2000").accepts(Fs::Exfat));
        assert!(!p("cdj-2000nxs2").accepts(Fs::Exfat));
        assert!(!p("xdj-rx2").accepts(Fs::Exfat));
        assert!(!p("xdj-rr").accepts(Fs::Exfat));
        assert!(p("cdj-3000x").accepts(Fs::Exfat));
        assert!(p("todos").accepts(Fs::Fat32));
        assert!(!p("todos").accepts(Fs::Exfat));
    }
}
