//! Gerenciador de gêneros (spec §11): cada comando é uma ação do histórico, desfazível.

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use djpro_core::{history::Origin, ids::GenreId};
use djpro_db::{
    edit::{self, ActionSummary},
    genres,
};
use serde::Serialize;
use tauri::State;

use crate::{
    error::IpcResult,
    state::{AppState, guard},
};

/// Resultado de uma operação de gênero. Sem linhas de faixas: a UI recarrega a tabela, já que
/// renomear ou mesclar pode mexer em milhares de faixas.
#[derive(Debug, Serialize)]
pub(crate) struct GenreResult {
    action: Option<ActionSummary>,
    can_undo: bool,
    can_redo: bool,
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

fn result(
    c: &rusqlite::Connection,
    action: Option<ActionSummary>,
) -> Result<GenreResult, djpro_db::Error> {
    let (can_undo, can_redo) = edit::can_undo_redo(c)?;
    Ok(GenreResult {
        action,
        can_undo,
        can_redo,
    })
}

/// Mudou a organização dos gêneros: o modelo guardado não sabe mais quem é família de quem.
fn forget_model(state: &AppState) {
    *guard(&state.genre_model) = None;
}

/// Resultado de agrupar: a família que ficou (nova ou já existente) e o resto como em [`GenreResult`].
#[derive(Debug, Serialize)]
pub(crate) struct GroupResult {
    family: i64,
    #[serde(flatten)]
    result: GenreResult,
}

/// Agrupa gêneros numa família (spec §11.2.4, subgênero): `family_id` usa um gênero que já
/// existe; sem ele, cria `family_name`. `duplicates` são mesclados na família.
#[tauri::command]
pub(crate) fn genre_group(
    state: State<'_, AppState>,
    family_id: Option<GenreId>,
    family_name: Option<String>,
    family_color: Option<String>,
    styles: Vec<GenreId>,
    duplicates: Vec<GenreId>,
) -> IpcResult<GroupResult> {
    let name = family_name.unwrap_or_default();
    let target = match family_id {
        Some(id) => genres::FamilyTarget::Existing(id),
        None => genres::FamilyTarget::New {
            name: &name,
            color: family_color.as_deref(),
        },
    };
    let out = state.with_db(|c| {
        let (family, a) =
            genres::group_family(c, &target, &styles, &duplicates, &Origin::User, now())?;
        Ok(GroupResult {
            family: family.0,
            result: result(c, Some(a))?,
        })
    })?;
    forget_model(&state);
    Ok(out)
}

/// Põe um gênero numa família ou o tira dela (`parent` vazio).
#[tauri::command]
pub(crate) fn genre_set_parent(
    state: State<'_, AppState>,
    id: GenreId,
    parent: Option<GenreId>,
) -> IpcResult<GenreResult> {
    let out = state.with_db(|c| {
        let a = genres::set_parent(c, id, parent, &Origin::User, now())?;
        result(c, a)
    })?;
    forget_model(&state);
    Ok(out)
}

#[tauri::command]
pub(crate) fn genre_create(
    state: State<'_, AppState>,
    name: String,
    color: Option<String>,
) -> IpcResult<GenreResult> {
    state.with_db(|c| {
        let (_, a) = genres::create(c, &name, color.as_deref(), &Origin::User, now())?;
        result(c, Some(a))
    })
}

#[tauri::command]
pub(crate) fn genre_rename(
    state: State<'_, AppState>,
    id: GenreId,
    name: String,
) -> IpcResult<GenreResult> {
    state.with_db(|c| {
        let a = genres::rename(c, id, &name, &Origin::User, now())?;
        result(c, a)
    })
}

#[tauri::command]
pub(crate) fn genre_set_color(
    state: State<'_, AppState>,
    id: GenreId,
    color: String,
) -> IpcResult<GenreResult> {
    state.with_db(|c| {
        let a = genres::set_color(c, id, &color, &Origin::User, now())?;
        result(c, a)
    })
}

#[tauri::command]
pub(crate) fn genre_set_favorite(
    state: State<'_, AppState>,
    id: GenreId,
    favorite: bool,
) -> IpcResult<GenreResult> {
    state.with_db(|c| {
        let a = genres::set_favorite(c, id, favorite, &Origin::User, now())?;
        result(c, a)
    })
}

#[tauri::command]
pub(crate) fn genre_merge(
    state: State<'_, AppState>,
    from: GenreId,
    into: GenreId,
) -> IpcResult<GenreResult> {
    state.with_db(|c| {
        let a = genres::merge(c, from, into, &Origin::User, now())?;
        result(c, Some(a))
    })
}

#[tauri::command]
pub(crate) fn genre_delete(
    state: State<'_, AppState>,
    id: GenreId,
    destination: Option<GenreId>,
) -> IpcResult<GenreResult> {
    state.with_db(|c| {
        let a = genres::delete(c, id, destination, &Origin::User, now())?;
        result(c, Some(a))
    })
}

/// Resultado de apagar os gêneros sem música: quantos saíram e o resto como em [`GenreResult`].
#[derive(Debug, Serialize)]
pub(crate) struct DeleteEmptyResult {
    deleted: usize,
    #[serde(flatten)]
    result: GenreResult,
}

/// Apaga, numa só ação (desfazível), os gêneros sem nenhuma faixa que não são favoritos.
#[tauri::command]
pub(crate) fn genre_delete_empty(state: State<'_, AppState>) -> IpcResult<DeleteEmptyResult> {
    let out = state.with_db(|c| {
        let done = genres::delete_empty(c, &Origin::User, now())?;
        let (deleted, action) = match done {
            Some((n, a)) => (n, Some(a)),
            None => (0, None),
        };
        Ok(DeleteEmptyResult {
            deleted,
            result: result(c, action)?,
        })
    })?;
    if out.deleted > 0 {
        forget_model(&state);
    }
    Ok(out)
}

/// O que se grava na tag de gênero dos arquivos de uma faixa que está num estilo (spec §11.2.4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum GenreTagMode {
    /// O nome do gênero como está ("Funk Bruxaria"): o que sempre foi gravado.
    #[default]
    Style,
    /// "Funk; Bruxaria": quem filtra pela família em outro programa ainda acha a faixa.
    FamilyStyle,
    /// Só a família ("Funk").
    Family,
}

/// O nome do estilo sem o da família na frente ("Funk Bruxaria" → "Bruxaria").
pub(crate) fn short_style_name<'a>(style: &'a str, family: &str) -> &'a str {
    let sep = |c: char| c.is_whitespace() || "-–—:/_·".contains(c);
    let (s, f) = (style.trim(), family.trim());
    if f.is_empty() || s.len() <= f.len() || !s.is_char_boundary(f.len()) {
        return s;
    }
    let (head, rest) = s.split_at(f.len());
    let rest_trimmed = rest.trim_start_matches(sep);
    if head.to_lowercase() == f.to_lowercase() && rest.starts_with(sep) && !rest_trimmed.is_empty()
    {
        rest_trimmed
    } else {
        s
    }
}

impl GenreTagMode {
    /// O texto da tag para o gênero `genre` cuja família é `family` (se for estilo).
    pub(crate) fn tag(self, genre: &str, family: Option<&str>) -> String {
        let Some(family) = family else {
            return genre.to_owned();
        };
        match self {
            Self::Style => genre.to_owned(),
            Self::FamilyStyle => format!("{family}; {}", short_style_name(genre, family)),
            Self::Family => family.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_names_drop_the_family_prefix_only_when_something_is_left() {
        assert_eq!(short_style_name("Funk Bruxaria", "Funk"), "Bruxaria");
        assert_eq!(short_style_name("FUNK - Berimbau", "Funk"), "Berimbau");
        assert_eq!(short_style_name("Funk", "Funk"), "Funk");
        assert_eq!(short_style_name("Funkeiro", "Funk"), "Funkeiro");
        assert_eq!(short_style_name("Favela Bass", "Funk"), "Favela Bass");
        assert_eq!(short_style_name("Funkão", "Fun"), "Funkão");
    }

    #[test]
    fn tag_modes_format_the_genre() {
        let g = "Funk Bruxaria";
        assert_eq!(GenreTagMode::Style.tag(g, Some("Funk")), "Funk Bruxaria");
        assert_eq!(
            GenreTagMode::FamilyStyle.tag(g, Some("Funk")),
            "Funk; Bruxaria"
        );
        assert_eq!(GenreTagMode::Family.tag(g, Some("Funk")), "Funk");
        // Fora de família nada muda.
        assert_eq!(GenreTagMode::Family.tag("House", None), "House");
    }
}
