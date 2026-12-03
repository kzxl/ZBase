use crate::error::DbError;
use crate::value::ResultSet;
use crate::virtual_export_fmt::StreamExporter;
use crate::virtual_store::VirtualGridSource;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const MAX_XLSX_DATA_ROWS: u64 = 1_048_575;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtualExportFormat {
    Csv,
    Json,
    Markdown,
    SqlInsert,
    Xlsx,
}

#[allow(clippy::too_many_arguments)]
pub fn export_virtual_source(
    vs: &VirtualGridSource,
    fmt: VirtualExportFormat,
    row_indices: Option<&[u64]>,
    table_hint: &str,
    dialect_mssql: bool,
    path: &Path,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<u64, DbError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let cols = vs.columns();
    if cols.is_empty() {
        return Err(DbError::InvalidArgument(
            "cannot export result set with no columns".into(),
        ));
    }
    let total = row_indices.map_or_else(|| vs.total_rows(), |idx| idx.len() as u64);
    if fmt == VirtualExportFormat::Xlsx && total > MAX_XLSX_DATA_ROWS {
        return Err(DbError::InvalidArgument(format!(
            "XLSX limit is {MAX_XLSX_DATA_ROWS} data rows (got {total}); export CSV or JSON instead"
        )));
    }

    let file = File::create(path)?;
    let mut writer = BufWriter::with_capacity(128 * 1024, file);
    let mut exporter = StreamExporter::new(fmt, &cols, table_hint, dialect_mssql, &mut writer)?;
    let mut written = 0u64;

    if let Some(indices) = row_indices {
        let page_map = snapshot_remote_map(vs);
        for &row_idx in indices {
            if cancel.load(Ordering::Relaxed) {
                return Err(DbError::Cancelled);
            }
            exporter.write_virtual_row(vs, page_map.as_ref(), row_idx)?;
            written += 1;
            if written.is_multiple_of(4_096) {
                on_progress(written, total);
            }
        }
    } else {
        match vs {
            VirtualGridSource::InMemory(rs) => {
                for r in 0..rs.row_count() {
                    if cancel.load(Ordering::Relaxed) {
                        return Err(DbError::Cancelled);
                    }
                    exporter.write_rs_row(rs, r)?;
                    written += 1;
                    if written.is_multiple_of(4_096) {
                        on_progress(written, total);
                    }
                }
            }
            VirtualGridSource::Spilled(store) => {
                store.visit_chunks(cancel, &mut |_start, rs| {
                    for r in 0..rs.row_count() {
                        if cancel.load(Ordering::Relaxed) {
                            return Err(DbError::Cancelled);
                        }
                        exporter.write_rs_row(rs, r)?;
                        written += 1;
                    }
                    on_progress(written, total);
                    Ok(true)
                })?;
            }
            VirtualGridSource::RemotePaged(store) => {
                let pages = {
                    let guard = store.lock().unwrap_or_else(|e| e.into_inner());
                    guard.cached_page_snapshot()
                };
                for (_page_idx, page) in pages {
                    for r in 0..page.row_count() {
                        if cancel.load(Ordering::Relaxed) {
                            return Err(DbError::Cancelled);
                        }
                        exporter.write_rs_row(&page, r)?;
                        written += 1;
                    }
                    on_progress(written, total);
                }
            }
        }
    }

    exporter.finish()?;
    on_progress(written, total);
    Ok(written)
}

fn snapshot_remote_map(vs: &VirtualGridSource) -> Option<(usize, HashMap<u64, Arc<ResultSet>>)> {
    if let VirtualGridSource::RemotePaged(store) = vs {
        let guard = store.lock().unwrap_or_else(|e| e.into_inner());
        let ps = guard.page_size.max(1);
        let map: HashMap<u64, Arc<ResultSet>> = guard.cached_page_snapshot().into_iter().collect();
        Some((ps, map))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{ColumnData, ColumnSchema, ColumnType};
    use crate::virtual_store::SpilledColumnStore;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_chunk(start: i64, count: i64) -> ResultSet {
        let ids: Vec<Option<i64>> = (start..start + count).map(Some).collect();
        let names: Vec<Option<String>> = (start..start + count)
            .map(|i| Some(format!("row_{}", i % 5)))
            .collect();
        ResultSet {
            columns: vec![
                ColumnSchema { name: "id".into(), col_type: ColumnType::Int64 },
                ColumnSchema { name: "name".into(), col_type: ColumnType::Text },
            ],
            data: vec![ColumnData::from_i64(ids), ColumnData::from_text(names)],
        }
    }

    #[test]
    fn exports_multi_chunk_spilled_store_across_formats_and_respects_cancel() {
        let store = Arc::new(
            SpilledColumnStore::create(make_chunk(0, 1).columns, 2).expect("spill store"),
        );
        store.append_chunk(make_chunk(1, 50)).expect("c1");
        store.append_chunk(make_chunk(51, 50)).expect("c2");
        let vs = VirtualGridSource::Spilled(store);

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("zbase_vexp_{nanos}"));
        let cancel = AtomicBool::new(false);

        for (fmt, ext) in [
            (VirtualExportFormat::Csv, "csv"),
            (VirtualExportFormat::Json, "json"),
            (VirtualExportFormat::Markdown, "md"),
            (VirtualExportFormat::SqlInsert, "sql"),
            (VirtualExportFormat::Xlsx, "xlsx"),
        ] {
            let p = dir.join(format!("out.{ext}"));
            let n = export_virtual_source(&vs, fmt, None, "dbo.Items", true, &p, &cancel, &mut |_, _| {})
                .expect("export");
            assert_eq!(n, 100);
            assert!(fs::metadata(&p).expect("meta").len() > 0);
        }

        let filtered_csv = dir.join("filtered.csv");
        let n_filt = export_virtual_source(
            &vs,
            VirtualExportFormat::Csv,
            Some(&[0, 55, 99]),
            "Items",
            false,
            &filtered_csv,
            &cancel,
            &mut |_, _| {},
        )
        .expect("filtered export");
        assert_eq!(n_filt, 3);
        let txt = fs::read_to_string(&filtered_csv).expect("read csv");
        assert!(txt.contains("56,row_1"));

        cancel.store(true, Ordering::Relaxed);
        let cancelled = export_virtual_source(
            &vs,
            VirtualExportFormat::Csv,
            None,
            "Items",
            false,
            &dir.join("cancel.csv"),
            &cancel,
            &mut |_, _| {},
        );
        assert!(matches!(cancelled, Err(DbError::Cancelled)));
        let _ = fs::remove_dir_all(&dir);
    }
}
