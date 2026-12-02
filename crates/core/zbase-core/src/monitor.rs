use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Thread-safe handle allowing the UI or CLI to cancel an in-flight query on its driver session.
#[derive(Clone)]
pub struct QueryCancelHandle {
    cancel_fn: Arc<dyn Fn() + Send + Sync>,
}

impl QueryCancelHandle {
    pub fn new<F>(f: F) -> Self
    where
        F: Fn() + Send + Sync + 'static,
    {
        Self {
            cancel_fn: Arc::new(f),
        }
    }

    pub fn cancel(&self) {
        (self.cancel_fn)();
    }
}

/// Active or blocking database session reported by Live DBA Monitor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveSessionInfo {
    pub session_id: String,
    pub status: String,
    pub database: String,
    pub wait_type: Option<String>,
    pub blocking_session_id: Option<String>,
    pub elapsed_ms: u64,
    pub sql_preview: String,
}

/// Table row count and storage footprint reported by Live DBA Monitor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableStorageInfo {
    pub schema: String,
    pub name: String,
    pub row_count: u64,
    pub data_kb: Option<u64>,
    pub index_kb: Option<u64>,
    pub total_kb: Option<u64>,
}

impl TableStorageInfo {
    pub fn key(&self) -> String {
        if self.schema.is_empty() {
            self.name.clone()
        } else {
            format!("{}.{}", self.schema, self.name)
        }
    }
}

/// Point-in-time DBA diagnostics snapshot across active requests and table sizes.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DbaMonitorSnapshot {
    pub engine: String,
    pub active_sessions: Vec<ActiveSessionInfo>,
    pub table_storage: Vec<TableStorageInfo>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn cancel_handle_invokes_callback_and_formats_table_key() {
        let hit = Arc::new(AtomicBool::new(false));
        let hit_clone = Arc::clone(&hit);
        let handle = QueryCancelHandle::new(move || hit_clone.store(true, Ordering::SeqCst));
        handle.cancel();
        assert!(hit.load(Ordering::SeqCst));

        let info = TableStorageInfo {
            schema: "dbo".into(),
            name: "Invoices".into(),
            row_count: 100,
            data_kb: Some(64),
            index_kb: Some(16),
            total_kb: Some(80),
        };
        assert_eq!(info.key(), "dbo.Invoices");
    }
}
