//! Ler e montar o arquivo `export.pdb` como tabelas de linhas cruas.

use super::PdbError;

/// Bytes de cabeçalho de uma página antes do monte de linhas.
pub const PAGE_HEADER_LEN: usize = 0x28;
/// Bytes que cada grupo de 16 linhas ocupa no fim da página.
pub const ROW_GROUP_LEN: usize = 0x24;
/// Tamanho de página dos exports do Rekordbox.
pub const PAGE_SIZE: usize = 4096;
/// "Sem página" no corpo da página de índice.
const NO_PAGE: u32 = 0x03ff_ffff;

/// A maior linha que cabe numa página de dados do tamanho padrão, com a folga de 8 bytes.
#[must_use]
pub const fn max_row_len() -> usize {
    PAGE_SIZE - PAGE_HEADER_LEN - ROW_GROUP_LEN - 8
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    b.get(at..at + 2)
        .map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4)
        .map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Uma tabela: o tipo de página e as linhas presentes, como bytes.
///
/// A linha vai do seu começo até o começo da seguinte na página (ou o fim do monte), então pode
/// trazer zeros de alinhamento no fim. Ponteiros de string dentro da linha são relativos ao
/// começo dela, por isso a linha é autossuficiente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub page_type: u32,
    pub rows: Vec<Vec<u8>>,
}

/// O arquivo lido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdbFile {
    pub page_size: usize,
    pub tables: Vec<Table>,
}

impl PdbFile {
    /// Lê o arquivo. Linhas apagadas (bit de presença zerado) são ignoradas.
    ///
    /// # Errors
    ///
    /// Se o cabeçalho não for de um `DeviceSQL` ou uma cadeia de páginas estiver quebrada.
    pub fn parse(bytes: &[u8]) -> Result<Self, PdbError> {
        if bytes.len() < 28 {
            return Err(PdbError::TooSmall);
        }
        let size = u32_at(bytes, 4);
        if !(512..=65_536).contains(&size) || !size.is_power_of_two() {
            return Err(PdbError::BadPageSize(size));
        }
        let page_size = usize::try_from(size).map_err(|_| PdbError::BadPageSize(size))?;
        let count = usize::try_from(u32_at(bytes, 8)).unwrap_or(0).min(64);
        let mut tables = Vec::with_capacity(count);
        for i in 0..count {
            let at = 28 + i * 16;
            if at + 16 > bytes.len() {
                break;
            }
            let (page_type, first, last) = (
                u32_at(bytes, at),
                u32_at(bytes, at + 8),
                u32_at(bytes, at + 12),
            );
            tables.push(Table {
                page_type,
                rows: read_chain(bytes, page_size, page_type, first, last)?,
            });
        }
        Ok(Self { page_size, tables })
    }

    /// A primeira tabela do tipo dado.
    #[must_use]
    pub fn table(&self, page_type: u32) -> Option<&Table> {
        self.tables.iter().find(|t| t.page_type == page_type)
    }
}

/// Quantas posições o índice de uma página de dados tem (linhas apagadas incluídas).
///
/// Os 13 bits baixos de `0x18..0x1b` guardam o tamanho do índice e os 11 de cima as linhas
/// presentes. Páginas de mais de 255 linhas escritas pelo `rbxport` antigo guardam a contagem
/// verdadeira em `0x22`; ela só vale se for maior que a empacotada.
fn index_len(page: &[u8]) -> usize {
    let packed = u32::from(page[0x18]) | u32::from(page[0x19]) << 8 | u32::from(page[0x1a]) << 16;
    let offsets = packed & 0x1fff;
    let legacy = u32::from(u16_at(page, 0x22));
    let n = if offsets == 0xff && legacy > offsets && legacy != 0x1fff {
        legacy
    } else {
        offsets
    };
    usize::try_from(n).unwrap_or(0)
}

fn read_chain(
    bytes: &[u8],
    page_size: usize,
    page_type: u32,
    first: u32,
    last: u32,
) -> Result<Vec<Vec<u8>>, PdbError> {
    let mut rows = Vec::new();
    let mut index = first;
    let mut visited = 0_u32;
    loop {
        visited += 1;
        if visited > 1_000_000 {
            return Err(PdbError::BrokenChain(page_type));
        }
        let start = usize::try_from(index)
            .ok()
            .and_then(|i| i.checked_mul(page_size))
            .ok_or(PdbError::PageOutOfRange(index))?;
        let page = bytes
            .get(start..start + page_size)
            .ok_or(PdbError::PageOutOfRange(index))?;
        if page[0x1b] & 0x40 == 0 {
            read_page_rows(page, &mut rows);
        }
        let next = u32_at(page, 0x0c);
        if index == last || next == index || next == 0 {
            return Ok(rows);
        }
        index = next;
    }
}

fn read_page_rows(page: &[u8], rows: &mut Vec<Vec<u8>>) {
    let page_size = page.len();
    let total = index_len(page);
    if total == 0 {
        return;
    }
    // (posição no índice, deslocamento no monte, presente)
    let mut entries: Vec<(usize, bool)> = Vec::with_capacity(total);
    for i in 0..total {
        let (group, n) = (i / 16, i % 16);
        let Some(base) = page_size.checked_sub(group * ROW_GROUP_LEN) else {
            break;
        };
        if base < 6 + 2 * n + 4 {
            break;
        }
        let present = u16_at(page, base - 4) & (1 << n) != 0;
        entries.push((usize::from(u16_at(page, base - (6 + 2 * n))), present));
    }
    // Fim do monte: bytes usados (arredondados para 4) em `0x1e`, limitado ao início do índice.
    let used_end = PAGE_HEADER_LEN + usize::from(u16_at(page, 0x1e));
    let index_start = page_size.saturating_sub(
        total.div_ceil(16) * ROW_GROUP_LEN - ROW_GROUP_LEN + 6 + 2 * ((total - 1) % 16),
    );
    let heap_end = used_end.min(index_start).min(page_size);
    let mut starts: Vec<usize> = entries.iter().map(|e| e.0).collect();
    starts.sort_unstable();
    for (offset, present) in entries {
        if !present {
            continue;
        }
        let begin = PAGE_HEADER_LEN + offset;
        let end = starts
            .iter()
            .copied()
            .find(|&s| s > offset)
            .map_or(heap_end, |s| PAGE_HEADER_LEN + s)
            .min(heap_end.max(begin));
        if let Some(row) = page.get(begin..end.max(begin)) {
            rows.push(row.to_vec());
        }
    }
}

/// Uma página de dados em construção.
#[derive(Debug)]
struct PageBuilder {
    page_size: usize,
    heap: Vec<u8>,
    offsets: Vec<u16>,
}

impl PageBuilder {
    fn new(page_size: usize) -> Self {
        Self {
            page_size,
            heap: Vec::new(),
            offsets: Vec::new(),
        }
    }

    /// Espaço livre para linhas, já contando o índice e o alinhamento da próxima.
    fn free_space(&self) -> usize {
        let groups = self.offsets.len().div_ceil(16).max(1);
        self.page_size
            .saturating_sub(PAGE_HEADER_LEN)
            .saturating_sub(self.heap.len().div_ceil(4) * 4)
            .saturating_sub(groups * ROW_GROUP_LEN)
    }

    /// A linha cabe? Sobram 8 bytes de folga, como o Rekordbox deixa.
    fn fits(&self, len: usize) -> bool {
        self.free_space() >= len + 8
    }

    fn push(&mut self, row: &[u8]) {
        while !self.heap.len().is_multiple_of(4) {
            self.heap.push(0);
        }
        self.offsets
            .push(u16::try_from(self.heap.len()).unwrap_or(u16::MAX));
        self.heap.extend_from_slice(row);
    }

    /// Monta a página. Todas as linhas ficam presentes.
    fn finish(&self, index: u32, page_type: u32, next: u32, sequence: u32) -> Vec<u8> {
        let mut page = vec![0_u8; self.page_size];
        let rows = self.offsets.len();
        // Acima de 255 linhas o Rekordbox marca só a última (conferido em páginas reais de 284).
        let last_only = rows > 0xff;
        page[0x04..0x08].copy_from_slice(&index.to_le_bytes());
        page[0x08..0x0c].copy_from_slice(&page_type.to_le_bytes());
        page[0x0c..0x10].copy_from_slice(&next.to_le_bytes());
        page[0x10..0x14].copy_from_slice(&sequence.to_le_bytes());
        let n = u32::try_from(rows).unwrap_or(0);
        let packed = (n & 0x1fff) | (n & 0x7ff) << 13;
        page[0x18..0x1b].copy_from_slice(&packed.to_le_bytes()[..3]);
        page[0x1b] = 0x24;
        let used = self.heap.len().div_ceil(4) * 4;
        // O Rekordbox desconta 2 bytes por linha e 4 por grupo, não os 36 do grupo inteiro.
        let free = self
            .page_size
            .saturating_sub(PAGE_HEADER_LEN)
            .saturating_sub(used)
            .saturating_sub(2 * rows + 4 * rows.div_ceil(16));
        page[0x1c..0x1e].copy_from_slice(&u16::try_from(free).unwrap_or(0).to_le_bytes());
        page[0x1e..0x20].copy_from_slice(&u16::try_from(used).unwrap_or(u16::MAX).to_le_bytes());
        let rows16 = u16::try_from(rows).unwrap_or(u16::MAX);
        if last_only {
            page[0x20..0x22].copy_from_slice(&1_u16.to_le_bytes());
            page[0x22..0x24].copy_from_slice(&rows16.saturating_sub(1).to_le_bytes());
        } else {
            page[0x20..0x22].copy_from_slice(&rows16.to_le_bytes());
        }
        page[PAGE_HEADER_LEN..PAGE_HEADER_LEN + self.heap.len()].copy_from_slice(&self.heap);

        let groups = rows.div_ceil(16);
        for group in 0..groups {
            let base = self.page_size - group * ROW_GROUP_LEN;
            let in_group = if group + 1 < groups {
                16
            } else {
                rows - group * 16
            };
            let mut present = 0_u16;
            for row in 0..in_group {
                present |= 1 << row;
                let at = base - (6 + 2 * row);
                page[at..at + 2].copy_from_slice(&self.offsets[group * 16 + row].to_le_bytes());
            }
            let second = if !last_only {
                present
            } else if group + 1 == groups {
                1 << (in_group - 1)
            } else {
                0
            };
            page[base - 4..base - 2].copy_from_slice(&present.to_le_bytes());
            page[base - 2..base].copy_from_slice(&second.to_le_bytes());
        }
        page
    }
}

/// A página que abre toda tabela: flag `0x64`, sem linhas, e um corpo que nomeia a primeira
/// página de dados seguido de 1004 cópias de `ff 1f f8 ff`. O Rekordbox trata um arquivo cujas
/// tabelas começam direto numa página de dados como corrompido.
fn index_page(
    page_size: usize,
    index: u32,
    page_type: u32,
    next: u32,
    first_data: Option<u32>,
) -> Vec<u8> {
    let mut page = vec![0_u8; page_size];
    page[0x04..0x08].copy_from_slice(&index.to_le_bytes());
    page[0x08..0x0c].copy_from_slice(&page_type.to_le_bytes());
    page[0x0c..0x10].copy_from_slice(&next.to_le_bytes());
    page[0x10..0x14].copy_from_slice(&1_u32.to_le_bytes());
    page[0x1b] = 0x64;
    page[0x20..0x22].copy_from_slice(&0x1fff_u16.to_le_bytes());
    page[0x22..0x24].copy_from_slice(&0x1fff_u16.to_le_bytes());
    page[0x24..0x26].copy_from_slice(&0x03ec_u16.to_le_bytes());
    let body = PAGE_HEADER_LEN;
    page[body..body + 4].copy_from_slice(&index.to_le_bytes());
    page[body + 4..body + 8].copy_from_slice(&first_data.unwrap_or(NO_PAGE).to_le_bytes());
    page[body + 8..body + 12].copy_from_slice(&NO_PAGE.to_le_bytes());
    let mut at = body + 18;
    for _ in 0..1004 {
        if at + 4 > page.len() {
            break;
        }
        page[at..at + 4].copy_from_slice(&[0xff, 0x1f, 0xf8, 0xff]);
        at += 4;
    }
    if at + 2 <= page.len() {
        page[at..at + 2].copy_from_slice(&[0xff, 0x1f]);
    }
    page
}

/// Monta um arquivo inteiro: página de cabeçalho com a lista de tabelas, depois as páginas de
/// cada uma, na ordem em que o Rekordbox as aloca.
#[derive(Debug)]
pub struct FileBuilder {
    page_size: usize,
    /// (tipo de página, páginas de dados já montadas — sem número e sem encadeamento)
    tables: Vec<(u32, Vec<PageBuilder>)>,
}

impl Default for FileBuilder {
    fn default() -> Self {
        Self::new(PAGE_SIZE)
    }
}

impl FileBuilder {
    #[must_use]
    pub fn new(page_size: usize) -> Self {
        Self {
            page_size,
            tables: Vec::new(),
        }
    }

    /// Acrescenta uma tabela cujas linhas já estão codificadas. A função `number` recebe cada
    /// linha e o índice dela na página, para as tabelas cuja linha guarda isso (veja
    /// [`rows::set_index_shift`](super::rows::set_index_shift)).
    pub fn add_table(&mut self, page_type: u32, rows: &[Vec<u8>], number: impl Fn(&mut [u8], u16)) {
        let mut pages = Vec::new();
        let mut current = PageBuilder::new(self.page_size);
        for row in rows {
            if !current.fits(row.len()) && !current.offsets.is_empty() {
                pages.push(std::mem::replace(
                    &mut current,
                    PageBuilder::new(self.page_size),
                ));
            }
            let mut row = row.clone();
            number(
                &mut row,
                u16::try_from(current.offsets.len()).unwrap_or(u16::MAX),
            );
            current.push(&row);
        }
        pages.push(current);
        self.tables.push((page_type, pages));
    }

    /// Ordem em que o Rekordbox escreveu as tabelas: `property` (19) primeiro, o resto na ordem
    /// em que foram acrescentadas.
    fn write_rank(page_type: u32) -> (u8, u32) {
        if page_type == 19 {
            (0, 0)
        } else {
            (1, page_type)
        }
    }

    /// Monta o arquivo. Layout conferido contra exports do Rekordbox 7.2: página 0 de cabeçalho;
    /// depois, para cada tabela, a página de índice e a primeira de dados (ou, se vazia, uma
    /// página zerada que é a "candidata"); depois as demais páginas de cada tabela e a candidata
    /// dela, na ordem de escrita; páginas zeradas no fim não são gravadas.
    #[must_use]
    pub fn finish(self) -> Vec<u8> {
        let page_size = self.page_size;
        let num_tables = self.tables.len();
        let mut next_index: u32 = 1;
        let mut sequence: u32 = 1;
        // (tipo, primeira, última, candidata)
        let mut entries: Vec<(u32, u32, u32, u32)> = Vec::with_capacity(num_tables);
        let mut pages: Vec<Vec<u8>> = Vec::new();
        let mut held: Vec<(usize, Vec<PageBuilder>)> = Vec::new();

        for (at, (page_type, mut table_pages)) in self.tables.into_iter().enumerate() {
            let has_rows = table_pages.iter().any(|p| !p.offsets.is_empty());
            let index_at = next_index;
            next_index += 1;
            if has_rows {
                let first_data = next_index;
                next_index += 1;
                pages.push(index_page(
                    page_size,
                    index_at,
                    page_type,
                    first_data,
                    Some(first_data),
                ));
                let first = table_pages.remove(0);
                // O próximo da primeira página é ajustado quando se sabe o resto da cadeia.
                pages.push(first.finish(first_data, page_type, 0, 0));
                held.push((at, table_pages));
                entries.push((page_type, index_at, first_data, u32::MAX));
            } else {
                let candidate = next_index;
                next_index += 1;
                pages.push(index_page(page_size, index_at, page_type, candidate, None));
                pages.push(vec![0; page_size]);
                entries.push((page_type, index_at, index_at, candidate));
            }
        }

        held.sort_by_key(|(at, _)| Self::write_rank(entries[*at].0));
        for (at, rest) in held {
            let (page_type, _, first_data, _) = entries[at];
            let mut last_at = pages.iter().position(|p| {
                u32_at(p, 0x04) == first_data && u32_at(p, 0x08) == page_type && p[0x1b] & 0x40 == 0
            });
            let mut last_index = first_data;
            sequence += 1;
            if let Some(p) = last_at {
                pages[p][0x10..0x14].copy_from_slice(&sequence.to_le_bytes());
            }
            for builder in rest {
                let index = next_index;
                next_index += 1;
                sequence += 1;
                if let Some(p) = last_at {
                    pages[p][0x0c..0x10].copy_from_slice(&index.to_le_bytes());
                }
                pages.push(builder.finish(index, page_type, 0, sequence));
                last_at = Some(pages.len() - 1);
                last_index = index;
            }
            let candidate = next_index;
            next_index += 1;
            pages.push(vec![0; page_size]);
            if let Some(p) = last_at {
                pages[p][0x0c..0x10].copy_from_slice(&candidate.to_le_bytes());
            }
            entries[at].2 = last_index;
            entries[at].3 = candidate;
        }
        while pages.last().is_some_and(|p| p.iter().all(|&b| b == 0)) {
            pages.pop();
        }

        let mut out = vec![0_u8; page_size];
        out[0x04..0x08].copy_from_slice(&u32::try_from(page_size).unwrap_or(4096).to_le_bytes());
        out[0x08..0x0c].copy_from_slice(&u32::try_from(num_tables).unwrap_or(0).to_le_bytes());
        out[0x0c..0x10].copy_from_slice(&next_index.to_le_bytes());
        out[0x10..0x14].copy_from_slice(&1_u32.to_le_bytes());
        // A sequência do cabeçalho tem de ficar acima da de qualquer página: o motor trata a
        // sequência do cabeçalho como a transação em andamento e desfaz as páginas com ela.
        out[0x14..0x18].copy_from_slice(&sequence.saturating_add(1).to_le_bytes());
        for (i, (page_type, first, last, candidate)) in entries.into_iter().enumerate() {
            let at = 28 + i * 16;
            out[at..at + 4].copy_from_slice(&page_type.to_le_bytes());
            out[at + 4..at + 8].copy_from_slice(&candidate.to_le_bytes());
            out[at + 8..at + 12].copy_from_slice(&first.to_le_bytes());
            out[at + 12..at + 16].copy_from_slice(&last.to_le_bytes());
        }
        for page in pages {
            out.extend_from_slice(&page);
        }
        out
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn linha(n: u32, extra: usize) -> Vec<u8> {
        let mut r = n.to_le_bytes().to_vec();
        r.extend(std::iter::repeat_n(0xAB, extra));
        r
    }

    fn montar(tabelas: &[(u32, Vec<Vec<u8>>)]) -> Vec<u8> {
        let mut b = FileBuilder::default();
        for (t, rows) in tabelas {
            b.add_table(*t, rows, |_: &mut [u8], _| {});
        }
        b.finish()
    }

    #[test]
    fn ida_e_volta_com_varias_tabelas_e_paginas() {
        let muitas: Vec<Vec<u8>> = (0..500).map(|i| linha(i, 40)).collect();
        let tabelas = vec![
            (0, muitas),
            (1, vec![linha(1, 3), linha(2, 7)]),
            (2, Vec::new()),
            (19, vec![linha(9, 20)]),
        ];
        let bytes = montar(&tabelas);
        let lido = PdbFile::parse(&bytes).unwrap();
        assert_eq!(lido.tables.len(), 4);
        for ((tipo, rows), t) in tabelas.iter().zip(&lido.tables) {
            assert_eq!(t.page_type, *tipo);
            assert_eq!(t.rows.len(), rows.len(), "tabela {tipo}");
            // A linha lida pode trazer zeros de alinhamento no fim, nunca perder bytes.
            for (a, b) in rows.iter().zip(&t.rows) {
                assert_eq!(&b[..a.len()], a.as_slice());
                assert!(b[a.len()..].iter().all(|&x| x == 0));
            }
        }
    }

    #[test]
    fn cabecalho_do_arquivo_e_ordem_de_alocacao() {
        let bytes = montar(&[(0, vec![linha(1, 0)]), (19, vec![linha(2, 0)])]);
        assert_eq!(u32_at(&bytes, 4), 4096);
        assert_eq!(u32_at(&bytes, 8), 2);
        assert_eq!(bytes.len() % 4096, 0);
        // Sequência do cabeçalho acima da de todas as páginas.
        let seq = u32_at(&bytes, 0x14);
        for p in bytes.chunks(4096).skip(1) {
            assert!(u32_at(p, 0x10) < seq);
        }
        // Página de índice da primeira tabela: flag 0x64.
        assert_eq!(bytes[4096 + 0x1b], 0x64);
    }

    #[test]
    fn mais_de_255_linhas_marcam_so_a_ultima() {
        let rows: Vec<Vec<u8>> = (0..300).map(|i| linha(i, 0)).collect();
        let lido = PdbFile::parse(&montar(&[(8, rows)])).unwrap();
        assert_eq!(lido.tables[0].rows.len(), 300);
    }

    #[test]
    fn rejeita_o_que_nao_e_device_sql() {
        assert_eq!(PdbFile::parse(&[0; 10]), Err(PdbError::TooSmall));
        assert_eq!(PdbFile::parse(&[0; 64]), Err(PdbError::BadPageSize(0)));
    }
}
