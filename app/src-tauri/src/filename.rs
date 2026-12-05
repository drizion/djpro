//! Extrair metadados do nome do arquivo (spec §10.4): prévia antes/depois e aplicação em lote
//! como **uma** ação do histórico (um Ctrl+Z desfaz tudo).

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use djpro_core::{history::Origin, ids::TrackId};
use djpro_db::{
    edit::{self, Edit, Field},
    query::{self, TrackRow},
};
use djpro_modules::builtin::pattern::{self, Pattern, Token};
use serde::Serialize;
use tauri::State;

use crate::{
    error::{IpcError, IpcResult},
    library::{ChangeResult, change_result},
    state::AppState,
};

#[derive(Debug, Serialize)]
pub(crate) struct PreviewField {
    field: &'static str,
    value: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct PreviewRow {
    id: TrackId,
    file_name: String,
    /// Padrão que casou (o detectado ou o pedido); `None` se nenhum casou.
    pattern: Option<String>,
    fields: Vec<PreviewField>,
}

/// Campos que viram metadado (o número da faixa é lido, mas descartado).
fn edit_field(t: Token) -> Option<Field> {
    match t {
        Token::Artist => Some(Field::Artist),
        Token::Title => Some(Field::Title),
        Token::Version => Some(Field::Version),
        Token::Bpm => Some(Field::Bpm),
        Token::Key => Some(Field::Key),
        Token::Track => None,
    }
}

fn file_name(rel_path: &str) -> &str {
    rel_path.rsplit('/').next().unwrap_or(rel_path)
}

/// Padrão pedido pelo usuário, ou `None` para detectar um por faixa.
fn compile(source: Option<&str>) -> IpcResult<Option<Pattern>> {
    source
        .filter(|s| !s.trim().is_empty())
        .map(|s| {
            Pattern::parse(s).map_err(|e| IpcError {
                code: "invalid-pattern",
                detail: e.to_string(),
            })
        })
        .transpose()
}

/// O que sai do nome do arquivo de uma faixa.
fn extract(row: &TrackRow, custom: Option<&Pattern>) -> (Option<String>, Vec<(Field, String)>) {
    let stem = pattern::stem(file_name(&row.rel_path));
    let found = match custom {
        Some(p) => p.captures(stem).map(|c| (p.to_string(), c)),
        None => pattern::detect(stem).map(|(p, c)| (p.to_string(), c)),
    };
    match found {
        Some((src, caps)) => (
            Some(src),
            caps.into_iter()
                .filter_map(|(t, v)| edit_field(t).map(|f| (f, v)))
                .collect(),
        ),
        None => (None, Vec::new()),
    }
}

/// Mostra o que seria extraído de cada faixa, sem alterar nada.
#[tauri::command]
pub(crate) fn filename_preview(
    state: State<'_, AppState>,
    ids: Vec<TrackId>,
    pattern: Option<String>,
) -> IpcResult<Vec<PreviewRow>> {
    let custom = compile(pattern.as_deref())?;
    let rows = state.with_db(|c| query::tracks_by_ids(c, &ids))?;
    Ok(rows
        .iter()
        .map(|r| {
            let (matched, fields) = extract(r, custom.as_ref());
            PreviewRow {
                id: r.id,
                file_name: file_name(&r.rel_path).to_owned(),
                pattern: matched,
                fields: fields
                    .into_iter()
                    .map(|(f, value)| PreviewField {
                        field: f.key(),
                        value,
                    })
                    .collect(),
            }
        })
        .collect())
}

fn is_empty(row: &TrackRow, f: Field) -> bool {
    match f {
        Field::Artist => row.artist.is_none(),
        Field::Title => row.title.is_none(),
        Field::Version => row.version.is_none(),
        Field::Bpm => row.bpm.is_none(),
        Field::Key => row.key.is_none(),
        _ => true,
    }
}

/// Aplica a extração. `fields` limita quais campos são gravados; sem `overwrite`, só preenche
/// os que estão vazios na faixa.
#[tauri::command]
pub(crate) fn filename_apply(
    state: State<'_, AppState>,
    ids: Vec<TrackId>,
    pattern: Option<String>,
    fields: Vec<String>,
    overwrite: bool,
) -> IpcResult<ChangeResult> {
    let custom = compile(pattern.as_deref())?;
    let wanted: Vec<Field> = fields.iter().filter_map(|k| Field::from_key(k)).collect();
    state.with_db(|c| {
        let rows = query::tracks_by_ids(c, &ids)?;
        let items: Vec<(TrackId, Vec<Edit>)> = rows
            .iter()
            .map(|r| {
                let edits = extract(r, custom.as_ref())
                    .1
                    .into_iter()
                    .filter(|(f, _)| wanted.contains(f) && (overwrite || is_empty(r, *f)))
                    .map(|(field, v)| Edit {
                        field,
                        value: Some(v),
                    })
                    .collect();
                (r.id, edits)
            })
            .filter(|(_, e): &(TrackId, Vec<Edit>)| !e.is_empty())
            .collect();
        let now = jiff::Timestamp::now().as_second();
        let action = edit::apply_each(
            c,
            &items,
            "history-filename",
            &Origin::User,
            Some("library"),
            now,
        )?;
        change_result(c, action)
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn row(path: &str, artist: Option<&str>) -> TrackRow {
        TrackRow {
            id: TrackId(1),
            rel_path: path.into(),
            title: None,
            artist: artist.map(Into::into),
            album: None,
            version: None,
            genre_id: None,
            genre: None,
            genre_color: None,
            genre_state: djpro_db::genre_state::GenreState::File,
            rating: 0,
            bpm: None,
            key: None,
            year: None,
            comment: None,
            duration_ms: None,
            format: "wav".into(),
            bitrate: None,
            status: "ok".into(),
            dirty: false,
            review: false,
            artwork: None,
            energy: None,
            lufs: None,
        }
    }

    #[test]
    fn detects_per_file_and_drops_track_number() {
        let (p, f) = extract(
            &row("Pasta/01 - Fisher - Losing It (Extended Mix).wav", None),
            None,
        );
        assert_eq!(
            p.as_deref(),
            Some("{track} - {artist} - {title} ({version})")
        );
        assert_eq!(
            f,
            vec![
                (Field::Artist, "Fisher".to_owned()),
                (Field::Title, "Losing It".to_owned()),
                (Field::Version, "Extended Mix".to_owned()),
            ]
        );
    }

    #[test]
    fn custom_pattern_overrides_detection() {
        let custom = compile(Some("{title} by {artist}")).unwrap();
        let (_, f) = extract(&row("Losing It by Fisher.mp3", None), custom.as_ref());
        assert_eq!(f[0], (Field::Title, "Losing It".to_owned()));
        assert_eq!(f[1], (Field::Artist, "Fisher".to_owned()));
        // Nome que não casa não extrai nada.
        assert!(
            extract(&row("outra coisa.mp3", None), custom.as_ref())
                .0
                .is_none()
        );
        assert!(compile(Some("{nada}")).is_err());
    }

    #[test]
    fn fill_only_empty_unless_overwriting() {
        let r = row("Fisher - Losing It.wav", Some("Outro"));
        assert!(!is_empty(&r, Field::Artist));
        assert!(is_empty(&r, Field::Title));
    }
}
