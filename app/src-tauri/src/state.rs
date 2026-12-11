//! Estado global do app (gerenciado pelo Tauri).

use std::sync::{Mutex, MutexGuard, PoisonError};

use djpro_core::{jobs::CancelToken, workspace::Workspace};
use rusqlite::Connection;

use crate::error::{IpcError, IpcResult};

#[derive(Debug, Default)]
pub(crate) struct AppState {
    /// Área de trabalho aberta (por enquanto uma por processo).
    pub workspace: Mutex<Option<Workspace>>,
    /// Conexão da UI com o banco da área aberta. Jobs em segundo plano abrem a sua própria
    /// (o SQLite em modo WAL permite leitura e escrita concorrentes).
    pub db: Mutex<Option<Connection>>,
    /// Escaneamento em andamento, se houver.
    pub scan: Mutex<Option<CancelToken>>,
    /// Exportação ou importação de pacote portátil em andamento, se houver.
    pub package: Mutex<Option<CancelToken>>,
    /// Cálculo de assinaturas em andamento, se houver.
    pub signature: Mutex<Option<CancelToken>>,
    /// Último resultado da busca de duplicatas e a chave do banco em que foi calculado
    /// (`duplicates::state_key`): voltar à aba sem mudanças na biblioteca é instantâneo.
    pub dup_cache: Mutex<Option<(String, crate::duplicates::DuplicatesDto)>>,
    /// Resolução de duplicatas em massa em andamento, se houver.
    pub duplicates: Mutex<Option<CancelToken>>,
    /// Conversão em andamento, se houver.
    pub conversion: Mutex<Option<CancelToken>>,
    /// Análise de BPM em andamento, se houver.
    pub bpm: Mutex<Option<CancelToken>>,
    /// Análise de tom em andamento, se houver.
    pub key: Mutex<Option<CancelToken>>,
    /// Análise de loudness/energia em andamento, se houver.
    pub energy: Mutex<Option<CancelToken>>,
    /// Exportação em andamento, se houver.
    pub export: Mutex<Option<CancelToken>>,
    /// Gravação de tags nos arquivos em andamento, se houver.
    pub tags: Mutex<Option<CancelToken>>,
    /// Leitura das capas embutidas em andamento, se houver.
    pub artwork: Mutex<Option<CancelToken>>,
    /// Busca de faixas ausentes em andamento, se houver.
    pub relocate: Mutex<Option<CancelToken>>,
    /// Consolidação do projeto em andamento, se houver.
    pub consolidate: Mutex<Option<CancelToken>>,
    /// Prévia/aplicação no Pendrive DJPro em andamento, se houver.
    pub pendrive: Mutex<Option<CancelToken>>,
    /// Última prévia pronta, esperando o DJ confirmar "Aplicar".
    pub pendrive_plan: Mutex<Option<crate::pendrive_sync::PendingPlan>>,
    /// Modelo de gênero do último treino (spec §11.2.3): só muda quando o DJ pede ou ao começar
    /// um lote de treino.
    pub genre_model: Mutex<Option<std::sync::Arc<crate::genre_train::Trained>>>,
}

/// Mutex envenenado não deve derrubar o app: recupera o valor interno.
pub(crate) fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl AppState {
    /// Abre a área de trabalho: guarda o arquivo e a conexão com o banco.
    pub(crate) fn set_workspace(&self, ws: Workspace) -> IpcResult<()> {
        let conn = djpro_db::open(&ws.cache_dir())?;
        *guard(&self.db) = Some(conn);
        *guard(&self.workspace) = Some(ws);
        Ok(())
    }

    /// Executa `f` com a conexão do banco da área aberta.
    pub(crate) fn with_db<T>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T, djpro_db::Error>,
    ) -> IpcResult<T> {
        let mut g = guard(&self.db);
        let conn = g.as_mut().ok_or_else(IpcError::no_workspace)?;
        Ok(f(conn)?)
    }
}
