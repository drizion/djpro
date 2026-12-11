//! Arquivos de configuração do aparelho (`MYSETTING.DAT`, `MYSETTING2.DAT`, `DJMMYSETTING.DAT` e
//! `DEVSETTING.DAT`), na pasta `PIONEER/` do pendrive (issue #89, etapa 1).
//!
//! Esta etapa só **confere e repassa**: um arquivo só é aceito se o cabeçalho, o tamanho e o CRC
//! batem, e os bytes seguem **idênticos** ao original (nada é reescrito, nem os bytes que não
//! conhecemos). Entender as opções e editá-las é de etapas seguintes, depois do teste em hardware.
//!
//! Estrutura (descrita pela comunidade; o código aqui é próprio e **não foi conferido contra
//! arquivos reais**: por isso, na dúvida, o arquivo é recusado):
//!
//! ```text
//! 0   u32 LE  tamanho dos textos do cabeçalho (96)
//! 4   96 B    marca, programa e versão (3 textos de 32 bytes)
//! 100 u32 LE  tamanho do corpo
//! 104 corpo   32 (DEVSETTING), 40 (MYSETTING e MYSETTING2) ou 52 (DJMMYSETTING) bytes
//! ..  u16 LE  CRC16 XMODEM
//! ..  u16     sobra do rodapé (preservada, não conferida)
//! ```
//!
//! O CRC cobre só o corpo, exceto no `DJMMYSETTING.DAT`, em que cobre tudo antes do rodapé.

/// Tamanho do cabeçalho: 4 + 96 + 4 bytes.
const HEADER_LEN: usize = 104;
/// Valor esperado do primeiro campo (tamanho dos três textos).
const STRINGS_LEN: u32 = 96;
/// Rodapé: CRC (2 bytes) + 2 bytes que só preservamos.
const FOOTER_LEN: usize = 4;

/// Os quatro arquivos de configuração.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SettingsKind {
    MySetting,
    MySetting2,
    DjmMySetting,
    DevSetting,
}

impl SettingsKind {
    pub const ALL: [Self; 4] = [
        Self::MySetting,
        Self::MySetting2,
        Self::DjmMySetting,
        Self::DevSetting,
    ];

    /// Nome do arquivo no pendrive.
    #[must_use]
    pub const fn file_name(self) -> &'static str {
        match self {
            Self::MySetting => "MYSETTING.DAT",
            Self::MySetting2 => "MYSETTING2.DAT",
            Self::DjmMySetting => "DJMMYSETTING.DAT",
            Self::DevSetting => "DEVSETTING.DAT",
        }
    }

    /// Tamanho do corpo.
    #[must_use]
    pub const fn body_len(self) -> usize {
        match self {
            Self::DevSetting => 32,
            Self::MySetting | Self::MySetting2 => 40,
            Self::DjmMySetting => 52,
        }
    }

    /// Qual arquivo tem esse nome (sem diferenciar maiúsculas).
    #[must_use]
    pub fn from_file_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|k| k.file_name().eq_ignore_ascii_case(name))
    }

    /// Onde o CRC começa (o `DJMMYSETTING.DAT` o calcula desde o início do arquivo).
    const fn crc_start(self) -> usize {
        match self {
            Self::DjmMySetting => 0,
            _ => HEADER_LEN,
        }
    }

    /// Tamanho total esperado do arquivo.
    #[must_use]
    pub const fn file_len(self) -> usize {
        HEADER_LEN + self.body_len() + FOOTER_LEN
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SettingsError {
    #[error("{0}: tamanho {1} bytes, o esperado é {2}")]
    Size(&'static str, usize, usize),
    #[error("{0}: cabeçalho inválido ({1})")]
    Header(&'static str, &'static str),
    #[error("{0}: CRC {1:#06x} no arquivo, mas o conteúdo dá {2:#06x}")]
    Crc(&'static str, u16, u16),
    #[error("{0}: a posição {1} está fora do corpo")]
    OutOfBody(&'static str, usize),
    #[error("{0}: nome de arquivo desconhecido")]
    UnknownName(String),
    #[error("{0}: repetido")]
    Duplicate(&'static str),
    #[error("nenhum arquivo de configuração")]
    Empty,
}

impl SettingsError {
    /// Código estável para a UI (`erro-<código>`).
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Size(..) => "settings-size",
            Self::Header(..) => "settings-header",
            Self::Crc(..) => "settings-crc",
            Self::OutOfBody(..) => "settings-offset",
            Self::UnknownName(_) => "settings-name",
            Self::Duplicate(_) => "settings-duplicate",
            Self::Empty => "settings-empty",
        }
    }
}

/// CRC16 XMODEM (polinômio `0x1021`, início em zero, sem inversão de bits).
#[must_use]
pub fn crc16_xmodem(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &b in data {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 == 0 {
                crc << 1
            } else {
                (crc << 1) ^ 0x1021
            };
        }
    }
    crc
}

/// Um arquivo de configuração que passou na conferência. Os bytes são os originais.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsFile {
    kind: SettingsKind,
    bytes: Vec<u8>,
}

impl SettingsFile {
    /// Confere cabeçalho, tamanho e CRC.
    ///
    /// # Errors
    ///
    /// Se qualquer item não bater; nada é corrigido.
    pub fn validate(kind: SettingsKind, bytes: Vec<u8>) -> Result<Self, SettingsError> {
        let name = kind.file_name();
        if bytes.len() != kind.file_len() {
            return Err(SettingsError::Size(name, bytes.len(), kind.file_len()));
        }
        let word = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        if word(0) != STRINGS_LEN {
            return Err(SettingsError::Header(name, "tamanho dos textos"));
        }
        if usize::try_from(word(HEADER_LEN - 4)).ok() != Some(kind.body_len()) {
            return Err(SettingsError::Header(name, "tamanho do corpo"));
        }
        let footer = bytes.len() - FOOTER_LEN;
        let stored = u16::from_le_bytes([bytes[footer], bytes[footer + 1]]);
        let actual = crc16_xmodem(&bytes[kind.crc_start()..footer]);
        if stored != actual {
            return Err(SettingsError::Crc(name, stored, actual));
        }
        Ok(Self { kind, bytes })
    }

    /// O corpo (as opções), sem cabeçalho nem rodapé.
    #[must_use]
    pub fn body(&self) -> &[u8] {
        &self.bytes[HEADER_LEN..HEADER_LEN + self.kind.body_len()]
    }

    /// Cada byte do corpo como uma opção, com um aviso para o que não conhecemos.
    ///
    /// **Ainda sem nomes**: o que cada posição significa não foi conferido em aparelho, então nada
    /// é traduzido para linguagem simples (inventar um nome seria pior que mostrar o byte). A
    /// tabela [`KNOWN_FIELDS`] fica vazia até o teste de 14/12; o que não está nela vem como
    /// [`OptionState::Unknown`] ou, se o valor foge do padrão `0x80`/`0x81`, [`OptionState::Odd`].
    #[must_use]
    pub fn options(&self) -> Vec<SettingOption> {
        self.body()
            .iter()
            .enumerate()
            .map(|(offset, &value)| {
                let name = KNOWN_FIELDS
                    .iter()
                    .find(|(k, o, _)| *k == self.kind && *o == offset)
                    .map(|(_, _, n)| *n);
                let state = if name.is_some() {
                    OptionState::Known
                } else if value == 0 || value == 0x80 || value == 0x81 {
                    OptionState::Unknown
                } else {
                    OptionState::Odd
                };
                SettingOption {
                    offset,
                    value,
                    name,
                    state,
                }
            })
            .collect()
    }

    /// Devolve uma cópia com só as posições indicadas trocadas: o cabeçalho, o rodapé e todos os
    /// outros bytes do corpo (inclusive os que não conhecemos) ficam como estavam, e o CRC é
    /// recalculado pelo intervalo certo do arquivo. O resultado é conferido de novo antes de sair,
    /// então um arquivo que não passaria na conferência nunca é devolvido.
    ///
    /// **Não validado em aparelho**: não sabemos se o player aplica o que o pendrive traz.
    ///
    /// # Errors
    ///
    /// Posição fora do corpo, ou resultado que não confere.
    pub fn with_changes(&self, changes: &[(usize, u8)]) -> Result<Self, SettingsError> {
        let mut bytes = self.bytes.clone();
        for &(offset, value) in changes {
            if offset >= self.kind.body_len() {
                return Err(SettingsError::OutOfBody(self.kind.file_name(), offset));
            }
            bytes[HEADER_LEN + offset] = value;
        }
        let footer = bytes.len() - FOOTER_LEN;
        let crc = crc16_xmodem(&bytes[self.kind.crc_start()..footer]);
        bytes[footer..footer + 2].copy_from_slice(&crc.to_le_bytes());
        Self::validate(self.kind, bytes)
    }

    #[must_use]
    pub const fn kind(&self) -> SettingsKind {
        self.kind
    }

    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

/// Posições conhecidas do corpo: `(arquivo, posição, chave de tradução)`. Vazia até o teste em
/// hardware; ver [`SettingsFile::options`].
pub const KNOWN_FIELDS: [(SettingsKind, usize, &str); 0] = [];

/// Situação de uma opção na leitura.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionState {
    /// Posição conhecida (tem nome).
    Known,
    /// Posição sem nome, mas com valor no padrão (`0`, `0x80` ou `0x81`).
    Unknown,
    /// Posição sem nome e valor fora do padrão: pede atenção.
    Odd,
}

/// Uma opção (um byte do corpo) lida do arquivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingOption {
    /// Posição dentro do corpo.
    pub offset: usize,
    pub value: u8,
    pub name: Option<&'static str>,
    pub state: OptionState,
}

/// O conjunto de arquivos de uma exportação: pelo menos um, todos conferidos, sem repetição.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeviceSettings {
    files: Vec<SettingsFile>,
}

impl DeviceSettings {
    /// Confere cada `(nome, bytes)`. Basta **um** arquivo inválido para recusar tudo, para nunca
    /// levar ao pendrive um conjunto pela metade que o aparelho leria de forma errada.
    ///
    /// # Errors
    ///
    /// Nome desconhecido, arquivo repetido, lista vazia ou arquivo que não confere.
    pub fn from_files(files: Vec<(String, Vec<u8>)>) -> Result<Self, SettingsError> {
        let mut out: Vec<SettingsFile> = Vec::new();
        for (name, bytes) in files {
            let kind =
                SettingsKind::from_file_name(&name).ok_or(SettingsError::UnknownName(name))?;
            if out.iter().any(|f| f.kind == kind) {
                return Err(SettingsError::Duplicate(kind.file_name()));
            }
            out.push(SettingsFile::validate(kind, bytes)?);
        }
        if out.is_empty() {
            return Err(SettingsError::Empty);
        }
        out.sort_by_key(|f| f.kind);
        Ok(Self { files: out })
    }

    #[must_use]
    pub fn files(&self) -> &[SettingsFile] {
        &self.files
    }

    /// Quais dos quatro arquivos não estão no conjunto.
    #[must_use]
    pub fn missing(&self) -> Vec<SettingsKind> {
        SettingsKind::ALL
            .into_iter()
            .filter(|k| self.files.iter().all(|f| f.kind != *k))
            .collect()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;

    /// Monta um arquivo sintético válido (só para teste; não é uma exportação real).
    pub(crate) fn build(kind: SettingsKind, body_fill: u8) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&STRINGS_LEN.to_le_bytes());
        let mut texts = [0u8; 96];
        texts[..7].copy_from_slice(b"PIONEER");
        b.extend_from_slice(&texts);
        b.extend_from_slice(&u32::try_from(kind.body_len()).unwrap().to_le_bytes());
        b.extend(std::iter::repeat_n(body_fill, kind.body_len()));
        let crc = crc16_xmodem(&b[kind.crc_start()..]);
        b.extend_from_slice(&crc.to_le_bytes());
        b.extend_from_slice(&[0, 0]);
        b
    }

    #[test]
    fn crc_xmodem_tem_o_valor_de_referencia() {
        assert_eq!(crc16_xmodem(b"123456789"), 0x31C3);
        assert_eq!(crc16_xmodem(&[]), 0);
    }

    #[test]
    fn aceita_os_quatro_e_mantem_os_bytes() {
        for kind in SettingsKind::ALL {
            let bytes = build(kind, 0x81);
            let ok = SettingsFile::validate(kind, bytes.clone()).unwrap();
            assert_eq!(ok.bytes(), bytes);
            assert_eq!(bytes.len(), kind.file_len());
        }
    }

    #[test]
    fn crc_do_djm_cobre_o_cabecalho_e_o_dos_outros_nao() {
        let mut b = build(SettingsKind::DjmMySetting, 0x80);
        b[10] ^= 1; // texto do cabeçalho
        assert!(matches!(
            SettingsFile::validate(SettingsKind::DjmMySetting, b),
            Err(SettingsError::Crc(..))
        ));
        let mut b = build(SettingsKind::MySetting, 0x80);
        b[10] ^= 1;
        assert!(SettingsFile::validate(SettingsKind::MySetting, b).is_ok());
    }

    #[test]
    fn recusa_corpo_alterado_tamanho_errado_e_cabecalho_errado() {
        let mut b = build(SettingsKind::DevSetting, 0x80);
        b[HEADER_LEN] ^= 1;
        assert!(matches!(
            SettingsFile::validate(SettingsKind::DevSetting, b),
            Err(SettingsError::Crc(..))
        ));
        let mut b = build(SettingsKind::DevSetting, 0x80);
        b.pop();
        assert!(matches!(
            SettingsFile::validate(SettingsKind::DevSetting, b),
            Err(SettingsError::Size(..))
        ));
        let mut b = build(SettingsKind::MySetting, 0x80);
        b[0] = 7;
        assert!(matches!(
            SettingsFile::validate(SettingsKind::MySetting, b),
            Err(SettingsError::Header(..))
        ));
        // MYSETTING com o corpo de 32 bytes do DEVSETTING.
        let b = build(SettingsKind::DevSetting, 0x80);
        assert!(SettingsFile::validate(SettingsKind::MySetting, b).is_err());
    }

    #[test]
    fn leitura_marca_o_que_nao_conhece() {
        let mut b = build(SettingsKind::MySetting, 0x81);
        b[HEADER_LEN + 3] = 0x55;
        let crc = crc16_xmodem(&b[HEADER_LEN..b.len() - FOOTER_LEN]);
        let n = b.len();
        b[n - 4..n - 2].copy_from_slice(&crc.to_le_bytes());
        let f = SettingsFile::validate(SettingsKind::MySetting, b).unwrap();
        let o = f.options();
        assert_eq!(o.len(), 40);
        assert_eq!(o[0].state, OptionState::Unknown);
        assert_eq!((o[3].value, o[3].state), (0x55, OptionState::Odd));
        assert!(o.iter().all(|x| x.name.is_none()));
    }

    #[test]
    fn edicao_muda_so_o_pedido_e_recalcula_o_crc() {
        for kind in SettingsKind::ALL {
            let orig = SettingsFile::validate(kind, build(kind, 0x80)).unwrap();
            let novo = orig.with_changes(&[(2, 0x81)]).unwrap();
            let (a, b) = (orig.bytes(), novo.bytes());
            let footer = a.len() - FOOTER_LEN;
            let diff: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
            // o byte editado e os 2 do CRC; o resto (cabeçalho, sobra do rodapé) é idêntico
            assert_eq!(diff, [HEADER_LEN + 2, footer, footer + 1].to_vec());
            assert_eq!(novo.body()[2], 0x81);
        }
    }

    #[test]
    fn edicao_sem_mudanca_devolve_o_mesmo_arquivo_e_recusa_fora_do_corpo() {
        let f = SettingsFile::validate(
            SettingsKind::DevSetting,
            build(SettingsKind::DevSetting, 0x81),
        )
        .unwrap();
        assert_eq!(f.with_changes(&[]).unwrap(), f);
        assert_eq!(
            f.with_changes(&[(32, 1)]).unwrap_err().code(),
            "settings-offset"
        );
    }

    #[test]
    fn conjunto_recusa_tudo_se_um_falhar() {
        let bom = (
            "mysetting.dat".to_owned(),
            build(SettingsKind::MySetting, 0x81),
        );
        let mut ruim = build(SettingsKind::DevSetting, 0x80);
        ruim[HEADER_LEN] ^= 1;
        let r = DeviceSettings::from_files(vec![bom.clone(), ("DEVSETTING.DAT".into(), ruim)]);
        assert!(matches!(r, Err(SettingsError::Crc(..))));
        let set = DeviceSettings::from_files(vec![bom.clone()]).unwrap();
        assert_eq!(set.files().len(), 1);
        assert_eq!(set.missing().len(), 3);
        assert_eq!(
            DeviceSettings::from_files(vec![bom.clone(), bom])
                .unwrap_err()
                .code(),
            "settings-duplicate"
        );
        assert_eq!(
            DeviceSettings::from_files(vec![]).unwrap_err(),
            SettingsError::Empty
        );
        assert_eq!(
            DeviceSettings::from_files(vec![("x.dat".into(), vec![])])
                .unwrap_err()
                .code(),
            "settings-name"
        );
    }
}
