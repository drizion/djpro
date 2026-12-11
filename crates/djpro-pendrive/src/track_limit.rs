//! Limite de faixas do `export.pdb` (issue #99, spec §14.2.8).
//!
//! O índice do `export.pdb` dos CDJ/XDJ antigos passa de cerca de 10.000 faixas em condições que
//! não conseguimos garantir: a pista vem de ferramentas da comunidade (cdj-tool) e **não foi
//! validada em aparelho** (teste em hardware previsto para a semana de 2026-12-14). Até lá o
//! DJPro recusa a exportação acima do limite em vez de gravar um pendrive que pode ficar
//! inválido. O número é uma constante só, fácil de ajustar depois do teste.

/// Máximo de faixas num pendrive DJPro. Acima disso a prévia é recusada.
pub const MAX_TRACKS: usize = 10_000;

/// Catálogo com faixas demais para o `export.pdb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("o catálogo tem {count} faixas e o limite do pendrive é {max}")]
pub struct TooManyTracks {
    /// Faixas que se queria gravar.
    pub count: usize,
    /// Limite vigente ([`MAX_TRACKS`]).
    pub max: usize,
}

impl TooManyTracks {
    /// Código estável para a UI (`erro-<código>` nos textos).
    #[must_use]
    pub const fn code(&self) -> &'static str {
        "pendrive-track-limit"
    }
}

/// Confere se `count` faixas cabem no `export.pdb`.
///
/// # Errors
///
/// [`TooManyTracks`] se `count` passa de [`MAX_TRACKS`] (exatamente 10.000 ainda passa).
pub const fn check(count: usize) -> Result<(), TooManyTracks> {
    if count > MAX_TRACKS {
        Err(TooManyTracks {
            count,
            max: MAX_TRACKS,
        })
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_limite_passa_e_um_acima_recusa() {
        assert!(check(0).is_ok());
        assert!(check(MAX_TRACKS).is_ok());
        let Err(e) = check(MAX_TRACKS + 1) else {
            panic!("deveria recusar");
        };
        assert_eq!((e.count, e.max), (MAX_TRACKS + 1, MAX_TRACKS));
        assert_eq!(e.code(), "pendrive-track-limit");
    }
}
