//! Internacionalização com Project Fluent (spec §16).
//!
//! Os arquivos `.ftl` ficam em `locales/<idioma>/` na raiz do repositório e são usados
//! **pelos dois lados**: este crate (mensagens geradas no núcleo/CLI) e a UI
//! (`@fluent/bundle`, importando os mesmos arquivos). Regra: nenhum texto visível ao
//! usuário fora dos `.ftl`.

use fluent_bundle::{FluentArgs, FluentResource, concurrent::FluentBundle};
use unic_langid::{LanguageIdentifier, langid};

/// Idioma padrão e de fallback.
pub const DEFAULT_LOCALE: LanguageIdentifier = langid!("pt-BR");

/// Arquivos embutidos por idioma. Para adicionar um idioma: criar a pasta em `locales/`
/// e uma entrada aqui; o teste `locales_have_same_keys` garante que nenhuma chave falte.
const LOCALES: &[(&str, &[(&str, &str)])] = &[(
    "pt-BR",
    &[
        ("app.ftl", include_str!("../../../locales/pt-BR/app.ftl")),
        (
            "inicio.ftl",
            include_str!("../../../locales/pt-BR/inicio.ftl"),
        ),
        (
            "biblioteca.ftl",
            include_str!("../../../locales/pt-BR/biblioteca.ftl"),
        ),
        (
            "erros.ftl",
            include_str!("../../../locales/pt-BR/erros.ftl"),
        ),
    ],
)];

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("idioma não suportado: {0}")]
    UnsupportedLocale(String),
    #[error("erro de sintaxe em {file}: {details}")]
    Syntax { file: String, details: String },
    #[error("mensagem duplicada em {file}: {details}")]
    Duplicate { file: String, details: String },
}

/// Tradutor para um idioma. Barato de consultar; criar uma vez por processo.
pub struct Localizer {
    bundle: FluentBundle<FluentResource>,
}

impl std::fmt::Debug for Localizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Localizer")
            .field("locales", &self.bundle.locales)
            .finish()
    }
}

impl Localizer {
    pub fn new(locale: &str) -> Result<Self, Error> {
        let (tag, files) = LOCALES
            .iter()
            .find(|(tag, _)| tag.eq_ignore_ascii_case(locale))
            .ok_or_else(|| Error::UnsupportedLocale(locale.to_owned()))?;
        let id: LanguageIdentifier = tag
            .parse()
            .map_err(|_| Error::UnsupportedLocale(locale.to_owned()))?;
        let mut bundle = FluentBundle::new_concurrent(vec![id]);
        // Sem marcas de isolamento Unicode: a UI cuida da direção do texto.
        bundle.set_use_isolating(false);
        for (file, src) in *files {
            let res =
                FluentResource::try_new((*src).to_owned()).map_err(|(_, errs)| Error::Syntax {
                    file: (*file).to_owned(),
                    details: format!("{errs:?}"),
                })?;
            bundle.add_resource(res).map_err(|errs| Error::Duplicate {
                file: (*file).to_owned(),
                details: format!("{errs:?}"),
            })?;
        }
        Ok(Self { bundle })
    }

    /// Traduz `key`. Se a chave não existir, devolve a própria chave (visível em testes/QA).
    pub fn t(&self, key: &str, args: Option<&FluentArgs<'_>>) -> String {
        let Some(pattern) = self.bundle.get_message(key).and_then(|m| m.value()) else {
            return key.to_owned();
        };
        let mut errors = Vec::new();
        self.bundle
            .format_pattern(pattern, args, &mut errors)
            .into_owned()
    }

    pub fn has(&self, key: &str) -> bool {
        self.bundle.has_message(key)
    }
}

/// Idiomas disponíveis (tags BCP 47).
pub fn available_locales() -> impl Iterator<Item = &'static str> {
    LOCALES.iter().map(|(tag, _)| *tag)
}

/// Todas as chaves de mensagem de um idioma (usado por testes e pelo lint de i18n).
pub fn message_ids(locale: &str) -> Vec<String> {
    let Some((_, files)) = LOCALES.iter().find(|(t, _)| *t == locale) else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for (_, src) in *files {
        if let Ok(res) = fluent_syntax::parser::parse(*src) {
            for entry in res.body {
                if let fluent_syntax::ast::Entry::Message(m) = entry {
                    ids.push(m.id.name.to_owned());
                }
            }
        }
    }
    ids.sort();
    ids
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn all_locales_parse() {
        for tag in available_locales() {
            Localizer::new(tag).unwrap();
        }
    }

    #[test]
    fn plurals_in_portuguese() {
        let l = Localizer::new("pt-BR").unwrap();
        let mut a = FluentArgs::new();
        a.set("count", 1);
        assert_eq!(l.t("scan-result", Some(&a)), "1 música encontrada");
        a.set("count", 2847);
        assert!(
            l.t("scan-result", Some(&a))
                .ends_with("músicas encontradas")
        );
    }

    #[test]
    fn locales_have_same_keys() {
        let reference = message_ids(DEFAULT_LOCALE.to_string().as_str());
        assert_ne!(reference.len(), 0, "nenhuma chave no idioma padrão");
        for tag in available_locales() {
            assert_eq!(message_ids(tag), reference, "chaves divergentes em {tag}");
        }
    }

    #[test]
    fn missing_key_returns_key() {
        let l = Localizer::new("pt-BR").unwrap();
        assert_eq!(l.t("nao-existe", None), "nao-existe");
    }
}
