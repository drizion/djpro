//! Comparação com um pendrive de controle (exportado pelo Rekordbox com as mesmas faixas) e,
//! quando não há controle, as regras fixas do formato.

use std::collections::BTreeMap;
use std::io;

use super::anlz::{self, Kind, SectionInfo, TrackAnlz};
use super::pdb::{PdbCheck, RawRow};
use super::{PDB_PATH, Report, Severity, Volume};
use crate::analysis_path::analysis_dir;
use crate::onelibrary::inspect;
use crate::pdb::reference;
use crate::pdb::rows::{self, Track, table};

/// A linha confere com a de referência (a linha pode trazer zeros de alinhamento no fim).
fn same_row(row: &[u8], reference: &[u8]) -> bool {
    row.starts_with(reference) && row[reference.len()..].iter().all(|b| *b == 0)
}

fn reference_rows(ty: u32) -> Option<&'static [&'static [u8]]> {
    match ty {
        table::COLUMNS => Some(reference::COLUMNS),
        table::CATEGORIES => Some(reference::CATEGORIES),
        table::SORTS => Some(reference::SORTS),
        _ => None,
    }
}

/// Sem pendrive de controle: as tabelas de referência existem e as colunas são as do Rekordbox
/// (**Real**: idênticas às de um export real do 7.2). Categorias e ordenações variam com os
/// ajustes do DJ e só precisam existir.
pub(super) fn check_reference_rules(p: &PdbCheck, r: &mut Report) {
    for ty in [table::COLUMNS, table::CATEGORIES, table::SORTS] {
        let rows = p.tables.get(&ty).map_or(&[][..], Vec::as_slice);
        if rows.is_empty() {
            r.error(
                PDB_PATH,
                format!("tabela {ty}"),
                "linhas de referência do navegador",
                "vazia ou ausente",
            );
        }
    }
    if let Some(rows) = p.tables.get(&table::COLUMNS) {
        let want = reference::COLUMNS;
        let ok =
            rows.len() == want.len() && rows.iter().zip(want).all(|(a, b)| same_row(&a.bytes, b));
        if !ok && !rows.is_empty() {
            r.warn(
                PDB_PATH,
                "tabela 16 · colunas",
                format!("as {} colunas do Rekordbox 7.2", want.len()),
                format!("{} linhas, alguma diferente", rows.len()),
            );
        }
    }
}

fn file_name_of(t: &Track) -> String {
    t.text[rows::slot::FILENAME].to_lowercase()
}

/// Passa a gravidade para aviso: se o validador reprova o que o Rekordbox gravou, quem pode estar
/// errado é a regra, não o pendrive de controle.
fn demote(findings: Vec<super::Finding>, into: &mut Report) {
    for mut f in findings {
        f.severity = Severity::Warning;
        f.file = format!("controle:{}", f.file);
        into.findings.push(f);
    }
}

pub(super) fn compare(
    ctrl: &mut dyn Volume,
    ours: Option<&PdbCheck>,
    our_tracks: &[&Track],
    our_anlz: &BTreeMap<u32, TrackAnlz>,
    r: &mut Report,
) {
    let bytes = match ctrl.read(PDB_PATH) {
        Ok(b) => b,
        Err(e) => {
            let what = if e.kind() == io::ErrorKind::NotFound {
                "ausente".to_string()
            } else {
                e.to_string()
            };
            r.warn(
                "controle:export.pdb",
                "arquivo",
                "export.pdb do Rekordbox",
                what,
            );
            return;
        }
    };
    // O próprio validador roda no controle: o pendrive do Rekordbox deve passar sem erros.
    let mut scratch = Report::default();
    let Some(control) = super::pdb::check(&bytes, PDB_PATH, &mut scratch) else {
        demote(scratch.findings, r);
        return;
    };
    demote(scratch.findings, r);
    let Some(ours) = ours else { return };
    let file = "controle:export.pdb";

    if ours.page_size != control.page_size {
        r.warn(
            file,
            "tamanho da página",
            control.page_size.to_string(),
            ours.page_size,
        );
    }
    if ours.table_order != control.table_order {
        r.warn(
            file,
            "tabelas, na ordem do cabeçalho",
            format!("{:?}", control.table_order),
            format!("{:?}", ours.table_order),
        );
    }
    for ty in [table::COLUMNS, table::CATEGORIES, table::SORTS] {
        let (a, b) = (ours.tables.get(&ty), control.tables.get(&ty));
        let (Some(a), Some(b)) = (a, b) else { continue };
        let want: Vec<&RawRow> = b.iter().collect();
        let same = a.len() == want.len()
            && a.iter()
                .zip(&want)
                .all(|(x, y)| same_row(&x.bytes, &y.bytes) || same_row(&y.bytes, &x.bytes));
        if !same {
            // Categorias e ordenações mudam com os ajustes do DJ no aparelho, então só avisa.
            r.add(
                Severity::Warning,
                file,
                format!("tabela {ty} · linhas de referência"),
                format!("{} linhas iguais às do controle", want.len()),
                format!("{} linhas, alguma diferente", a.len()),
            );
        }
        let _ = reference_rows(ty);
    }

    // Casa as faixas pelo nome do arquivo.
    let mut by_name: BTreeMap<String, &Track> = BTreeMap::new();
    for t in &control.tracks {
        by_name.insert(file_name_of(t), t);
    }
    for t in our_tracks {
        let Some(c) = by_name.get(&file_name_of(t)) else {
            continue;
        };
        r.stats.control_matched += 1;
        compare_track(ctrl, t, c, our_anlz.get(&t.id), r);
    }
    if r.stats.control_matched == 0 && !our_tracks.is_empty() {
        r.warn(
            file,
            "faixas em comum",
            "ao menos uma faixa com o mesmo nome de arquivo",
            "nenhuma",
        );
    }
}

fn compare_track(
    ctrl: &mut dyn Volume,
    ours: &Track,
    control: &Track,
    our_anlz: Option<&TrackAnlz>,
    r: &mut Report,
) {
    let file = format!("controle:faixa {}", ours.text[rows::slot::FILENAME]);
    let diff = |what: &str, want: String, got: String, r: &mut Report| {
        if want != got {
            r.warn(&file, what, want, got);
        }
    };
    diff(
        "tipo de arquivo",
        control.file_type.to_string(),
        ours.file_type.to_string(),
        r,
    );
    diff(
        "campo 0x56",
        control.unknown_56.to_string(),
        ours.unknown_56.to_string(),
        r,
    );
    diff(
        "campo 0x5c",
        control.unknown_5c.to_string(),
        ours.unknown_5c.to_string(),
        r,
    );
    diff(
        "content_link",
        format!("{:#x}", control.content_link),
        format!("{:#x}", ours.content_link),
        r,
    );
    diff(
        "taxa de amostragem",
        control.sample_rate.to_string(),
        ours.sample_rate.to_string(),
        r,
    );
    diff(
        "profundidade",
        control.sample_depth.to_string(),
        ours.sample_depth.to_string(),
        r,
    );
    diff(
        "duração (s)",
        control.duration_secs.to_string(),
        ours.duration_secs.to_string(),
        r,
    );
    diff(
        "tom (id)",
        control.key_id.to_string(),
        ours.key_id.to_string(),
        r,
    );
    if control.tempo_x100.abs_diff(ours.tempo_x100) > control.tempo_x100 / 100 {
        r.warn(
            &file,
            "BPM × 100 (tolerância de 1 %)",
            control.tempo_x100.to_string(),
            ours.tempo_x100.to_string(),
        );
    }
    // Quais textos o Rekordbox deixa vazios e nós preenchemos (ou o contrário).
    for (i, (a, b)) in control.text.iter().zip(&ours.text).enumerate() {
        if a.is_empty() != b.is_empty() {
            r.warn(
                &file,
                format!("texto {i} (vazio × preenchido)"),
                if a.is_empty() { "vazio" } else { "preenchido" },
                if b.is_empty() { "vazio" } else { "preenchido" },
            );
        }
    }

    // Arquivos de análise do controle.
    let analyze = control.analyze_path();
    let Some((dir, name)) = analyze.rsplit_once('/') else {
        return;
    };
    let stem = name.strip_suffix(".DAT").unwrap_or(name);
    let Some(ours_anlz) = our_anlz else { return };
    for (ext, kind, mine) in [
        ("DAT", Kind::Dat, &ours_anlz.dat),
        ("EXT", Kind::Ext, &ours_anlz.ext),
        ("2EX", Kind::Ex2, &ours_anlz.ex2),
    ] {
        let path = format!("{dir}/{stem}.{ext}");
        let Ok(bytes) = ctrl.read(path.trim_start_matches('/')) else {
            continue;
        };
        let mut scratch = Report::default();
        let theirs = anlz::check(
            &bytes,
            &path,
            kind,
            control.file_path(),
            control.duration_secs,
            &mut scratch,
        );
        demote(scratch.findings, r);
        let (Some(theirs), Some(mine)) = (theirs, mine) else {
            continue;
        };
        compare_sections(&format!("controle:{path}"), &theirs, mine, r);
    }
    let _ = analysis_dir;
}

/// Seções com tamanho de carga fixo no formato.
fn fixed_payload(fourcc: &[u8; 4]) -> bool {
    matches!(
        fourcc,
        b"PWAV" | b"PWV2" | b"PWV4" | b"PWV6" | b"PVBR" | b"PWVC"
    )
}

fn compare_sections(file: &str, control: &[SectionInfo], ours: &[SectionInfo], r: &mut Report) {
    let names = |v: &[SectionInfo]| {
        v.iter()
            .map(|s| String::from_utf8_lossy(&s.fourcc).into_owned())
            .collect::<Vec<_>>()
            .join(" ")
    };
    // O DJPro não gera `PQT2` nem `PSSI` (frases); o resto da ordem tem de ser a mesma.
    let known = |s: &&SectionInfo| !matches!(&s.fourcc, b"PQT2" | b"PSSI" | b"PVB2" | b"PVDI");
    let c: Vec<&SectionInfo> = control.iter().filter(known).collect();
    let o: Vec<&SectionInfo> = ours.iter().collect();
    if c.iter().map(|s| s.fourcc).ne(o.iter().map(|s| s.fourcc)) {
        r.warn(file, "sequência de seções", names(control), names(ours));
        return;
    }
    for (a, b) in c.iter().zip(&o) {
        let name = String::from_utf8_lossy(&a.fourcc).into_owned();
        if a.header_len != b.header_len {
            r.warn(
                file,
                format!("seção {name} · cabeçalho"),
                a.header_len.to_string(),
                b.header_len,
            );
        }
        if fixed_payload(&a.fourcc) && a.payload_len != b.payload_len {
            r.warn(
                file,
                format!("seção {name} · carga"),
                a.payload_len.to_string(),
                b.payload_len,
            );
        }
    }
}

/// `exportLibrary.db` do DJPro × o do pendrive de controle: lista só o que diverge (cabeçalho do
/// SQLite, esquema, tabelas de referência, `property` e o padrão de preenchimento das colunas).
/// Tudo é aviso: sem aparelho na mão não se sabe qual diferença importa (spec §14.2.8); o relatório
/// diz por onde começar quando o CDJ-3000X não listar as faixas.
pub(super) fn compare_one_library(ctrl: &mut dyn Volume, ours: Option<&[u8]>, r: &mut Report) {
    let file = "controle:exportLibrary.db";
    let Some(ours) = ours else { return };
    let bytes = match ctrl.read(super::ONE_LIBRARY_PATH) {
        Ok(b) => b,
        Err(e) => {
            let what = if e.kind() == io::ErrorKind::NotFound {
                "ausente (pendrive exportado por um Rekordbox anterior ao OneLibrary?)".to_string()
            } else {
                e.to_string()
            };
            r.warn(file, "arquivo", "exportLibrary.db do Rekordbox", what);
            return;
        }
    };
    let control = match inspect::profile(&bytes) {
        Ok(p) => p,
        Err(e) => {
            r.warn(file, "arquivo", "SQLCipher 4 legível", e);
            return;
        }
    };
    // Se o do próprio pendrive não abre, a leitura dele já reprovou.
    let Ok(ours) = inspect::profile(ours) else {
        return;
    };

    for d in inspect::compare(&control, &ours) {
        r.warn(file, d.field, d.control, d.ours);
    }
}
