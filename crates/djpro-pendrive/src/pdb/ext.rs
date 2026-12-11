//! `exportExt.pdb`: o segundo banco `DeviceSQL`, que guarda as **My Tags** (etiquetas do DJ).
//!
//! Spec §14.2.8 e issue #93. Só é gravado quando a biblioteca tem My Tags (hoje o DJPro não tem
//! tags próprias; veja "Decisões para revisar" do PR). Sem My Tags o arquivo não existe, como
//! num pendrive do Rekordbox que nunca usou o recurso.
//!
//! # Evidência (leia antes de confiar)
//!
//! **Nada aqui foi conferido contra um `exportExt.pdb` real nem contra um aparelho.** A moldura
//! (páginas, cabeçalho, cadeia) é a mesma do `export.pdb`, já conferida. Já o que é *específico*
//! desta tabela é hipótese a validar no teste de hardware:
//!
//! - tipos de página: 22 = tags (categorias e etiquetas na mesma tabela) e 23 = etiqueta ↔ faixa;
//! - layout das linhas (todos os campos em `u32` little-endian):
//!   - tag: `0`, posição, id, id da categoria (0 se a linha é a própria categoria), é-categoria
//!     (1/0), nome (texto `DeviceSQL`);
//!   - etiqueta ↔ faixa: `0`, id da faixa, id da etiqueta, `3`.
//!
//! O arquivo do Rekordbox pode trazer outras tabelas vazias que aqui não são escritas.

use std::collections::BTreeSet;

use super::PdbError;
use super::file::{FileBuilder, PdbFile};
use super::strings;

/// Tipo de página das tags (categorias e etiquetas).
pub const TAGS: u32 = 22;
/// Tipo de página da ligação etiqueta ↔ faixa.
pub const TAG_TRACKS: u32 = 23;

/// Uma etiqueta dentro de uma categoria.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MyTag {
    pub id: u32,
    pub name: String,
}

/// Uma categoria de My Tags, com as etiquetas na ordem em que aparecem no aparelho.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MyTagCategory {
    pub id: u32,
    pub name: String,
    pub tags: Vec<MyTag>,
}

/// Todas as My Tags de um pendrive.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MyTags {
    pub categories: Vec<MyTagCategory>,
    /// Pares (id da faixa, id da etiqueta).
    pub assignments: Vec<(u32, u32)>,
}

impl MyTags {
    /// Sem categorias nem ligações: não há o que gravar.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.categories.is_empty() && self.assignments.is_empty()
    }
}

/// Erros ao montar o `exportExt.pdb`.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ExtError {
    #[error("o id {0} de categoria ou etiqueta é zero ou aparece mais de uma vez")]
    BadId(u32),
    #[error("a ligação cita a faixa {0}, que não existe")]
    UnknownTrack(u32),
    #[error("a ligação cita a etiqueta {0}, que não existe")]
    UnknownTag(u32),
    #[error("a ligação faixa {0} × etiqueta {1} aparece mais de uma vez")]
    DuplicateAssignment(u32, u32),
    #[error("uma linha não cabe numa página ({0} bytes)")]
    RowTooLong(usize),
}

fn push4(row: &mut Vec<u8>, v: u32) {
    row.extend_from_slice(&v.to_le_bytes());
}

fn tag_row(position: u32, id: u32, category_id: u32, is_category: bool, name: &str) -> Vec<u8> {
    let mut row = Vec::new();
    push4(&mut row, 0);
    push4(&mut row, position);
    push4(&mut row, id);
    push4(&mut row, category_id);
    push4(&mut row, u32::from(is_category));
    row.extend_from_slice(&strings::encode(name));
    row
}

fn link_row(track_id: u32, tag_id: u32) -> Vec<u8> {
    let mut row = Vec::new();
    push4(&mut row, 0);
    push4(&mut row, track_id);
    push4(&mut row, tag_id);
    push4(&mut row, 3);
    row
}

/// Confere ids e ligações. `track_ids` são as faixas do `export.pdb` do mesmo pendrive.
///
/// # Errors
///
/// Id repetido ou zero, ligação para faixa ou etiqueta inexistente ou repetida.
pub fn validate(tags: &MyTags, track_ids: &BTreeSet<u32>) -> Result<(), ExtError> {
    let mut ids = BTreeSet::new();
    let mut tag_ids = BTreeSet::new();
    for c in &tags.categories {
        if c.id == 0 || !ids.insert(c.id) {
            return Err(ExtError::BadId(c.id));
        }
        for t in &c.tags {
            if t.id == 0 || !ids.insert(t.id) {
                return Err(ExtError::BadId(t.id));
            }
            tag_ids.insert(t.id);
        }
    }
    let mut seen = BTreeSet::new();
    for &(track, tag) in &tags.assignments {
        if !track_ids.contains(&track) {
            return Err(ExtError::UnknownTrack(track));
        }
        if !tag_ids.contains(&tag) {
            return Err(ExtError::UnknownTag(tag));
        }
        if !seen.insert((track, tag)) {
            return Err(ExtError::DuplicateAssignment(track, tag));
        }
    }
    Ok(())
}

/// Monta o `exportExt.pdb`.
///
/// # Errors
///
/// Os de [`validate`] ou uma linha maior que uma página.
pub fn build_export_ext_pdb(tags: &MyTags, track_ids: &BTreeSet<u32>) -> Result<Vec<u8>, ExtError> {
    validate(tags, track_ids)?;
    let mut tag_rows = Vec::new();
    for (c, position) in tags.categories.iter().zip(1_u32..) {
        tag_rows.push(tag_row(position, c.id, 0, true, &c.name));
        for (t, pos) in c.tags.iter().zip(1_u32..) {
            tag_rows.push(tag_row(pos, t.id, c.id, false, &t.name));
        }
    }
    let link_rows: Vec<Vec<u8>> = tags
        .assignments
        .iter()
        .map(|&(track, tag)| link_row(track, tag))
        .collect();
    let mut file = FileBuilder::default();
    for (page_type, rows) in [(TAGS, &tag_rows), (TAG_TRACKS, &link_rows)] {
        if let Some(r) = rows.iter().find(|r| r.len() > super::file::max_row_len()) {
            return Err(ExtError::RowTooLong(r.len()));
        }
        file.add_table(page_type, rows, |_: &mut [u8], _| {});
    }
    Ok(file.finish())
}

fn get4(row: &[u8], at: usize) -> u32 {
    row.get(at..at + 4)
        .map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Lê de volta um `exportExt.pdb` (as mesmas hipóteses de layout do cabeçalho do módulo).
///
/// # Errors
///
/// Se o arquivo não for um `DeviceSQL` ou uma linha for curta demais.
pub fn read_export_ext_pdb(bytes: &[u8]) -> Result<MyTags, PdbError> {
    let file = PdbFile::parse(bytes)?;
    let mut out = MyTags::default();
    if let Some(table) = file.table(TAGS) {
        for row in &table.rows {
            if row.len() < 21 {
                return Err(PdbError::BadRow {
                    table: TAGS,
                    motivo: "tag curta demais",
                });
            }
            let (id, category_id, is_category) = (get4(row, 8), get4(row, 12), get4(row, 16));
            let name = strings::decode(row, 20);
            if is_category == 1 {
                out.categories.push(MyTagCategory {
                    id,
                    name,
                    tags: Vec::new(),
                });
            } else if let Some(c) = out.categories.iter_mut().find(|c| c.id == category_id) {
                c.tags.push(MyTag { id, name });
            }
        }
    }
    if let Some(table) = file.table(TAG_TRACKS) {
        for row in &table.rows {
            if row.len() < 16 {
                return Err(PdbError::BadRow {
                    table: TAG_TRACKS,
                    motivo: "ligação curta demais",
                });
            }
            out.assignments.push((get4(row, 4), get4(row, 8)));
        }
    }
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn sample() -> MyTags {
        MyTags {
            categories: vec![
                MyTagCategory {
                    id: 1,
                    name: "Clima".into(),
                    tags: vec![
                        MyTag {
                            id: 2,
                            name: "Aquecer".into(),
                        },
                        MyTag {
                            id: 3,
                            name: "Pico — açaí".into(),
                        },
                    ],
                },
                MyTagCategory {
                    id: 4,
                    name: "Vocal".into(),
                    tags: vec![MyTag {
                        id: 5,
                        name: "Feminino".into(),
                    }],
                },
            ],
            assignments: vec![(10, 2), (10, 5), (11, 3)],
        }
    }

    fn ids() -> BTreeSet<u32> {
        [10, 11].into()
    }

    #[test]
    fn ida_e_volta_preserva_categorias_etiquetas_e_ligacoes() {
        let bytes = build_export_ext_pdb(&sample(), &ids()).unwrap();
        assert_eq!(read_export_ext_pdb(&bytes).unwrap(), sample());
    }

    #[test]
    fn muitas_etiquetas_atravessam_paginas() {
        let tags = MyTags {
            categories: vec![MyTagCategory {
                id: 1,
                name: "C".into(),
                tags: (2..400)
                    .map(|i| MyTag {
                        id: i,
                        name: format!("etiqueta {i}"),
                    })
                    .collect(),
            }],
            assignments: (2..400).map(|i| (10, i)).collect(),
        };
        let bytes = build_export_ext_pdb(&tags, &ids()).unwrap();
        assert_eq!(read_export_ext_pdb(&bytes).unwrap(), tags);
    }

    #[test]
    fn ligacao_com_faixa_ou_etiqueta_inexistente_e_recusada() {
        let mut t = sample();
        t.assignments.push((99, 2));
        assert_eq!(validate(&t, &ids()), Err(ExtError::UnknownTrack(99)));
        let mut t = sample();
        t.assignments.push((10, 99));
        assert_eq!(validate(&t, &ids()), Err(ExtError::UnknownTag(99)));
        let mut t = sample();
        t.assignments.push((10, 2));
        assert_eq!(
            validate(&t, &ids()),
            Err(ExtError::DuplicateAssignment(10, 2))
        );
    }

    #[test]
    fn id_repetido_ou_zero_e_recusado() {
        let mut t = sample();
        t.categories[1].id = 2;
        assert_eq!(validate(&t, &ids()), Err(ExtError::BadId(2)));
        let mut t = sample();
        t.categories[0].tags[0].id = 0;
        assert_eq!(validate(&t, &ids()), Err(ExtError::BadId(0)));
    }

    #[test]
    fn sem_my_tags_esta_vazio() {
        assert!(MyTags::default().is_empty());
        assert!(!sample().is_empty());
    }
}
