//! Leitor estrito do `export.pdb`: lê as páginas direto dos bytes, sem passar por
//! [`crate::pdb::file::PdbFile`].

use std::collections::{BTreeMap, BTreeSet};

use super::Report;
use crate::model::{CONTENT_LINK, KEYS};
use crate::pdb::library::{ReadLibrary, read_export_pdb};
use crate::pdb::rows::{self, Track, table};

const HEADER: usize = 0x28;
const GROUP: usize = 0x24;
/// "Sem página" no corpo da página de índice.
const NO_PAGE: u32 = 0x03ff_ffff;

/// Tipos de tabela que um export do Rekordbox 7 traz.
const KNOWN_TABLES: [u32; 20] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19,
];

/// Uma linha como o aparelho a leria.
#[derive(Debug, Clone)]
pub(super) struct RawRow {
    pub page: u32,
    /// Posição no índice da página.
    pub pos: usize,
    pub bytes: Vec<u8>,
}

/// O que sobrou da leitura estrita, para as outras camadas.
#[derive(Debug)]
pub(super) struct PdbCheck {
    pub page_size: usize,
    /// Tipos de tabela na ordem do cabeçalho.
    pub table_order: Vec<u32>,
    pub tables: BTreeMap<u32, Vec<RawRow>>,
    pub tracks: Vec<Track>,
    /// Leitura tolerante, para comparar com o `exportLibrary.db`.
    pub library: Option<ReadLibrary>,
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Confere o arquivo todo. `None` só se não deu para nem achar as tabelas.
pub(super) fn check(bytes: &[u8], file: &str, r: &mut Report) -> Option<PdbCheck> {
    if bytes.len() < 28 {
        r.error(
            file,
            "tamanho do arquivo",
            "pelo menos 28 bytes (cabeçalho)",
            bytes.len(),
        );
        return None;
    }
    if u32_at(bytes, 0) != 0 {
        r.warn(file, "cabeçalho · 0x00", "0", u32_at(bytes, 0));
    }
    let raw_size = u32_at(bytes, 4);
    if !(512..=65_536).contains(&raw_size) || !raw_size.is_power_of_two() {
        r.error(
            file,
            "cabeçalho · tamanho da página",
            "potência de 2 entre 512 e 65536",
            raw_size,
        );
        return None;
    }
    let page_size = raw_size as usize;
    if page_size != 4096 {
        r.warn(
            file,
            "cabeçalho · tamanho da página",
            "4096 (o que o Rekordbox grava)",
            page_size,
        );
    }
    if !bytes.len().is_multiple_of(page_size) {
        r.error(
            file,
            "tamanho do arquivo",
            format!("múltiplo de {page_size}"),
            bytes.len(),
        );
    }
    let total_pages = bytes.len() / page_size;
    let n_tables = u32_at(bytes, 8) as usize;
    if n_tables == 0 || 28 + n_tables * 16 > page_size {
        r.error(
            file,
            "cabeçalho · número de tabelas",
            "de 1 até caber na página 0",
            n_tables,
        );
        return None;
    }
    // `next_unused_page` pode passar do fim do arquivo (páginas reservadas): não é erro.
    let next_unused = u32_at(bytes, 12) as usize;
    let file_sequence = u32_at(bytes, 20);
    if u32_at(bytes, 24) != 0 {
        r.warn(file, "cabeçalho · 0x18", "0", u32_at(bytes, 24));
    }

    let mut check = PdbCheck {
        page_size,
        table_order: Vec::new(),
        tables: BTreeMap::new(),
        tracks: Vec::new(),
        library: None,
    };
    let mut claimed: BTreeMap<usize, u32> = BTreeMap::new();
    claimed.insert(0, u32::MAX);
    for i in 0..n_tables {
        let at = 28 + i * 16;
        let candidate = u32_at(bytes, at + 4) as usize;
        let (ty, first, last) = (
            u32_at(bytes, at),
            u32_at(bytes, at + 8) as usize,
            u32_at(bytes, at + 12) as usize,
        );
        let tfile = format!("{file} · tabela {ty}");
        if !KNOWN_TABLES.contains(&ty) {
            r.warn(&tfile, "tipo", "um dos tipos do Rekordbox 7", ty);
        }
        if check.table_order.contains(&ty) {
            r.error(&tfile, "tipo", "aparecer uma vez no cabeçalho", "repetido");
            continue;
        }
        check.table_order.push(ty);
        // A "candidata" é a página que a tabela reserva para crescer; pode estar vazia.
        claimed.entry(candidate).or_insert(ty);
        let rows = walk_chain(
            bytes,
            page_size,
            total_pages,
            ty,
            (first, last),
            file_sequence,
            &mut claimed,
            &tfile,
            r,
        );
        check.tables.insert(ty, rows);
    }
    r.stats.pdb_pages = total_pages;
    for p in 1..total_pages {
        if !claimed.contains_key(&p) && p < next_unused.max(1) {
            // Página solta: o Rekordbox reserva páginas "candidatas" vazias, então só avisa.
            r.warn(
                file,
                format!("página {p}"),
                "pertencer a uma tabela",
                "não pertence a nenhuma",
            );
        }
    }

    check_rows(&mut check, file, r);
    check.library = match read_export_pdb(bytes) {
        Ok(l) => Some(l),
        Err(e) => {
            r.error(
                file,
                "leitura completa",
                "o leitor do DJPro entender o arquivo",
                e,
            );
            None
        }
    };
    Some(check)
}

#[allow(clippy::too_many_arguments)]
fn walk_chain(
    bytes: &[u8],
    page_size: usize,
    total_pages: usize,
    ty: u32,
    (first, last): (usize, usize),
    file_sequence: u32,
    claimed: &mut BTreeMap<usize, u32>,
    tfile: &str,
    r: &mut Report,
) -> Vec<RawRow> {
    let mut rows = Vec::new();
    let mut index = first;
    let mut seen = BTreeSet::new();
    let mut ended = false;
    let mut first_page = true;
    while seen.len() <= total_pages {
        if index >= total_pages {
            r.error(
                tfile,
                "cadeia de páginas",
                format!("página dentro do arquivo (< {total_pages})"),
                index,
            );
            return rows;
        }
        if !seen.insert(index) {
            r.error(
                tfile,
                "cadeia de páginas",
                "sem ciclo",
                format!("a página {index} se repete"),
            );
            return rows;
        }
        if let Some(owner) = claimed.insert(index, ty)
            && owner != ty
        {
            r.error(
                tfile,
                format!("página {index}"),
                "pertencer a uma tabela só",
                format!("também na tabela {owner}"),
            );
        }
        let page = &bytes[index * page_size..(index + 1) * page_size];
        let pfile = format!("{tfile} · página {index}");
        if u32_at(page, 4) as usize != index {
            r.error(
                &pfile,
                "índice gravado na página",
                index.to_string(),
                u32_at(page, 4),
            );
        }
        if u32_at(page, 8) != ty {
            r.error(
                &pfile,
                "tipo gravado na página",
                ty.to_string(),
                u32_at(page, 8),
            );
        }
        if u32_at(page, 0x10) > file_sequence {
            r.warn(
                &pfile,
                "sequência",
                format!("até {file_sequence} (a do arquivo)"),
                u32_at(page, 0x10),
            );
        }
        let flags = page[0x1b];
        let is_index = flags & 0x40 != 0;
        if first_page && !is_index {
            r.warn(
                &pfile,
                "primeira página da tabela",
                "página de índice (flag 0x40); o Rekordbox trata o contrário como arquivo corrompido",
                format!("flag {flags:#04x}"),
            );
        }
        first_page = false;
        if is_index {
            let body = u32_at(page, HEADER);
            if body as usize != index {
                r.warn(&pfile, "corpo do índice", index.to_string(), body);
            }
            let first_data = u32_at(page, HEADER + 4);
            if first_data != NO_PAGE && first_data as usize >= total_pages {
                r.error(
                    &pfile,
                    "primeira página de dados",
                    format!("< {total_pages}"),
                    first_data,
                );
            }
        } else {
            read_data_page(page, index, ty, &pfile, &mut rows, r);
        }
        if index == last {
            ended = true;
            break;
        }
        let next = u32_at(page, 0x0c) as usize;
        if next == index || next == 0 {
            break;
        }
        index = next;
    }
    if !ended {
        r.error(
            tfile,
            "cadeia de páginas",
            format!("chegar à última página ({last})"),
            "a cadeia acaba antes",
        );
    }
    rows
}

fn read_data_page(
    page: &[u8],
    index: usize,
    ty: u32,
    pfile: &str,
    rows: &mut Vec<RawRow>,
    r: &mut Report,
) {
    let page_size = page.len();
    let packed = u32::from(page[0x18]) | u32::from(page[0x19]) << 8 | u32::from(page[0x1a]) << 16;
    let n_offsets = (packed & 0x1fff) as usize;
    let n_rows = ((packed >> 13) & 0x7ff) as usize;
    if n_offsets == 0 {
        if n_rows != 0 {
            r.error(pfile, "linhas da página", "0 (índice vazio)", n_rows);
        }
        return;
    }
    let groups = n_offsets.div_ceil(16);
    let in_last = n_offsets - (groups - 1) * 16;
    let index_start = page_size.saturating_sub((groups - 1) * GROUP + 6 + 2 * (in_last - 1));
    let used = usize::from(u16_at(page, 0x1e));
    let heap_end = HEADER + used;
    if index_start <= HEADER || heap_end > index_start {
        r.error(
            pfile,
            "monte de linhas × índice",
            format!("monte (até {heap_end}) antes do índice (a partir de {index_start})"),
            "se sobrepõem",
        );
        return;
    }
    if n_offsets <= 0xff && n_rows != n_offsets {
        r.warn(
            pfile,
            "linhas presentes no cabeçalho",
            n_offsets.to_string(),
            n_rows,
        );
    }
    // Espaço livre que o Rekordbox grava: página − cabeçalho − usado − 2 por linha − 4 por grupo.
    let free_want = page_size
        .saturating_sub(HEADER)
        .saturating_sub(used.div_ceil(4) * 4)
        .saturating_sub(2 * n_offsets + 4 * groups);
    if usize::from(u16_at(page, 0x1c)) != free_want {
        r.warn(
            pfile,
            "espaço livre (0x1c)",
            free_want.to_string(),
            u16_at(page, 0x1c),
        );
    }

    let mut entries = Vec::with_capacity(n_offsets);
    let mut present_count = 0;
    for i in 0..n_offsets {
        let (g, n) = (i / 16, i % 16);
        let base = page_size - g * GROUP;
        let off = usize::from(u16_at(page, base - (6 + 2 * n)));
        let present = u16_at(page, base - 4) & (1 << n) != 0;
        present_count += usize::from(present);
        entries.push((i, off, present));
    }
    if n_offsets <= 0xff && n_rows == n_offsets && present_count != n_offsets {
        r.warn(
            pfile,
            "máscara de presença",
            format!("{n_offsets} linhas presentes"),
            present_count,
        );
    }
    let mut starts: Vec<usize> = entries.iter().map(|e| e.1).collect();
    starts.sort_unstable();
    for w in starts.windows(2) {
        if w[0] == w[1] {
            r.error(
                pfile,
                "ponteiros das linhas",
                "um deslocamento por linha",
                format!("{} repetido", w[0]),
            );
        }
    }
    for (pos, off, present) in entries {
        if !present {
            continue;
        }
        let begin = HEADER + off;
        if begin >= heap_end {
            r.error(
                pfile,
                format!("linha {pos} · ponteiro"),
                format!("dentro do monte (< {heap_end})"),
                begin,
            );
            continue;
        }
        let end = starts
            .iter()
            .copied()
            .find(|&s| s > off)
            .map_or(heap_end, |s| HEADER + s)
            .min(heap_end);
        if !off.is_multiple_of(4) {
            r.warn(
                pfile,
                format!("linha {pos} · ponteiro"),
                "múltiplo de 4",
                off,
            );
        }
        rows.push(RawRow {
            page: u32::try_from(index).unwrap_or(u32::MAX),
            pos,
            bytes: page[begin..end].to_vec(),
        });
        let _ = ty;
    }
}

fn row_label(ty: u32, row: &RawRow) -> String {
    format!("tabela {ty} · página {} linha {}", row.page, row.pos)
}

/// Verifica um texto `DeviceSQL` em `at`. Devolve o tamanho em bytes.
fn check_string(row: &[u8], at: usize) -> Result<usize, &'static str> {
    let first = *row.get(at).ok_or("ponteiro além do fim da linha")?;
    match first {
        0x40 | 0x90 => {
            if at + 4 > row.len() {
                return Err("cabeçalho de string cortado");
            }
            let len = usize::from(u16::from_le_bytes([row[at + 1], row[at + 2]]));
            if len < 4 || at + len > row.len() {
                return Err("tamanho da string passa do fim da linha");
            }
            if first == 0x90 && !(len - 4).is_multiple_of(2) {
                return Err("string UTF-16 com número ímpar de bytes");
            }
            if first == 0x40 && !row[at + 4..at + len].is_ascii() {
                return Err("string ASCII com byte acima de 0x7f");
            }
            Ok(len)
        }
        n if n % 2 == 1 => {
            let len = usize::from(n - 1) / 2;
            if len == 0 || at + len > row.len() {
                return Err("tamanho da string passa do fim da linha");
            }
            if !row[at + 1..at + len].is_ascii() {
                return Err("string ASCII curta com byte acima de 0x7f");
            }
            Ok(len)
        }
        _ => Err("marcador de string desconhecido"),
    }
}

fn check_rows(c: &mut PdbCheck, file: &str, r: &mut Report) {
    let empty: Vec<RawRow> = Vec::new();
    let rows_of = |c: &PdbCheck, t: u32| c.tables.get(&t).cloned().unwrap_or_else(|| empty.clone());

    for t in [
        table::TRACKS,
        table::ARTISTS,
        table::PLAYLIST_TREE,
        table::PROPERTY,
        table::KEYS,
    ] {
        if !c.tables.contains_key(&t) {
            r.error(file, format!("tabela {t}"), "existir", "ausente");
        }
    }

    // Tabelas simples: ids únicos e não nulos.
    let mut ids: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    let mut named = |t: u32, c: &PdbCheck, r: &mut Report| {
        let set = ids.entry(t).or_default();
        for row in rows_of(c, t) {
            let decoded = match t {
                table::ARTISTS => rows::decode_artist(&row.bytes).map(|a| a.id),
                table::ALBUMS => rows::decode_album(&row.bytes).map(|a| a.id),
                table::KEYS => rows::decode_key(&row.bytes).map(|k| k.id),
                _ => rows::decode_named(&row.bytes).map(|n| n.id),
            };
            match decoded {
                Ok(0) => r.error(file, row_label(t, &row), "id maior que zero", 0),
                Ok(id) => {
                    if !set.insert(id) {
                        r.error(
                            file,
                            row_label(t, &row),
                            "id único na tabela",
                            format!("{id} repetido"),
                        );
                    }
                }
                Err(e) => r.error(file, row_label(t, &row), "linha legível", e),
            }
        }
    };
    for t in [
        table::GENRES,
        table::ARTISTS,
        table::ALBUMS,
        table::LABELS,
        table::KEYS,
        table::ARTWORK,
    ] {
        named(t, c, r);
    }

    // Os 24 tons têm ids fixos (iguais em todas as bibliotecas).
    let valid_keys: BTreeSet<u32> = KEYS.iter().map(|k| k.1).collect();
    if let Some(set) = ids.get(&table::KEYS) {
        for id in set {
            if !valid_keys.contains(id) {
                r.warn(
                    file,
                    format!("tabela 5 · tom {id}"),
                    "um dos 24 ids de tom do Rekordbox",
                    id,
                );
            }
        }
    }

    // Faixas.
    let mut track_ids = BTreeSet::new();
    for row in rows_of(c, table::TRACKS) {
        let label = row_label(table::TRACKS, &row);
        if row.bytes.len() < 0x5e + rows::TRACK_STRINGS * 2 {
            r.error(
                file,
                &label,
                "linha com pelo menos 0x88 bytes",
                row.bytes.len(),
            );
            continue;
        }
        let mut text_ok = true;
        for i in 0..rows::TRACK_STRINGS {
            let at = 0x5e + i * 2;
            let ptr = usize::from(u16::from_le_bytes([row.bytes[at], row.bytes[at + 1]]));
            if ptr == 0 {
                r.warn(
                    file,
                    format!("{label} · texto {i}"),
                    "ponteiro para um texto (mesmo vazio)",
                    "0",
                );
                continue;
            }
            if ptr < 0x88 {
                r.error(
                    file,
                    format!("{label} · texto {i}"),
                    "ponteiro depois da parte fixa (>= 0x88)",
                    ptr,
                );
                text_ok = false;
                continue;
            }
            match check_string(&row.bytes, ptr) {
                Ok(_) => {
                    if (row.bytes[ptr] == 0x40 || row.bytes[ptr] == 0x90) && !ptr.is_multiple_of(4)
                    {
                        r.warn(
                            file,
                            format!("{label} · texto {i}"),
                            "string longa em múltiplo de 4",
                            ptr,
                        );
                    }
                }
                Err(m) => {
                    r.error(file, format!("{label} · texto {i}"), "string válida", m);
                    text_ok = false;
                }
            }
        }
        let Ok(t) = rows::decode_track(&row.bytes) else {
            r.error(file, &label, "linha legível", "faixa curta");
            continue;
        };
        // O Rekordbox numera as linhas de 0 em cada página: `posição × 32` nos bytes 2 e 3.
        let shift = u16::from_le_bytes([row.bytes[2], row.bytes[3]]);
        if usize::from(shift) != row.pos * 32 {
            r.warn(
                file,
                format!("{label} · posição na página"),
                (row.pos * 32).to_string(),
                shift,
            );
        }
        if text_ok {
            check_track(&t, &label, file, &ids, r);
        }
        if t.id == 0 {
            r.error(file, &label, "id da faixa maior que zero", 0);
        } else if !track_ids.insert(t.id) {
            r.error(
                file,
                &label,
                "id de faixa único",
                format!("{} repetido", t.id),
            );
        }
        c.tracks.push(t);
    }

    check_playlists(c, file, &track_ids, r);

    // Propriedades: uma linha viva, na forma conhecida, com a contagem de faixas certa.
    let props = rows_of(c, table::PROPERTY);
    match props.last().map(|row| rows::decode_property(&row.bytes)) {
        None => {}
        Some(Err(e)) => r.error(file, "tabela 19", "propriedades legíveis", e),
        Some(Ok(p)) => {
            if p.contents as usize != c.tracks.len() {
                r.error(
                    file,
                    "tabela 19 · quantidade de faixas",
                    c.tracks.len().to_string(),
                    p.contents,
                );
            }
            if !valid_date(&p.created_date) {
                r.error(file, "tabela 19 · data", "AAAA-MM-DD", &p.created_date);
            }
            if p.db_version != rows::DB_VERSION {
                r.warn(
                    file,
                    "tabela 19 · versão do banco",
                    rows::DB_VERSION,
                    &p.db_version,
                );
            }
        }
    }
}

pub(super) fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
        && (1..=12).contains(&s[5..7].parse::<u8>().unwrap_or(0))
        && (1..=31).contains(&s[8..10].parse::<u8>().unwrap_or(0))
}

fn check_track(
    t: &Track,
    label: &str,
    file: &str,
    ids: &BTreeMap<u32, BTreeSet<u32>>,
    r: &mut Report,
) {
    let refs = [
        ("artista", t.artist_id, table::ARTISTS),
        ("álbum", t.album_id, table::ALBUMS),
        ("gênero", t.genre_id, table::GENRES),
        ("gravadora", t.label_id, table::LABELS),
        ("tom", t.key_id, table::KEYS),
        ("capa", t.artwork_id, table::ARTWORK),
    ];
    for (name, id, tbl) in refs {
        if id != 0 && !ids.get(&tbl).is_some_and(|s| s.contains(&id)) {
            r.error(
                file,
                format!("{label} · {name}"),
                format!("0 ou um id da tabela {tbl}"),
                format!("{id} não existe"),
            );
        }
    }
    let path = t.file_path();
    if !path.starts_with('/') {
        r.error(
            file,
            format!("{label} · caminho do áudio"),
            "começar por /",
            path,
        );
    }
    if path.encode_utf16().count() > 240 {
        r.warn(
            file,
            format!("{label} · caminho do áudio"),
            "até 240 unidades UTF-16",
            path.encode_utf16().count(),
        );
    }
    if path
        .chars()
        .any(|c| matches!(c, '<' | '>' | ':' | '"' | '\\' | '|' | '?' | '*') || c.is_control())
    {
        r.error(
            file,
            format!("{label} · caminho do áudio"),
            "só caracteres que o FAT guarda",
            path,
        );
    }
    let name = path.rsplit('/').next().unwrap_or("");
    if t.text[rows::slot::FILENAME] != name {
        r.error(
            file,
            format!("{label} · nome do arquivo"),
            name,
            &t.text[rows::slot::FILENAME],
        );
    }
    if t.file_type != rows::audio_file_type(name) {
        r.warn(
            file,
            format!("{label} · tipo de arquivo"),
            rows::audio_file_type(name).to_string(),
            t.file_type,
        );
    }
    if t.rating > 5 {
        r.error(file, format!("{label} · nota"), "0 a 5", t.rating);
    }
    if t.color_id > 8 {
        r.error(file, format!("{label} · cor"), "0 a 8", t.color_id);
    }
    if t.tempo_x100 > u32::from(u16::MAX) {
        r.error(
            file,
            format!("{label} · BPM × 100"),
            "caber em 16 bits (a grade usa u16)",
            t.tempo_x100,
        );
    }
    if t.tempo_x100 == 0 {
        r.warn(file, format!("{label} · BPM"), "maior que zero", 0);
    }
    if t.duration_secs == 0 {
        r.warn(file, format!("{label} · duração"), "maior que zero", 0);
    }
    if t.sample_rate != 0 && !(8_000..=192_000).contains(&t.sample_rate) {
        r.warn(
            file,
            format!("{label} · taxa de amostragem"),
            "8000 a 192000 Hz",
            t.sample_rate,
        );
    }
    if t.year > 2200 {
        r.warn(file, format!("{label} · ano"), "até 2200", t.year);
    }
    for slot in [rows::slot::DATE_ADDED, rows::slot::DATE_CREATED] {
        let d = &t.text[slot];
        if !d.is_empty() && !valid_date(d) {
            r.warn(
                file,
                format!("{label} · data (texto {slot})"),
                "AAAA-MM-DD",
                d,
            );
        }
    }
    if t.unknown_56 != 0x29 {
        r.warn(
            file,
            format!("{label} · campo 0x56"),
            "0x29",
            format!("{:#x}", t.unknown_56),
        );
    }
    if t.unknown_5c != 3 {
        r.warn(file, format!("{label} · campo 0x5c"), "3", t.unknown_5c);
    }
    if t.content_link != CONTENT_LINK {
        r.warn(
            file,
            format!("{label} · content_link"),
            format!("{CONTENT_LINK:#x}"),
            format!("{:#x}", t.content_link),
        );
    }
    let analyze = t.analyze_path();
    if !analyze.starts_with("/PIONEER/USBANLZ/") || !analyze.ends_with(".DAT") {
        r.error(
            file,
            format!("{label} · caminho da análise"),
            "/PIONEER/USBANLZ/…/ANLZ0000.DAT",
            analyze,
        );
    }
}

fn check_playlists(c: &PdbCheck, file: &str, track_ids: &BTreeSet<u32>, r: &mut Report) {
    let mut nodes: BTreeMap<u32, rows::PlaylistNode> = BTreeMap::new();
    for row in c.tables.get(&table::PLAYLIST_TREE).into_iter().flatten() {
        let label = row_label(table::PLAYLIST_TREE, row);
        match rows::decode_playlist_node(&row.bytes) {
            Err(e) => r.error(file, label, "linha legível", e),
            Ok(n) => {
                if let Err(m) = check_string(&row.bytes, 20) {
                    r.error(file, format!("{label} · nome"), "string válida", m);
                }
                if n.id == 0 || nodes.insert(n.id, n.clone()).is_some() {
                    r.error(file, label, "id único e maior que zero", n.id);
                }
            }
        }
    }
    for n in nodes.values() {
        if n.parent_id != 0 {
            match nodes.get(&n.parent_id) {
                None => r.error(
                    file,
                    format!("playlist {}", n.id),
                    "pai existente (ou 0)",
                    format!("{} não existe", n.parent_id),
                ),
                Some(p) if !p.is_folder => r.error(
                    file,
                    format!("playlist {}", n.id),
                    "pai que seja pasta",
                    format!("{} é playlist", n.parent_id),
                ),
                Some(_) => {}
            }
        }
        // Ciclo: sobe pelos pais; mais passos que nós = ciclo.
        let (mut cur, mut steps) = (n.parent_id, 0);
        while cur != 0 && steps <= nodes.len() {
            cur = nodes.get(&cur).map_or(0, |p| p.parent_id);
            steps += 1;
        }
        if steps > nodes.len() {
            r.error(
                file,
                format!("playlist {}", n.id),
                "árvore sem ciclo",
                "ciclo de pais",
            );
        }
    }
    let mut per_list: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for row in c.tables.get(&table::PLAYLIST_ENTRIES).into_iter().flatten() {
        let label = row_label(table::PLAYLIST_ENTRIES, row);
        let Ok(e) = rows::decode_playlist_entry(&row.bytes) else {
            r.error(file, label, "linha com 12 bytes", row.bytes.len());
            continue;
        };
        match nodes.get(&e.playlist_id) {
            None => r.error(
                file,
                &label,
                "playlist existente",
                format!("{} não existe", e.playlist_id),
            ),
            Some(n) if n.is_folder => r.error(
                file,
                &label,
                "playlist (não pasta)",
                format!("{} é pasta", e.playlist_id),
            ),
            Some(_) => {}
        }
        if !track_ids.contains(&e.track_id) {
            r.error(
                file,
                &label,
                "faixa existente",
                format!("{} não existe", e.track_id),
            );
        }
        per_list
            .entry(e.playlist_id)
            .or_default()
            .push(e.entry_index);
    }
    for (pl, mut idx) in per_list {
        idx.sort_unstable();
        let want: Vec<u32> = (1..=u32::try_from(idx.len()).unwrap_or(u32::MAX)).collect();
        if idx != want {
            r.error(
                file,
                format!("playlist {pl} · posições"),
                format!("1 a {} sem repetir nem pular", idx.len()),
                "posições fora de ordem, repetidas ou com buraco",
            );
        }
    }
}
