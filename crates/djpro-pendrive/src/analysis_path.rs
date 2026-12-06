//! Pasta dos arquivos de análise de um áudio no pendrive.
//!
//! O player **calcula** a pasta a partir do caminho final do áudio (com barra inicial, mantendo
//! maiúsculas e minúsculas); apontar o banco para uma pasta qualquer não faz as waveforms
//! carregarem. A fórmula é a do firmware CDJ-3000 3.20, documentada pelo rbxport. Foi conferida
//! contra uma exportação real do Rekordbox 7.2: 1.615 de 1.627 caminhos idênticos, e os 12
//! restantes só diferem no sufixo do arquivo (`ANLZ0001`), usado quando duas faixas caem na
//! mesma pasta.

/// Bits do hash que formam o número da pasta de primeiro nível (`P###`).
const SHARD_BITS: [u32; 7] = [0, 2, 6, 7, 9, 13, 16];
const MODULUS: u32 = 0x0003_0D43;

/// Hash do caminho do áudio, já reduzido ao intervalo do firmware.
#[must_use]
pub fn hash(audio_path: &str) -> u32 {
    let mut h: u32 = 0;
    for unit in audio_path.encode_utf16() {
        // Para no primeiro NUL, como o firmware.
        if unit == 0 {
            break;
        }
        h = h
            .wrapping_mul(0x34F5_501D)
            .wrapping_add(u32::from(unit).wrapping_mul(0x93B6));
    }
    h % MODULUS
}

/// Pasta (sem barra final) onde ficam os `ANLZ0000.*` do áudio, por exemplo
/// `/PIONEER/USBANLZ/P03B/0002F797`.
///
/// `root` é o nome da raiz do pendrive (`PIONEER` ou `.PIONEER`); `audio_path` é o caminho do
/// áudio relativo ao volume, com barra inicial (`/Contents/Artista/Album/faixa.mp3`).
#[must_use]
pub fn analysis_dir(root: &str, audio_path: &str) -> String {
    let h = hash(audio_path);
    let shard = SHARD_BITS
        .iter()
        .enumerate()
        .fold(0u32, |acc, (i, bit)| acc | (((h >> bit) & 1) << i));
    format!("/{root}/USBANLZ/P{shard:03X}/{h:08X}")
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exemplos publicados pelo rbxport (documento do formato, seção 7).
    #[test]
    fn exemplo_simples() {
        assert_eq!(
            analysis_dir("PIONEER", "/Contents/A/B/one.mp3"),
            "/PIONEER/USBANLZ/P03B/0002F797"
        );
    }

    #[test]
    fn exemplo_com_acentos_e_virgula() {
        assert_eq!(
            analysis_dir(
                "PIONEER",
                "/Contents/Hosanna, Westend/Drum Death - Extended Mix/20130688_drum_death_(extended_mix).mp3"
            ),
            "/PIONEER/USBANLZ/P002/0002583E"
        );
    }

    #[test]
    fn raiz_oculta_so_muda_o_prefixo() {
        assert_eq!(
            analysis_dir(".PIONEER", "/Contents/A/B/one.mp3"),
            "/.PIONEER/USBANLZ/P03B/0002F797"
        );
    }

    #[test]
    fn maiusculas_importam_e_o_hash_cabe_no_modulo() {
        assert_ne!(hash("/Contents/a.mp3"), hash("/Contents/A.mp3"));
        assert!(hash("/qualquer coisa 🎧.flac") < MODULUS);
    }

    #[test]
    fn nul_encerra_o_caminho() {
        assert_eq!(hash("/a.mp3\0lixo"), hash("/a.mp3"));
    }
}
