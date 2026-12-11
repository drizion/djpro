//! Camada do aplicativo: liga o núcleo à UI.
//!
//! Regras desta camada:
//! - comandos IPC são **finos**: validam entrada, chamam o núcleo, convertem o erro;
//! - nenhuma regra de negócio aqui (ela mora em `djpro-core` e crates de domínio);
//! - erros chegam à UI como [`error::IpcError`] com um `code` estável, traduzido pelo i18n.

mod artwork;
mod audio_pass;
mod bpm;
mod commands;
mod consolidate;
mod conversion;
mod cues;
mod device_import;
mod devices;
mod duplicates;
mod duplicates_bulk;
mod duplicates_convert;
mod energy;
mod error;
mod export;
mod file_pipeline;
mod filename;
mod foldercheck;
mod garimpo_prep;
mod genre;
mod genre_train;
mod genres;
mod key;
mod library;
mod manifest;
mod package;
mod pendrive;
mod pendrive_cache;
mod pendrive_known;
mod pendrive_sync;
mod playlists;
mod rekordbox;
mod relocate;
mod reveal;
mod scan;
mod signature;
mod similar;
mod state;
mod tags;
mod telemetry;
mod updater;
mod usage;
mod usb_disk;
mod waveform;
mod workers;

use tauri::Manager;

// A lista de comandos registrados cresce com cada recurso; separar não ajuda a ler.
#[allow(clippy::too_many_lines)]
pub fn run() {
    use tracing_subscriber::prelude::*;
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,lofty=error"));
    // A camada do Sentry só envia `ERROR`/`WARN`, e só depois que o DJ consentiu (telemetry.rs).
    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer())
        .with(telemetry::layer())
        .init();

    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            app.manage(state::AppState::default());
            app.manage(updater::PendingUpdate::default());
            telemetry::init(app.handle());
            usage::init(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            reveal::track_reveal,
            reveal::folder_reveal,
            updater::update_check,
            updater::update_install,
            updater::update_restart,
            updater::update_open_releases,
            telemetry::telemetry_state,
            telemetry::telemetry_set,
            telemetry::telemetry_report_frontend,
            usage::usage_state,
            usage::usage_set,
            pendrive::experimental_state,
            pendrive::experimental_set,
            pendrive::pendrive_key_status,
            pendrive::pendrive_key_export,
            pendrive::pendrive_key_import_preview,
            pendrive::pendrive_key_import,
            pendrive::pendrive_list,
            pendrive::pendrive_prepare,
            pendrive_sync::pendrive_plan_start,
            pendrive_sync::pendrive_apply_start,
            pendrive_sync::pendrive_cancel,
            pendrive_sync::pendrive_eject,
            pendrive_sync::pendrive_backups,
            pendrive_sync::pendrive_restore,
            pendrive_sync::pendrive_backup_delete,
            pendrive_sync::pendrive_trash_list,
            pendrive_sync::pendrive_trash_restore,
            pendrive::pendrive_known_list,
            pendrive::pendrive_key_save_file,
            pendrive::pendrive_key_read_file,
            commands::workspace_create,
            commands::workspace_open,
            commands::workspace_current,
            commands::workspace_add_source,
            commands::workspace_remove_source,
            commands::workspace_remove_source_by_root,
            commands::folder_preview,
            commands::integrations_list,
            scan::scan_start,
            scan::scan_cancel,
            scan::library_stats,
            library::library_query,
            library::genres_list,
            library::folders_list,
            library::artists_list,
            library::bpm_common,
            library::tracks_update,
            library::history_undo,
            library::history_redo,
            library::history_state,
            library::track_history,
            waveform::track_waveform,
            waveform::track_audio_path,
            filename::filename_preview,
            filename::filename_apply,
            genres::genre_group,
            genres::genre_set_parent,
            genres::genre_create,
            genres::genre_rename,
            genres::genre_set_color,
            genres::genre_set_favorite,
            genres::genre_merge,
            genres::genre_delete,
            genres::genre_delete_empty,
            duplicates::duplicates_list,
            duplicates::duplicates_align,
            duplicates::duplicates_ignore,
            duplicates::duplicates_unignore,
            duplicates::duplicates_resolve,
            duplicates::review_clear,
            duplicates_bulk::duplicates_apply_auto,
            duplicates_bulk::duplicates_apply_cancel,
            duplicates_convert::duplicates_convert_start,
            manifest::manifest_export,
            manifest::manifest_preview,
            manifest::manifest_import,
            package::package_estimate,
            package::package_inspect,
            package::package_export_start,
            package::package_import_start,
            package::package_cancel,
            signature::signature_start,
            signature::signature_cancel,
            similar::similar_tracks,
            consolidate::consolidate_preview,
            consolidate::consolidate_start,
            consolidate::consolidate_cancel,
            devices::project_devices,
            relocate::relocate_sources,
            relocate::relocate_remap_preview,
            relocate::relocate_remap_apply,
            relocate::relocate_search,
            relocate::relocate_cancel,
            relocate::relocate_apply,
            relocate::missing_dismiss,
            signature::signature_status,
            conversion::convert_preview,
            conversion::convert_start,
            conversion::convert_cancel,
            bpm::bpm_start,
            bpm::bpm_cancel,
            key::key_start,
            key::key_cancel,
            energy::energy_start,
            energy::energy_cancel,
            energy::track_drop,
            genre::genre_suggest,
            genre::genre_confirm,
            genre::genre_doubt,
            garimpo_prep::garimpo_prepare,
            genre_train::genre_model_status,
            genre_train::genre_model_refresh,
            genre_train::genre_train_queue,
            genre_train::genre_train_card,
            genre_train::genre_odds,
            genre_train::genre_untrain,
            genre_train::genre_forget,
            genre_train::genre_refine_queue,
            genre_train::genre_review,
            genre_train::genre_review_group,
            playlists::smart_lists,
            playlists::smart_create,
            playlists::smart_update,
            playlists::smart_delete,
            playlists::playlist_list,
            playlists::playlist_tracks,
            playlists::playlist_create,
            playlists::playlist_rename,
            playlists::playlist_move,
            playlists::playlist_delete,
            playlists::playlist_add_tracks,
            playlists::playlist_remove_tracks,
            playlists::playlist_move_tracks,
            bpm::suggestions_list,
            bpm::suggestions_accept,
            bpm::suggestions_reject,
            export::export_preview,
            export::export_start,
            export::export_cancel,
            export::export_profiles,
            export::export_profile_create,
            export::export_profile_update,
            export::export_profile_delete,
            rekordbox::rekordbox_export,
            rekordbox::rekordbox_import_preview,
            rekordbox::rekordbox_import_apply,
            device_import::device_import_list,
            device_import::device_import_preview,
            device_import::device_import_apply,
            cues::cue_list,
            cues::track_beatgrid,
            cues::track_beatgrid_set,
            cues::cue_set_hot,
            cues::cue_add_memory,
            cues::cue_add_loop,
            cues::cue_update,
            cues::cue_delete,
            foldercheck::folder_check,
            tags::tags_pending,
            tags::tags_write,
            tags::tags_cancel,
            artwork::artwork_dir,
            artwork::artwork_info,
            artwork::artwork_import_file,
            artwork::artwork_import_bytes,
            artwork::artwork_from_folder,
            artwork::artwork_normalize,
            artwork::artwork_cancel,
        ])
        .run(tauri::generate_context!());

    if let Err(e) = result {
        tracing::error!(error = %e, "falha ao iniciar o aplicativo");
        std::process::exit(1);
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    /// Sem `connect-src` com `ipc:`, o `WebView` do app instalado bloqueia o canal binário dos
    /// comandos (waveform) e o tocador; em desenvolvimento a política não vale, então o erro só
    /// aparecia na versão instalada.
    #[test]
    fn csp_allows_the_ipc_and_asset_protocols() {
        let conf = include_str!("../tauri.conf.json");
        let csp = conf
            .lines()
            .find(|l| l.contains("\"csp\""))
            .expect("tauri.conf.json tem csp");
        for needed in [
            "connect-src",
            "ipc:",
            "http://ipc.localhost",
            "media-src",
            "asset:",
            "http://asset.localhost",
        ] {
            assert!(
                csp.contains(needed),
                "a política de segurança precisa de {needed}"
            );
        }
    }
}
