//! Retrato estrutural de um `exportLibrary.db` e comparação entre dois retratos (spec §14.2.8).
//!
//! Serve para a pergunta "por que o aparelho não mostra as playlists do Pendrive DJPro?": em vez de
//! olhar tabela por tabela, compara-se o banco que o DJPro gravou com o de um pendrive exportado
//! pelo Rekordbox 7.3+ (o *controle*) e lista-se **só o que diverge**: cabeçalho do SQLite,
//! esquema, tabelas de referência, `property` e o padrão de preenchimento das colunas.
//!
//! Tudo é diferença, não erro: sem aparelho na mão não se sabe qual divergência importa. O
//! relatório diz onde olhar primeiro quando o 3000X não listar as faixas.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::Connection;
use rusqlite::types::ValueRef;

use super::{key, sqlcipher};

/// Tabelas de referência: o conteúdo todo (e não só o padrão) é comparado.
const REFERENCE_TABLES: &[&str] = &["menuItem", "category", "sort", "color", "key"];

/// Tabelas de dados: compara-se que colunas costumam vir preenchidas.
const DATA_TABLES: &[&str] = &[
    "content",
    "cue",
    "playlist",
    "playlist_content",
    "album",
    "artist",
    "genre",
    "label",
    "image",
];

/// Colunas de código/sinalizador: o conjunto de valores usados é comparado.
const CODE_COLUMNS: &[(&str, &str)] = &[
    ("content", "fileType"),
    ("content", "analysedBits"),
    ("content", "contentLink"),
    ("content", "hasModified"),
    ("content", "masterDbId"),
    ("content", "isHotCueAutoLoadOn"),
    ("content", "isKuvoDeliverStatusOn"),
    ("content", "cueUpdateCount"),
    ("content", "analysisDataUpdateCount"),
    ("content", "informationUpdateCount"),
    ("cue", "kind"),
    ("cue", "isActiveLoop"),
    ("playlist", "attribute"),
    ("playlist", "image_id"),
    ("property", "dbVersion"),
    ("property", "backGroundColorType"),
    ("property", "myTagMasterDBID"),
];

/// Quanto uma coluna vem preenchida nas linhas de uma tabela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    /// A tabela não tem linhas: nada a dizer.
    NoRows,
    /// Nenhuma linha preenche a coluna (`NULL` ou texto vazio).
    Never,
    /// Todas as linhas preenchem.
    Always,
    /// Algumas sim, outras não.
    Mixed,
}

impl Fill {
    /// Texto para o relatório.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::NoRows => "sem linhas",
            Self::Never => "nunca preenchida",
            Self::Always => "sempre preenchida",
            Self::Mixed => "às vezes preenchida",
        }
    }
}

/// O que se sabe de um `exportLibrary.db`, sem os dados das faixas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Profile {
    /// Campos do cabeçalho do SQLite (tamanho da página, reserva, modo do diário…).
    pub header: BTreeMap<String, String>,
    /// `CREATE` de cada tabela/índice, com espaços normalizados.
    pub schema: BTreeMap<String, String>,
    /// Linhas das tabelas de referência, uma cadeia por linha, ordenadas.
    pub reference: BTreeMap<String, Vec<String>>,
    /// `tabela.coluna` → preenchimento.
    pub fill: BTreeMap<String, Fill>,
    /// `tabela.coluna` → valores distintos (colunas de código), ordenados.
    pub codes: BTreeMap<String, BTreeSet<String>>,
    /// Número de linhas por tabela.
    pub rows: BTreeMap<String, u64>,
}

/// Uma divergência entre o retrato do DJPro e o do controle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    /// Onde (`cabeçalho · escrita`, `esquema · cue`, `content.analysisDataFilePath`…).
    pub field: String,
    /// O que o controle (Rekordbox) tem.
    pub control: String,
    /// O que o DJPro grava.
    pub ours: String,
}

fn render(v: ValueRef<'_>) -> String {
    match v {
        ValueRef::Null => "NULL".to_owned(),
        ValueRef::Integer(i) => i.to_string(),
        ValueRef::Real(f) => f.to_string(),
        ValueRef::Text(t) => format!("{:?}", String::from_utf8_lossy(t)),
        ValueRef::Blob(b) => format!("blob({})", b.len()),
    }
}

fn filled(v: ValueRef<'_>) -> bool {
    match v {
        ValueRef::Null => false,
        ValueRef::Text(t) => !t.is_empty(),
        _ => true,
    }
}

fn header_fields(plain: &[u8]) -> BTreeMap<String, String> {
    let be32 = |at: usize| {
        plain
            .get(at..at + 4)
            .and_then(|b| <[u8; 4]>::try_from(b).ok())
            .map_or(0, u32::from_be_bytes)
    };
    let mut h = BTreeMap::new();
    let byte = |at: usize| plain.get(at).copied().unwrap_or(0);
    let page = plain
        .get(16..18)
        .and_then(|b| <[u8; 2]>::try_from(b).ok())
        .map_or(0, u16::from_be_bytes);
    h.insert("tamanho da página".into(), page.to_string());
    h.insert(
        "versão de escrita (1 = diário, 2 = WAL)".into(),
        byte(18).to_string(),
    );
    h.insert(
        "versão de leitura (1 = diário, 2 = WAL)".into(),
        byte(19).to_string(),
    );
    h.insert("reserva por página".into(), byte(20).to_string());
    h.insert("user_version".into(), be32(60).to_string());
    h.insert("application_id".into(), be32(68).to_string());
    h.insert("codificação do texto".into(), be32(56).to_string());
    h.insert("formato do esquema".into(), be32(44).to_string());
    h
}

fn normalize_sql(sql: &str) -> String {
    sql.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Quote de identificador do SQLite (os nomes vêm do próprio banco).
fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn columns(conn: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({})", quote(table)))?;
    stmt.query_map([], |r| r.get::<_, String>(1))?.collect()
}

fn table_exists(conn: &Connection, table: &str) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [table],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
}

/// Monta o retrato de uma imagem SQLite já decifrada.
///
/// # Errors
///
/// Se o SQLite não abrir a imagem.
pub fn profile_plain(plain: &[u8]) -> rusqlite::Result<Profile> {
    let mut profile = Profile {
        header: header_fields(plain),
        ..Profile::default()
    };
    // Banco em WAL só abre sem o `-shm` se tratado como diário clássico.
    let mut image = plain.to_vec();
    if image.len() > 19 {
        image[18] = 1;
        image[19] = 1;
    }
    let mut conn = Connection::open_in_memory()?;
    conn.deserialize_read_exact(
        rusqlite::MAIN_DB,
        std::io::Cursor::new(&image),
        image.len(),
        true,
    )?;

    let mut stmt = conn.prepare(
        "SELECT name, sql FROM sqlite_master WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%'",
    )?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (name, sql) = row?;
        profile.schema.insert(name, normalize_sql(&sql));
    }
    drop(stmt);

    for table in REFERENCE_TABLES {
        if !table_exists(&conn, table)? {
            continue;
        }
        let n = columns(&conn, table)?.len();
        let mut stmt = conn.prepare(&format!("SELECT * FROM {}", quote(table)))?;
        let mut rows: Vec<String> = stmt
            .query_map([], |r| {
                (0..n)
                    .map(|i| r.get_ref(i).map(render))
                    .collect::<rusqlite::Result<Vec<_>>>()
                    .map(|v| v.join(" | "))
            })?
            .collect::<rusqlite::Result<_>>()?;
        rows.sort();
        profile.reference.insert((*table).to_owned(), rows);
    }

    for table in DATA_TABLES.iter().chain(&["property"]) {
        if !table_exists(&conn, table)? {
            continue;
        }
        let cols = columns(&conn, table)?;
        let total: u64 = conn
            .query_row(&format!("SELECT count(*) FROM {}", quote(table)), [], |r| {
                r.get::<_, i64>(0)
            })?
            .try_into()
            .unwrap_or(0);
        profile.rows.insert((*table).to_owned(), total);
        for col in &cols {
            let mut stmt = conn.prepare(&format!("SELECT {} FROM {}", quote(col), quote(table)))?;
            let (mut yes, mut no) = (0_u64, 0_u64);
            let mut values = BTreeSet::new();
            let code = CODE_COLUMNS.contains(&(*table, col.as_str()));
            let mut q = stmt.query([])?;
            while let Some(r) = q.next()? {
                let v = r.get_ref(0)?;
                if filled(v) {
                    yes += 1;
                } else {
                    no += 1;
                }
                if code && values.len() < 64 {
                    values.insert(render(v));
                }
            }
            let fill = match (yes, no) {
                (0, 0) => Fill::NoRows,
                (0, _) => Fill::Never,
                (_, 0) => Fill::Always,
                _ => Fill::Mixed,
            };
            profile.fill.insert(format!("{table}.{col}"), fill);
            if code {
                profile.codes.insert(format!("{table}.{col}"), values);
            }
        }
    }
    Ok(profile)
}

/// Decifra o `exportLibrary.db` (senha do Rekordbox) e monta o retrato.
///
/// # Errors
///
/// Se a senha não servir, houver página com HMAC inválido ou o SQLite não abrir.
pub fn profile(bytes: &[u8]) -> Result<Profile, String> {
    let pass = key::passphrase().map_err(|e| e.to_string())?;
    let (plain, failures) =
        sqlcipher::decrypt_image(bytes, pass.as_bytes()).map_err(|e| e.to_string())?;
    if failures > 0 {
        return Err(format!("{failures} página(s) com HMAC inválido"));
    }
    profile_plain(&plain).map_err(|e| e.to_string())
}

fn join(set: &BTreeSet<String>) -> String {
    set.iter().cloned().collect::<Vec<_>>().join(", ")
}

/// Lista o que o DJPro (`ours`) faz diferente do Rekordbox (`control`). Vazio = nada a apontar.
#[must_use]
pub fn compare(control: &Profile, ours: &Profile) -> Vec<Diff> {
    let mut out = Vec::new();
    let mut push = |field: String, c: String, o: String| {
        out.push(Diff {
            field,
            control: c,
            ours: o,
        });
    };

    for (k, c) in &control.header {
        let o = ours.header.get(k).cloned().unwrap_or_default();
        if &o != c {
            push(format!("cabeçalho · {k}"), c.clone(), o);
        }
    }

    for (name, c) in &control.schema {
        match ours.schema.get(name) {
            None => push(format!("esquema · {name}"), c.clone(), "ausente".into()),
            Some(o) if o != c => push(format!("esquema · {name}"), c.clone(), o.clone()),
            Some(_) => {}
        }
    }
    for name in ours
        .schema
        .keys()
        .filter(|n| !control.schema.contains_key(*n))
    {
        push(
            format!("esquema · {name}"),
            "ausente".into(),
            "existe só no DJPro".into(),
        );
    }

    for (table, c) in &control.reference {
        let Some(o) = ours.reference.get(table) else {
            continue;
        };
        if o != c {
            let set_c: BTreeSet<&String> = c.iter().collect();
            let set_o: BTreeSet<&String> = o.iter().collect();
            let missing: Vec<&str> = set_c
                .difference(&set_o)
                .take(3)
                .map(|s| s.as_str())
                .collect();
            let extra: Vec<&str> = set_o
                .difference(&set_c)
                .take(3)
                .map(|s| s.as_str())
                .collect();
            push(
                format!("referência · {table}"),
                format!("{} linhas; só no controle: {missing:?}", c.len()),
                format!("{} linhas; só no DJPro: {extra:?}", o.len()),
            );
        }
    }

    for (col, c) in &control.fill {
        let o = ours.fill.get(col).copied().unwrap_or(Fill::NoRows);
        if *c == Fill::NoRows || o == Fill::NoRows || *c == o {
            continue;
        }
        push(
            format!("preenchimento · {col}"),
            c.label().into(),
            o.label().into(),
        );
    }

    for (col, c) in &control.codes {
        let Some(o) = ours.codes.get(col) else {
            continue;
        };
        if c.is_empty() || o.is_empty() {
            continue;
        }
        // Valores que o DJPro grava e o Rekordbox nunca gravou.
        let unknown: BTreeSet<String> = o.difference(c).cloned().collect();
        if !unknown.is_empty() {
            push(
                format!("valores · {col}"),
                format!("só {}", join(c)),
                format!("também {}", join(&unknown)),
            );
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::model::ExportLibrary;
    use crate::onelibrary::db::build_plain_image;

    fn library() -> ExportLibrary {
        ExportLibrary {
            device_name: "DJPro".into(),
            created_date: "2026-12-11".into(),
            master_db_id: 1,
            tracks: Vec::new(),
            playlists: Vec::new(),
        }
    }

    #[test]
    fn retrato_do_banco_vazio_tem_esquema_e_referencias() {
        let plain = build_plain_image(&library()).expect("monta");
        let p = profile_plain(&plain).expect("retrato");
        assert!(p.schema.contains_key("content"));
        assert!(p.schema.contains_key("index_playlist_content_playlist_id"));
        assert_eq!(p.reference["menuItem"].len(), 27);
        assert_eq!(p.header["reserva por página"], "80");
        assert_eq!(p.rows["content"], 0);
    }

    #[test]
    fn mesmo_banco_nao_diverge() {
        let plain = build_plain_image(&library()).expect("monta");
        let p = profile_plain(&plain).expect("retrato");
        assert_eq!(compare(&p, &p).len(), 0);
    }

    #[test]
    fn aponta_cabecalho_esquema_e_valores_diferentes() {
        let plain = build_plain_image(&library()).expect("monta");
        let ours = profile_plain(&plain).expect("retrato");
        let mut control = ours.clone();
        control
            .header
            .insert("versão de escrita (1 = diário, 2 = WAL)".into(), "2".into());
        control
            .schema
            .insert("cue".into(), "CREATE TABLE cue(outra integer)".into());
        control
            .schema
            .insert("novaTabela".into(), "CREATE TABLE novaTabela(a)".into());
        control
            .reference
            .insert("color".into(), vec!["99 | \"X\"".into()]);
        control.fill.insert("content.title".into(), Fill::Always);
        control
            .codes
            .insert("content.fileType".into(), BTreeSet::from(["1".to_owned()]));
        let mut ours = ours;
        ours.fill.insert("content.title".into(), Fill::Never);
        ours.codes.insert(
            "content.fileType".into(),
            BTreeSet::from(["1".to_owned(), "5".to_owned()]),
        );

        let fields: Vec<String> = compare(&control, &ours)
            .into_iter()
            .map(|d| d.field)
            .collect();
        assert!(
            fields
                .iter()
                .any(|f| f.starts_with("cabeçalho · versão de escrita"))
        );
        assert!(fields.contains(&"esquema · cue".to_owned()));
        assert!(fields.contains(&"esquema · novaTabela".to_owned()));
        assert!(fields.contains(&"referência · color".to_owned()));
        assert!(fields.contains(&"preenchimento · content.title".to_owned()));
        assert!(fields.contains(&"valores · content.fileType".to_owned()));
    }
}
