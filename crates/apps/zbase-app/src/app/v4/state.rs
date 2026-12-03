use super::ai_ops::AiAssistantState;
use super::data_diff_ops::DataDiffModalState;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc};
use zbase_core::{ColumnMapping, ColumnProfile, ConnectionProfile, DataDiffReport, ImportPreview};

#[derive(Debug)]
pub enum V4JobMessage {
    ExportProgress {
        done: u64,
        total: u64,
    },
    ExportDone(Result<(u64, String), String>),
    VirtualProfileReady {
        tab_idx: usize,
        col_idx: usize,
        profile: Option<ColumnProfile>,
    },
    BulkImportProgress {
        rows: usize,
    },
    BulkImportDone(Result<usize, String>),
    AiReply(Result<String, String>),
    DataDiffReady(Result<DataDiffReport, String>),
}

#[derive(Default)]
pub struct BulkImportModalState {
    pub preview: Option<ImportPreview>,
    pub mappings: Vec<ColumnMapping>,
    pub running: bool,
    pub imported_rows: usize,
    pub error: Option<String>,
    pub cancel: Option<Arc<AtomicBool>>,
}

#[derive(Default)]
pub struct V4UiState {
    pub active_profile: Option<ConnectionProfile>,
    pub job_tx: Option<mpsc::Sender<V4JobMessage>>,
    pub job_rx: Option<mpsc::Receiver<V4JobMessage>>,
    pub export_cancel: Option<Arc<AtomicBool>>,
    pub import_state: BulkImportModalState,
    pub ai: AiAssistantState,
    pub data_diff: DataDiffModalState,
}

impl V4UiState {
    pub fn ensure_job_sender(&mut self) -> mpsc::Sender<V4JobMessage> {
        if let Some(ref tx) = self.job_tx {
            return tx.clone();
        }
        let (tx, rx) = mpsc::channel();
        self.job_tx = Some(tx.clone());
        self.job_rx = Some(rx);
        tx
    }
}
