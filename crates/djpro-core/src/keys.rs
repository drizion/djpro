//! Tom musical na roda Camelot (spec §7.6): para dizer se duas faixas combinam harmonicamente.
//!
//! Aceita a notação Camelot (`8A`, `08A`, `12B`), a da Open Key (`1m`, `1d`) não, e a musical
//! (`Am`, `A minor`, `F#m`, `Gb`, `Ebmaj`), com sustenidos e bemóis equivalentes.

/// Posição na roda: número 1–12 e letra (`A` = menor, `B` = maior).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Camelot {
    pub number: u8,
    pub minor: bool,
}

/// Como dois tons se relacionam para mixar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyRelation {
    /// Mesmo tom.
    Same,
    /// Vizinho na roda (±1 no número, mesma letra) ou relativo (mesmo número, outra letra).
    Compatible,
    /// Nenhuma das anteriores.
    Clash,
}

/// Número Camelot dos tons menores, por classe de altura (0 = C).
const MINOR: [u8; 12] = [5, 12, 7, 2, 9, 4, 11, 6, 1, 8, 3, 10];
/// Número Camelot dos tons maiores, por classe de altura (0 = C).
const MAJOR: [u8; 12] = [8, 3, 10, 5, 12, 7, 2, 9, 4, 11, 6, 1];

impl Camelot {
    /// Lê o tom em notação Camelot ou musical. `None` se não reconhece.
    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        let k = key.trim();
        if k.is_empty() {
            return None;
        }
        Self::parse_camelot(k).or_else(|| Self::parse_musical(k))
    }

    fn parse_camelot(k: &str) -> Option<Self> {
        // Corta no último *caractere* (não byte): `B♭` tem `♭` de 3 bytes.
        let (idx, _) = k.char_indices().next_back()?;
        let (num, letter) = k.split_at(idx);
        let minor = match letter {
            "A" | "a" => true,
            "B" | "b" => false,
            _ => return None,
        };
        let number: u8 = num.parse().ok()?;
        (1..=12).contains(&number).then_some(Self { number, minor })
    }

    fn parse_musical(k: &str) -> Option<Self> {
        let mut chars = k.chars();
        let pitch: i32 = match chars.next()?.to_ascii_uppercase() {
            'C' => 0,
            'D' => 2,
            'E' => 4,
            'F' => 5,
            'G' => 7,
            'A' => 9,
            'B' => 11,
            _ => return None,
        };
        let rest: String = chars.collect();
        let (shift, quality) = if let Some(r) = rest.strip_prefix(['#', '♯']) {
            (1, r)
        } else if let Some(r) = rest.strip_prefix(['♭', 'b']) {
            // `b` logo depois da nota é sempre bemol (`Bb`, `Ebm`, `Abmaj`).
            (-1, r)
        } else {
            (0, rest.as_str())
        };
        let q = quality.trim().to_ascii_lowercase();
        let minor = match q.as_str() {
            "" | "maj" | "major" | "dur" => false,
            "m" | "min" | "minor" | "moll" => true,
            _ => return None,
        };
        let pc = usize::try_from((pitch + shift).rem_euclid(12)).ok()?;
        Some(Self {
            number: if minor { MINOR[pc] } else { MAJOR[pc] },
            minor,
        })
    }

    /// Tom a partir da tônica (classe de altura, 0 = C) e do modo.
    #[must_use]
    pub fn from_pitch(pitch_class: u8, minor: bool) -> Self {
        let pc = usize::from(pitch_class % 12);
        Self {
            number: if minor { MINOR[pc] } else { MAJOR[pc] },
            minor,
        }
    }

    /// Tônica (classe de altura, 0 = C).
    #[must_use]
    pub fn pitch_class(self) -> u8 {
        let table = if self.minor { &MINOR } else { &MAJOR };
        table
            .iter()
            .position(|&n| n == self.number)
            .and_then(|p| u8::try_from(p).ok())
            .unwrap_or(0)
    }

    /// Nome musical (`Am`, `F#m`, `Eb`), com a grafia mais comum entre DJs.
    #[must_use]
    pub fn musical(self) -> String {
        const MAJOR_NAMES: [&str; 12] = [
            "C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
        ];
        const MINOR_NAMES: [&str; 12] = [
            "Cm", "C#m", "Dm", "Ebm", "Em", "Fm", "F#m", "Gm", "G#m", "Am", "Bbm", "Bm",
        ];
        let pc = usize::from(self.pitch_class());
        if self.minor {
            MINOR_NAMES[pc]
        } else {
            MAJOR_NAMES[pc]
        }
        .to_owned()
    }

    /// Relação harmônica entre dois tons.
    #[must_use]
    pub fn relation(self, other: Self) -> KeyRelation {
        if self == other {
            return KeyRelation::Same;
        }
        let diff = (i16::from(self.number) - i16::from(other.number)).rem_euclid(12);
        let neighbor = self.minor == other.minor && (diff == 1 || diff == 11);
        let relative = self.number == other.number;
        if neighbor || relative {
            KeyRelation::Compatible
        } else {
            KeyRelation::Clash
        }
    }
}

impl std::fmt::Display for Camelot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}", self.number, if self.minor { 'A' } else { 'B' })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn c(k: &str) -> String {
        Camelot::parse(k).map(|c| c.to_string()).unwrap_or_default()
    }

    #[test]
    fn does_not_panic_on_multibyte_suffix() {
        // Regressão RUST-H: cortar `B♭` por byte caía no meio do `♭`.
        assert_eq!(c("B♭"), "6B");
        assert_eq!(c("E♭m"), "2A");
        assert_eq!(c("♭"), "");
        assert_eq!(c("日本語"), "");
    }

    #[test]
    fn reads_camelot_and_musical_notation() {
        assert_eq!(c("8A"), "8A");
        assert_eq!(c("08a"), "8A");
        assert_eq!(c("12B"), "12B");
        assert_eq!(c("Am"), "8A");
        assert_eq!(c("A minor"), "8A");
        assert_eq!(c("C"), "8B");
        assert_eq!(c("F#m"), "11A");
        assert_eq!(c("Gbm"), "11A");
        assert_eq!(c("Bb"), "6B");
        assert_eq!(c("Ebm"), "2A");
        assert_eq!(c("D#m"), "2A");
        assert_eq!(c("Abmaj"), "4B");
        assert_eq!(c("B"), "1B");
        assert_eq!(c("Bm"), "10A");
        assert_eq!(c("13A"), "");
        assert_eq!(c("H"), "");
        assert_eq!(c(""), "");
    }

    #[test]
    fn pitch_and_musical_names_round_trip() {
        for pc in 0..12 {
            for minor in [false, true] {
                let k = Camelot::from_pitch(pc, minor);
                assert_eq!(k.pitch_class(), pc);
                assert_eq!(Camelot::parse(&k.musical()), Some(k));
            }
        }
        assert_eq!(Camelot::from_pitch(9, true).to_string(), "8A");
        assert_eq!(Camelot::parse("8A").unwrap().musical(), "Am");
        assert_eq!(Camelot::parse("6B").unwrap().musical(), "Bb");
    }

    #[test]
    fn relations_on_the_wheel() {
        let k = |s: &str| Camelot::parse(s).unwrap();
        assert_eq!(k("8A").relation(k("Am")), KeyRelation::Same);
        assert_eq!(k("8A").relation(k("9A")), KeyRelation::Compatible);
        assert_eq!(k("12A").relation(k("1A")), KeyRelation::Compatible);
        assert_eq!(k("8A").relation(k("8B")), KeyRelation::Compatible);
        assert_eq!(k("8A").relation(k("9B")), KeyRelation::Clash);
        assert_eq!(k("8A").relation(k("3A")), KeyRelation::Clash);
    }
}
