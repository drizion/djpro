//! De quais dispositivos o projeto depende (issue #104): para as pastas da biblioteca, diz em
//! que disco cada uma está e quais discos são removíveis (pendrive, HD/SSD em USB). Serve ao
//! aviso do assistente ("este projeto depende do HD X: se ele não estiver ligado, as faixas
//! ficam ausentes") e à sugestão de consolidar (#102).
//!
//! Só consulta a lista de discos do sistema; não lê nenhum arquivo de música.

#![allow(clippy::needless_pass_by_value)]

use std::path::{Path, PathBuf};

use serde::Serialize;
use sysinfo::Disks;

use crate::{error::IpcResult, usb_disk};

/// Um disco do qual o projeto depende e as pastas dele que estão lá.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct ProjectDevice {
    /// Ponto de montagem (`I:\`, `/media/hd`); vazio quando não foi possível descobrir.
    mount: String,
    /// Nome do volume, se o sistema informa.
    label: String,
    /// Pendrive, cartão ou disco em USB: pode ser desligado e levar as músicas junto.
    removable: bool,
    /// Pastas do projeto neste disco.
    folders: Vec<String>,
}

/// Um disco como o sistema o descreve (já com a decisão de ser removível).
#[derive(Debug, Clone)]
pub(crate) struct Mount {
    pub(crate) path: PathBuf,
    pub(crate) label: String,
    pub(crate) removable: bool,
}

/// Agrupa as pastas pelo disco que as contém (o ponto de montagem mais específico). Pasta que
/// não cai em nenhum disco conhecido vai para um grupo sem ponto de montagem, tratada como fixa.
/// Removíveis vêm primeiro, que é o que o DJ precisa ver.
pub(crate) fn group_by_device(folders: &[String], mounts: &[Mount]) -> Vec<ProjectDevice> {
    let mut out: Vec<ProjectDevice> = Vec::new();
    for folder in folders {
        let mount = mounts
            .iter()
            .filter(|m| Path::new(folder).starts_with(&m.path))
            .max_by_key(|m| m.path.components().count());
        let key = mount.map_or(String::new(), |m| m.path.to_string_lossy().into_owned());
        if let Some(d) = out.iter_mut().find(|d| d.mount == key) {
            d.folders.push(folder.clone());
        } else {
            out.push(ProjectDevice {
                mount: key,
                label: mount.map_or(String::new(), |m| m.label.clone()),
                removable: mount.is_some_and(|m| m.removable),
                folders: vec![folder.clone()],
            });
        }
    }
    out.sort_by_key(|d| (!d.removable, d.mount.clone()));
    out
}

fn system_mounts() -> Vec<Mount> {
    let disks = Disks::new_with_refreshed_list();
    let removable: Vec<PathBuf> = usb_disk::candidates(&disks)
        .into_iter()
        .map(|d| d.mount_point().to_path_buf())
        .collect();
    disks
        .list()
        .iter()
        .map(|d| Mount {
            path: d.mount_point().to_path_buf(),
            label: d.name().to_string_lossy().into_owned(),
            removable: removable.contains(&d.mount_point().to_path_buf()),
        })
        .collect()
}

/// Os dispositivos dos quais as `folders` dependem.
#[tauri::command]
pub(crate) async fn project_devices(folders: Vec<String>) -> IpcResult<Vec<ProjectDevice>> {
    let list =
        tauri::async_runtime::spawn_blocking(move || group_by_device(&folders, &system_mounts()))
            .await
            .map_err(|e| crate::error::IpcError::internal(&e.to_string()))?;
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mount(path: &str, removable: bool) -> Mount {
        Mount {
            path: PathBuf::from(path),
            label: path.to_owned(),
            removable,
        }
    }

    #[test]
    fn folders_group_by_the_most_specific_mount_and_removable_comes_first() {
        let mounts = [
            mount("/", false),
            mount("/media/hd", true),
            mount("/media/hd/outro", false),
        ];
        let folders = [
            "/home/dj/musicas".to_owned(),
            "/media/hd/sets".to_owned(),
            "/media/hd/outro/novas".to_owned(),
            "/media/hd/promos".to_owned(),
        ];
        let got = group_by_device(&folders, &mounts);
        let view: Vec<_> = got
            .iter()
            .map(|d| (d.mount.as_str(), d.removable, d.folders.len()))
            .collect();
        assert_eq!(
            view,
            [
                ("/media/hd", true, 2),
                ("/", false, 1),
                ("/media/hd/outro", false, 1)
            ]
        );
    }

    #[test]
    fn unknown_location_is_fixed_and_has_no_mount() {
        let got = group_by_device(&["/em/lugar/nenhum".to_owned()], &[]);
        assert_eq!(got.len(), 1);
        assert!(!got[0].removable && got[0].mount.is_empty());
    }
}
