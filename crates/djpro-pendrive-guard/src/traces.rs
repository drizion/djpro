//! Vestígios do Rekordbox: itens na raiz que mostram que o pendrive já passou por ele.
//!
//! Se qualquer um existir, o DJPro **não prepara** o pendrive (spec §14.2.8). A comparação não
//! diferencia maiúsculas de minúsculas, como nos sistemas de arquivos do pendrive. A lista é a
//! inicial e precisa ser validada em pendrives reais do Rekordbox 6 e 7.

use std::path::Path;

/// Nomes (na raiz) que denunciam uso anterior do Rekordbox.
pub const REKORDBOX_TRACES: [&str; 12] = [
    "PIONEER",
    ".PIONEER",
    "Contents",
    ".contents",
    "rekordbox",
    "export.pdb",
    "exportLibrary.db",
    "exportExt.pdb",
    "DEVSETTING.DAT",
    "DJMMYSETTING.DAT",
    "MYSETTING.DAT",
    "MYSETTING2.DAT",
];

/// Vestígios encontrados na raiz, com o nome como está no pendrive.
///
/// # Errors
///
/// Se a raiz não puder ser listada.
pub fn find(root: &Path) -> std::io::Result<Vec<String>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(root)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if REKORDBOX_TRACES
            .iter()
            .any(|trace| trace.eq_ignore_ascii_case(&name))
        {
            found.push(name);
        }
    }
    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_traces_ignoring_case_and_ignores_other_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("pioneer")).unwrap();
        std::fs::write(dir.path().join("EXPORT.PDB"), b"x").unwrap();
        std::fs::write(dir.path().join("minhas-musicas.txt"), b"x").unwrap();
        std::fs::create_dir(dir.path().join("Fotos")).unwrap();
        assert_eq!(find(dir.path()).unwrap(), ["EXPORT.PDB", "pioneer"]);
    }

    #[test]
    fn empty_root_has_no_traces() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(find(dir.path()).unwrap(), Vec::<String>::new());
    }
}
