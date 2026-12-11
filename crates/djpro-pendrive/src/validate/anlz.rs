//! Leitor estrito dos arquivos de análise (`ANLZ0000.DAT/.EXT/.2EX`), direto dos bytes.

use super::Report;
use crate::anlz::Section;
use crate::cues::{ExtendedCueList, LegacyCueList, ListKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Dat,
    Ext,
    Ex2,
}

impl Kind {
    /// Ordem das seções que o Rekordbox grava (conferida nos 4881 arquivos reais).
    fn canonical(self) -> &'static [&'static [u8; 4]] {
        match self {
            Self::Dat => &[
                b"PPTH", b"PVBR", b"PQTZ", b"PWAV", b"PWV2", b"PCOB", b"PCOB",
            ],
            Self::Ext => &[
                b"PPTH", b"PWV3", b"PCOB", b"PCOB", b"PCO2", b"PCO2", b"PWV5", b"PWV4",
                // Opcional: só existe se as frases foram gravadas (spec §14.2.8).
                b"PSSI",
            ],
            Self::Ex2 => &[b"PPTH", b"PWV7", b"PWV6", b"PWVC"],
        }
    }

    /// Seções sem as quais o aparelho não mostra o que a faixa precisa.
    fn required(self) -> &'static [&'static [u8; 4]] {
        match self {
            Self::Dat => &[b"PPTH", b"PQTZ", b"PWAV", b"PCOB"],
            Self::Ext => &[b"PPTH", b"PWV3", b"PCOB", b"PCO2"],
            Self::Ex2 => &[b"PPTH"],
        }
    }
}

/// Resumo de uma seção, para a comparação com o pendrive de controle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SectionInfo {
    pub fourcc: [u8; 4],
    pub header_len: usize,
    pub payload_len: usize,
}

#[derive(Debug, Default)]
pub(super) struct TrackAnlz {
    pub dat: Option<Vec<SectionInfo>>,
    pub ext: Option<Vec<SectionInfo>>,
    pub ex2: Option<Vec<SectionInfo>>,
}

impl TrackAnlz {
    pub(super) fn set(&mut self, kind: Kind, v: Option<Vec<SectionInfo>>) {
        match kind {
            Kind::Dat => self.dat = v,
            Kind::Ext => self.ext = v,
            Kind::Ex2 => self.ex2 = v,
        }
    }
}

fn be32(b: &[u8], at: usize) -> usize {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

fn be16(b: &[u8], at: usize) -> usize {
    usize::from(u16::from_be_bytes([b[at], b[at + 1]]))
}

/// Tamanho de cabeçalho que o Rekordbox grava em cada seção.
fn expected_header(fourcc: &[u8; 4]) -> Option<usize> {
    Some(match fourcc {
        b"PPTH" | b"PVBR" => 16,
        b"PQTZ" | b"PCOB" | b"PWV3" | b"PWV4" | b"PWV5" | b"PWV7" => 24,
        b"PWAV" | b"PWV2" | b"PCO2" | b"PWV6" => 20,
        b"PWVC" => 14,
        b"PSSI" => 32,
        _ => return None,
    })
}

/// Confere um arquivo. Devolve o resumo das seções se a moldura estava íntegra.
pub(super) fn check(
    bytes: &[u8],
    file: &str,
    kind: Kind,
    audio_path: &str,
    duration_secs: u16,
    r: &mut Report,
) -> Option<Vec<SectionInfo>> {
    if bytes.len() < 28 {
        r.error(
            file,
            "tamanho",
            "pelo menos 28 bytes (cabeçalho)",
            bytes.len(),
        );
        return None;
    }
    if &bytes[..4] != b"PMAI" {
        r.error(
            file,
            "assinatura",
            "PMAI",
            String::from_utf8_lossy(&bytes[..4]),
        );
        return None;
    }
    let len_header = be32(bytes, 4);
    if len_header != 28 {
        r.warn(file, "cabeçalho · tamanho", "28", len_header);
        if len_header < 12 || len_header > bytes.len() {
            r.error(
                file,
                "cabeçalho · tamanho",
                "entre 12 e o tamanho do arquivo",
                len_header,
            );
            return None;
        }
    }
    if be32(bytes, 8) != bytes.len() {
        r.error(
            file,
            "tamanho gravado",
            bytes.len().to_string(),
            be32(bytes, 8),
        );
        return None;
    }
    if len_header == 28 && bytes[12..28] != crate::anlz::AnlzFile::REKORDBOX_HEADER_EXTRA {
        r.warn(
            file,
            "cabeçalho · constante",
            "00000001 00010000 00010000 00000000",
            "outro valor",
        );
    }

    // Moldura: cada seção cabe no arquivo, e as seções somam o arquivo inteiro.
    let mut sections: Vec<Section> = Vec::new();
    let mut at = len_header;
    while at < bytes.len() {
        if at + 12 > bytes.len() {
            r.error(
                file,
                format!("seção em {at:#x}"),
                "pelo menos 12 bytes",
                bytes.len() - at,
            );
            return None;
        }
        let fourcc: [u8; 4] = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
        let (lh, ls) = (be32(bytes, at + 4), be32(bytes, at + 8));
        let name = String::from_utf8_lossy(&fourcc).into_owned();
        if !fourcc.iter().all(u8::is_ascii_alphanumeric) {
            r.error(
                file,
                format!("seção em {at:#x}"),
                "quatro letras (PPTH, PQTZ…)",
                &name,
            );
            return None;
        }
        if lh < 12 || ls < lh || at + ls > bytes.len() {
            r.error(
                file,
                format!("seção {name} em {at:#x}"),
                "12 ≤ cabeçalho ≤ seção ≤ resto do arquivo",
                format!("cabeçalho {lh}, seção {ls}, restam {}", bytes.len() - at),
            );
            return None;
        }
        sections.push(Section {
            fourcc,
            header_extra: bytes[at + 12..at + lh].to_vec(),
            payload: bytes[at + lh..at + ls].to_vec(),
        });
        at += ls;
    }

    let info: Vec<SectionInfo> = sections
        .iter()
        .map(|s| SectionInfo {
            fourcc: s.fourcc,
            header_len: s.header_extra.len() + 12,
            payload_len: s.payload.len(),
        })
        .collect();

    check_order(file, kind, &sections, r);
    let duration_ms = u64::from(duration_secs) * 1000;
    for s in &sections {
        check_section(file, kind, s, audio_path, duration_ms, r);
    }
    check_counts(file, &sections, r);
    Some(info)
}

fn check_order(file: &str, kind: Kind, sections: &[Section], r: &mut Report) {
    let canon = kind.canonical();
    for need in kind.required() {
        if !sections.iter().any(|s| &s.fourcc == *need) {
            r.error(
                file,
                format!("seção {}", String::from_utf8_lossy(*need)),
                "presente",
                "ausente",
            );
        }
    }
    // Cada seção conhecida deve vir na ordem canônica (as repetidas, na ordem das ocorrências).
    let mut cursor = 0;
    for s in sections {
        let Some(p) = canon[cursor..].iter().position(|c| **c == s.fourcc) else {
            if canon.iter().any(|c| **c == s.fourcc) {
                r.warn(
                    file,
                    format!("seção {}", s.name()),
                    format!(
                        "na ordem {}",
                        canon
                            .iter()
                            .map(|c| String::from_utf8_lossy(*c).into_owned())
                            .collect::<Vec<_>>()
                            .join(" ")
                    ),
                    "fora de ordem ou repetida a mais",
                );
            }
            continue;
        };
        cursor += p + 1;
    }
}

fn check_section(
    file: &str,
    kind: Kind,
    s: &Section,
    audio_path: &str,
    duration_ms: u64,
    r: &mut Report,
) {
    let name = s.name();
    let f = |what: &str| format!("seção {name} · {what}");
    let h = &s.header_extra;
    let p = &s.payload;
    if let Some(want) = expected_header(&s.fourcc)
        && h.len() + 12 != want
    {
        r.error(
            file,
            f("tamanho do cabeçalho"),
            want.to_string(),
            h.len() + 12,
        );
        return;
    }
    // Seções de entradas de tamanho fixo: `tamanho da entrada` e `quantidade` no cabeçalho.
    let entries = |len_entry: usize,
                   count: usize,
                   want_len: usize,
                   want_count: Option<usize>,
                   r: &mut Report| {
        if len_entry * count != p.len() {
            r.error(
                file,
                f("carga"),
                format!("{len_entry} × {count} = {} bytes", len_entry * count),
                p.len(),
            );
        } else if len_entry != want_len {
            r.warn(
                file,
                f("tamanho da entrada"),
                want_len.to_string(),
                len_entry,
            );
        }
        if let Some(w) = want_count
            && count != w
        {
            r.warn(file, f("quantidade de entradas"), w.to_string(), count);
        }
    };
    match &s.fourcc {
        b"PPTH" => {
            if be32(h, 0) != p.len()
                || !p.len().is_multiple_of(2)
                || p.len() < 2
                || p[p.len() - 2..] != [0, 0]
            {
                r.error(
                    file,
                    f("caminho"),
                    "tamanho igual à carga, UTF-16 terminado em NUL",
                    format!("tamanho {} · carga {}", be32(h, 0), p.len()),
                );
            } else if let Ok(Some(path)) = s.path()
                && path != audio_path
            {
                r.error(file, f("caminho do áudio"), audio_path, path);
            } else if s.path().is_err() {
                r.error(file, f("caminho"), "UTF-16 válido", "inválido");
            }
        }
        b"PVBR" => {
            if p.len() != 1604 {
                r.warn(file, f("carga"), "1604 bytes", p.len());
            }
        }
        b"PQTZ" => check_grid(file, s, duration_ms, r),
        b"PWAV" | b"PWV2" => {
            let want = if &s.fourcc == b"PWAV" { 400 } else { 100 };
            if be32(h, 0) != p.len() {
                r.error(file, f("tamanho da carga"), p.len().to_string(), be32(h, 0));
            } else if p.len() != want {
                r.warn(file, f("carga"), format!("{want} bytes"), p.len());
            }
        }
        b"PWV3" => entries(be32(h, 0), be32(h, 4), 1, None, r),
        b"PWV5" => entries(be32(h, 0), be32(h, 4), 2, None, r),
        b"PWV7" => entries(be32(h, 0), be32(h, 4), 3, None, r),
        b"PWV4" => entries(be32(h, 0), be32(h, 4), 6, Some(1200), r),
        b"PWV6" => entries(be32(h, 0), be32(h, 4), 3, Some(1200), r),
        b"PCOB" => check_legacy_cues(file, kind, s, duration_ms, r),
        b"PCO2" => check_extended_cues(file, kind, s, duration_ms, r),
        b"PSSI" => check_phrases(file, s, duration_ms, r),
        _ => {}
    }
}

/// Frases (`PSSI`): a seção se lê (embaralhada ou não) e as frases são sensatas: índices de 1 em
/// diante, batidas crescentes, todas antes do fim.
fn check_phrases(file: &str, s: &Section, duration_ms: u64, r: &mut Report) {
    let f = |what: &str| format!("seção PSSI · {what}");
    let Ok(st) = crate::phrases::SongStructure::from_section(s) else {
        r.error(
            file,
            f("conteúdo"),
            "legível (cabeçalho, humor, entradas)",
            "ilegível",
        );
        return;
    };
    if st.entries.is_empty() {
        r.error(file, f("entradas"), "pelo menos uma frase", 0);
    }
    let mut prev = 0u16;
    for (i, e) in st.entries.iter().enumerate() {
        if usize::from(e.index) != i + 1 {
            r.error(file, f("índice"), (i + 1).to_string(), e.index);
        }
        if e.beat == 0 || e.beat <= prev || e.beat >= st.end_beat {
            r.error(
                file,
                f("batida"),
                format!("de 1 até antes de {}, crescente (após {prev})", st.end_beat),
                e.beat,
            );
        }
        if !(1..=6).contains(&e.kind) || e.kind == 4 {
            r.warn(file, f("tipo"), "1, 2, 3, 5 ou 6 (humor alto)", e.kind);
        }
        prev = e.beat;
    }
    // Mais batidas que a música comporta (a 300 BPM, uma a cada 200 ms) é sinal de grade errada.
    if duration_ms > 0 && u64::from(st.end_beat) > duration_ms / 200 + 8 {
        r.warn(
            file,
            f("fim"),
            format!("até {} batidas", duration_ms / 200),
            st.end_beat,
        );
    }
}

fn check_grid(file: &str, s: &Section, duration_ms: u64, r: &mut Report) {
    let (h, p) = (&s.header_extra, &s.payload);
    if be32(h, 8) * 8 != p.len() {
        r.error(
            file,
            "seção PQTZ · quantidade de batidas",
            (p.len() / 8).to_string(),
            be32(h, 8),
        );
        return;
    }
    let (mut prev_ms, mut prev_num) = (0usize, 0usize);
    for (i, b) in p.as_chunks::<8>().0.iter().enumerate() {
        let (num, tempo, ms) = (be16(b, 0), be16(b, 2), be32(b, 4));
        let at = format!("seção PQTZ · batida {}", i + 1);
        if !(1..=4).contains(&num) {
            r.error(file, &at, "número de 1 a 4", num);
        } else if i > 0 && num != prev_num % 4 + 1 {
            r.warn(
                file,
                &at,
                format!("{} (contagem em sequência)", prev_num % 4 + 1),
                num,
            );
        }
        if tempo == 0 {
            r.error(file, &at, "BPM × 100 maior que zero", 0);
        }
        if i > 0 && ms < prev_ms {
            r.error(
                file,
                &at,
                format!("instante ≥ {prev_ms} ms (batidas em ordem)"),
                format!("{ms} ms"),
            );
        }
        prev_ms = ms;
        prev_num = num;
    }
    // Grade que passa muito do fim da faixa lê fora do áudio (só se a duração é conhecida).
    if duration_ms > 0 && prev_ms as u64 > duration_ms + 2000 {
        r.warn(
            file,
            "seção PQTZ · última batida",
            format!("até {} ms (fim da faixa)", duration_ms + 2000),
            format!("{prev_ms} ms"),
        );
    }
}

fn check_cue_ranges(
    file: &str,
    sect: &str,
    cues: &[crate::cues::Cue],
    kind: ListKind,
    max_slot: u8,
    duration_ms: u64,
    r: &mut Report,
) {
    let mut seen = std::collections::BTreeSet::new();
    for (i, c) in cues.iter().enumerate() {
        let at = format!("seção {sect} · cue {}", i + 1);
        match kind {
            ListKind::Memory if c.slot != 0 => {
                r.error(file, &at, "slot 0 (lista de memória)", c.slot);
            }
            ListKind::Hot if c.slot == 0 || c.slot > max_slot => {
                r.error(file, &at, format!("hot cue de 1 a {max_slot}"), c.slot);
            }
            ListKind::Hot if !seen.insert(c.slot) => {
                r.error(file, &at, "slot único", format!("{} repetido", c.slot));
            }
            _ => {}
        }
        if let Some(end) = c.end_ms
            && end < c.start_ms
        {
            r.error(
                file,
                &at,
                "fim do loop depois do início",
                format!("{} → {end} ms", c.start_ms),
            );
        }
        if duration_ms > 0 && u64::from(c.start_ms) > duration_ms + 2000 {
            r.warn(
                file,
                &at,
                format!("dentro da faixa (até {duration_ms} ms)"),
                format!("{} ms", c.start_ms),
            );
        }
    }
}

fn check_legacy_cues(file: &str, kind: Kind, s: &Section, duration_ms: u64, r: &mut Report) {
    let (h, p) = (&s.header_extra, &s.payload);
    // Moldura própria: `PCPT` com tamanho de cabeçalho e de entrada coerentes.
    let count = be16(h, 6);
    let mut at = 0;
    let mut n = 0;
    while at < p.len() {
        if p.len() - at < 12
            || &p[at..at + 4] != b"PCPT"
            || be32(p, at + 8) < be32(p, at + 4)
            || at + be32(p, at + 8) > p.len()
            || be32(p, at + 8) == 0
        {
            r.error(
                file,
                "seção PCOB · entrada",
                "PCPT com tamanho que cabe na carga",
                format!("em {at}"),
            );
            return;
        }
        at += be32(p, at + 8);
        n += 1;
    }
    if n != count {
        r.error(
            file,
            "seção PCOB · quantidade de cues",
            n.to_string(),
            count,
        );
    }
    match LegacyCueList::from_section(s) {
        Ok(l) => check_cue_ranges(
            file,
            "PCOB",
            &l.cues,
            l.kind,
            if kind == Kind::Dat { 3 } else { 16 },
            duration_ms,
            r,
        ),
        Err(e) => r.error(file, "seção PCOB", "cues legíveis", e),
    }
}

fn check_extended_cues(file: &str, kind: Kind, s: &Section, duration_ms: u64, r: &mut Report) {
    let (h, p) = (&s.header_extra, &s.payload);
    let count = be16(h, 4);
    let mut at = 0;
    let mut n = 0;
    while at < p.len() {
        if p.len() - at < 12
            || &p[at..at + 4] != b"PCP2"
            || be32(p, at + 8) < be32(p, at + 4)
            || at + be32(p, at + 8) > p.len()
            || be32(p, at + 8) == 0
        {
            r.error(
                file,
                "seção PCO2 · entrada",
                "PCP2 com tamanho que cabe na carga",
                format!("em {at}"),
            );
            return;
        }
        at += be32(p, at + 8);
        n += 1;
    }
    if n != count {
        r.error(
            file,
            "seção PCO2 · quantidade de cues",
            n.to_string(),
            count,
        );
    }
    match ExtendedCueList::from_section(s) {
        Ok(l) => check_cue_ranges(file, "PCO2", &l.cues, l.kind, 16, duration_ms, r),
        Err(e) => r.error(file, "seção PCO2", "cues legíveis", e),
    }
    let _ = kind;
}

/// As três ondas coloridas da mesma faixa têm de ter a mesma quantidade de pontos.
fn check_counts(file: &str, sections: &[Section], r: &mut Report) {
    let counts: Vec<(String, usize)> = sections
        .iter()
        .filter(|s| matches!(&s.fourcc, b"PWV3" | b"PWV5" | b"PWV7") && s.header_extra.len() >= 8)
        .map(|s| (s.name(), be32(&s.header_extra, 4)))
        .collect();
    if counts.windows(2).any(|w| w[0].1 != w[1].1) {
        r.warn(
            file,
            "ondas PWV3/PWV5/PWV7 · quantidade de pontos",
            "igual nas três",
            format!("{counts:?}"),
        );
    }
}
