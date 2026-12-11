//! A matriz de compatibilidade (`docs/MATRIZ_COMPATIBILIDADE.md`) e os perfis de aparelho
//! (`profiles/aparelhos.toml`) não podem se contradizer: um aparelho só vira `fonte = "testado"`
//! com uma linha testada (e firmware) na matriz, e uma linha testada na matriz exige o perfil
//! marcado como testado. Assim a tabela de perfis é corrigida junto com o resultado do teste.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use djpro_pendrive::device_profile::{Source, profiles};

/// Uma linha da seção "1. Aparelhos e firmware": (modelo, firmware, situação).
fn linhas_da_matriz() -> Vec<(String, String, String)> {
    let doc = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/MATRIZ_COMPATIBILIDADE.md"
    ))
    .expect("docs/MATRIZ_COMPATIBILIDADE.md");
    let secao = doc
        .split("## 1. Aparelhos e firmware")
        .nth(1)
        .expect("seção 1");
    let secao = secao.split("\n## ").next().unwrap();
    secao
        .lines()
        .filter(|l| l.starts_with("| CDJ-") || l.starts_with("| XDJ-"))
        .map(|l| {
            let c: Vec<&str> = l.trim_matches('|').split('|').map(str::trim).collect();
            (c[0].to_string(), c[2].to_string(), c[5].to_string())
        })
        .collect()
}

#[test]
fn mesmos_modelos_na_matriz_e_nos_perfis() {
    let mut matriz: Vec<String> = linhas_da_matriz().into_iter().map(|l| l.0).collect();
    let mut perfis: Vec<String> = profiles()
        .iter()
        .filter(|p| p.id != "todos")
        .map(|p| p.name.clone())
        .collect();
    matriz.sort();
    perfis.sort();
    assert_eq!(matriz, perfis);
}

#[test]
fn testado_no_perfil_exige_resultado_e_firmware_na_matriz() {
    let matriz = linhas_da_matriz();
    for p in profiles().iter().filter(|p| p.id != "todos") {
        let (_, firmware, situacao) = matriz
            .iter()
            .find(|l| l.0 == p.name)
            .expect("modelo na matriz");
        let testado_na_matriz = !situacao.contains('⬜');
        assert_eq!(
            p.source == Source::Testado,
            testado_na_matriz,
            "{}: a fonte do perfil e a situação da matriz precisam concordar",
            p.name
        );
        if testado_na_matriz {
            assert!(
                firmware != "—" && !firmware.is_empty(),
                "{}: resultado sem firmware não vale",
                p.name
            );
        }
    }
}
