use crate::catalog::DbKind;
use crate::column::{BoolColumn, BytesColumn, Float64Column, Int64Column, NullBitmap, TextColumn};
use crate::error::DbError;
use crate::profiler::GridQuickStats;
use crate::value::{
    contains_ascii_ci, contains_ascii_ci_single_line, format_single_line_str, ColumnData,
    ColumnSchema, ColumnType, ResultSet,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const DEFAULT_CHUNK_ROWS: usize = 32_768;
pub const DEFAULT_CHUNK_MAX_BYTES: usize = 4 * 1024 * 1024;
pub const DEFAULT_FIRST_STREAM_CHUNK: usize = 2_000;
pub const DEFAULT_LRU_CHUNKS: usize = 6;
pub const DEFAULT_LRU_CACHE_BYTES: usize = 16 * 1024 * 1024;
pub const SPILL_THRESHOLD_ROWS: usize = 100_000;
pub const DEFAULT_REMOTE_PAGE_SIZE: usize = 1_000;
pub const DEFAULT_REMOTE_LRU_PAGES: usize = 16;
pub const DEFAULT_REMOTE_CACHE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_SPILLED_SORT_ROWS: u64 = 2_000_000;
pub const MAX_SPILLED_FILTER_MATCHES: usize = 1_000_000;

static SPILL_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CellDisplay {
    Loaded { text: String, is_null: bool },
    Loading,
}

#[derive(Debug, Clone)]
pub struct ColBlockMeta {
    pub file_offset: u64,
    pub disk_len: u32,
    pub raw_len: u32,
    pub compressed: bool,
    pub int_min_max: Option<(i64, i64)>,
    pub float_min_max: Option<(f64, f64)>,
}

#[derive(Debug)]
struct ChunkMeta {
    row_start: u64,
    row_count: u32,
    col_blocks: Vec<ColBlockMeta>,
}

#[derive(Debug)]
struct SpillInner {
    file: Option<File>,
    file_path: PathBuf,
    chunks: Vec<ChunkMeta>,
    total_rows: u64,
    disk_bytes: u64,
    lru_order: VecDeque<(usize, usize)>,
    lru_cols: HashMap<(usize, usize), Arc<ColumnData>>,
    cached_bytes: usize,
    max_cache_bytes: usize,
}

/// Disk-backed column-major Zstd spill store with lazy column projection & byte-budgeted LRU.
#[derive(Debug)]
pub struct SpilledColumnStore {
    columns: Vec<ColumnSchema>,
    inner: Mutex<SpillInner>,
}

impl Drop for SpilledColumnStore {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.inner.lock() {
            // Close the OS file handle before deleting so Windows permits immediate unlink.
            drop(guard.file.take());
            guard.lru_cols.clear();
            guard.lru_order.clear();
            guard.cached_bytes = 0;
            let _ = std::fs::remove_file(&guard.file_path);
        }
    }
}

impl SpilledColumnStore {
    pub fn create(columns: Vec<ColumnSchema>, max_cached_chunks: usize) -> Result<Self, DbError> {
        let budget = DEFAULT_LRU_CACHE_BYTES.min(max_cached_chunks.max(1).saturating_mul(3 * 1024 * 1024));
        Self::create_with_budget(columns, budget)
    }

    pub fn create_with_budget(
        columns: Vec<ColumnSchema>,
        max_cache_bytes: usize,
    ) -> Result<Self, DbError> {
        let dir = std::env::temp_dir();
        let pid = std::process::id();
        let seq = SPILL_SEQ.fetch_add(1, Ordering::Relaxed);
        let file_path = dir.join(format!("zbase_spill_{pid}_{seq}.zcol"));
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&file_path)?;

        Ok(Self {
            columns,
            inner: Mutex::new(SpillInner {
                file: Some(file),
                file_path,
                chunks: Vec::new(),
                total_rows: 0,
                disk_bytes: 0,
                lru_order: VecDeque::new(),
                lru_cols: HashMap::new(),
                cached_bytes: 0,
                max_cache_bytes: max_cache_bytes.max(256 * 1024),
            }),
        })
    }

    pub fn file_path(&self) -> PathBuf {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.file_path.clone()
    }

    pub fn columns(&self) -> &[ColumnSchema] {
        &self.columns
    }

    pub fn total_rows(&self) -> u64 {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.total_rows
    }

    pub fn chunk_count(&self) -> usize {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.chunks.len()
    }

    pub fn cached_column_count(&self) -> usize {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.lru_cols.len()
    }

    pub fn disk_bytes(&self) -> u64 {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.disk_bytes
    }

    pub fn estimated_ram_bytes(&self) -> usize {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let meta_bytes = guard.chunks.capacity() * std::mem::size_of::<ChunkMeta>()
            + guard
                .chunks
                .iter()
                .map(|c| c.col_blocks.capacity() * std::mem::size_of::<ColBlockMeta>())
                .sum::<usize>();
        guard.cached_bytes + meta_bytes
    }

    /// Releases cached column blocks back to zero for inactive tabs without closing the spill file.
    pub fn evict_cache(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.lru_cols.clear();
        guard.lru_order.clear();
        guard.cached_bytes = 0;
    }

    pub fn append_chunk(&self, mut chunk: ResultSet) -> Result<(), DbError> {
        let row_count = u32::try_from(chunk.row_count()).unwrap_or(u32::MAX);
        if row_count == 0 {
            return Ok(());
        }
        chunk.shrink_to_fit();

        let col_count = chunk.data.len();
        let mut raw_buf = Vec::with_capacity(64 * 1024);
        let mut blocks_to_write: Vec<(ColBlockMeta, Vec<u8>)> = Vec::with_capacity(col_count);

        for col in &chunk.data {
            raw_buf.clear();
            serialize_column_to_vec(col, &mut raw_buf);
            let raw_len = u32::try_from(raw_buf.len()).unwrap_or(u32::MAX);
            let (int_min_max, float_min_max) = compute_col_zone_map(col);

            let (compressed, payload) = match zstd::bulk::compress(&raw_buf, 1) {
                Ok(comp) if comp.len() < (raw_buf.len() * 92) / 100 => (true, comp),
                _ => (false, raw_buf.clone()),
            };
            let disk_len = u32::try_from(payload.len()).unwrap_or(u32::MAX);
            blocks_to_write.push((
                ColBlockMeta {
                    file_offset: 0,
                    disk_len,
                    raw_len,
                    compressed,
                    int_min_max,
                    float_min_max,
                },
                payload,
            ));
        }

        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let inner = &mut *guard;
        let file = inner
            .file
            .as_mut()
            .ok_or_else(|| DbError::Io(std::io::Error::other("spill file handle closed")))?;
        let mut cur_offset = file.seek(SeekFrom::End(0))?;
        let mut col_blocks = Vec::with_capacity(col_count);
        let mut total_written = 0u64;

        for (mut meta, payload) in blocks_to_write {
            meta.file_offset = cur_offset;
            file.write_all(&payload)?;
            let plen = payload.len() as u64;
            cur_offset = cur_offset.saturating_add(plen);
            total_written = total_written.saturating_add(plen);
            col_blocks.push(meta);
        }
        file.flush()?;

        let chunk_idx = inner.chunks.len();
        let row_start = inner.total_rows;
        inner.chunks.push(ChunkMeta {
            row_start,
            row_count,
            col_blocks,
        });
        inner.total_rows = row_start.saturating_add(u64::from(row_count));
        inner.disk_bytes = inner.disk_bytes.saturating_add(total_written);

        let max_bytes = inner.max_cache_bytes;
        if inner.cached_bytes < max_bytes {
            for (col_idx, col) in chunk.data.into_iter().enumerate() {
                insert_lru_col_budgeted(
                    &mut inner.lru_order,
                    &mut inner.lru_cols,
                    &mut inner.cached_bytes,
                    max_bytes,
                    (chunk_idx, col_idx),
                    Arc::new(col),
                );
            }
        }
        Ok(())
    }

    fn locate_chunk_locked(chunks: &[ChunkMeta], row: u64) -> Option<(usize, usize)> {
        if chunks.is_empty() {
            return None;
        }
        let idx = chunks.partition_point(|m| m.row_start <= row);
        let chunk_idx = idx.checked_sub(1)?;
        let meta = chunks.get(chunk_idx)?;
        let local = row.checked_sub(meta.row_start)?;
        if local < u64::from(meta.row_count) {
            Some((chunk_idx, local as usize))
        } else {
            None
        }
    }

    /// Fetches only the single requested column block (lazy column projection).
    pub fn get_column(&self, chunk_idx: usize, col_idx: usize) -> Result<Arc<ColumnData>, DbError> {
        let (path, meta, row_count) = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let key = (chunk_idx, col_idx);
            if let Some(cached) = guard.lru_cols.get(&key).cloned() {
                touch_lru(&mut guard.lru_order, key);
                return Ok(cached);
            }
            let chunk_meta = guard
                .chunks
                .get(chunk_idx)
                .ok_or_else(|| DbError::InvalidArgument(format!("invalid chunk index {chunk_idx}")))?;
            let blk = chunk_meta
                .col_blocks
                .get(col_idx)
                .cloned()
                .ok_or_else(|| DbError::InvalidArgument(format!("invalid col index {col_idx}")))?;
            (guard.file_path.clone(), blk, chunk_meta.row_count as usize)
        };

        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(meta.file_offset))?;
        let col = read_column_block(&mut file, &meta, row_count)?;
        let arc_col = Arc::new(col);

        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let inner = &mut *guard;
        let key = (chunk_idx, col_idx);
        if let Some(existing) = inner.lru_cols.get(&key).cloned() {
            touch_lru(&mut inner.lru_order, key);
            return Ok(existing);
        }
        insert_lru_col_budgeted(
            &mut inner.lru_order,
            &mut inner.lru_cols,
            &mut inner.cached_bytes,
            inner.max_cache_bytes,
            key,
            Arc::clone(&arc_col),
        );
        Ok(arc_col)
    }

    pub fn locate_col_cell(&self, row: u64, col_idx: usize) -> Option<(Arc<ColumnData>, usize)> {
        let (chunk_idx, local_row) = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            Self::locate_chunk_locked(&guard.chunks, row)?
        };
        let col = self.get_column(chunk_idx, col_idx).ok()?;
        Some((col, local_row))
    }

    pub fn is_null(&self, row: u64, col: usize) -> bool {
        let Some((col_data, local_row)) = self.locate_col_cell(row, col) else {
            return true;
        };
        col_data.is_null(local_row)
    }

    pub fn format_cell(&self, row: u64, col: usize) -> String {
        let Some((col_data, local_row)) = self.locate_col_cell(row, col) else {
            return String::new();
        };
        col_data.format_cell(local_row).into_owned()
    }

    pub fn format_cell_single_line(&self, row: u64, col: usize, max_chars: usize) -> String {
        let Some((col_data, local_row)) = self.locate_col_cell(row, col) else {
            return String::new();
        };
        format_single_line_str(col_data.format_cell(local_row).as_ref(), max_chars)
    }

    pub fn format_row_tsv(&self, row: u64) -> Option<String> {
        let (chunk_idx, local_row) = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            Self::locate_chunk_locked(&guard.chunks, row)?
        };
        let mut out = String::new();
        for c in 0..self.columns.len() {
            if c > 0 {
                out.push('\t');
            }
            let col_data = self.get_column(chunk_idx, c).ok()?;
            for ch in col_data.format_cell(local_row).chars() {
                match ch {
                    '\t' | '\r' | '\n' => out.push(' '),
                    _ => out.push(ch),
                }
            }
        }
        Some(out)
    }

    /// Streams column-by-column through Zstd blocks without polluting LRU cache (uses Dict fast-path).
    pub fn filter_streaming(
        &self,
        needle_lower: &str,
        cancel: &AtomicBool,
        max_matches: usize,
    ) -> Vec<u64> {
        let chunk_specs: Vec<(u64, usize, Vec<ColBlockMeta>)> = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .chunks
                .iter()
                .map(|m| (m.row_start, m.row_count as usize, m.col_blocks.clone()))
                .collect()
        };
        let path = self.file_path();
        let Ok(file) = File::open(path) else {
            return Vec::new();
        };
        let mut reader = BufReader::with_capacity(128 * 1024, file);
        let mut matches = Vec::new();
        let mut matched_local: Vec<bool> = Vec::new();

        for (row_start, row_count, col_blocks) in chunk_specs {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            matched_local.clear();
            matched_local.resize(row_count, false);
            let mut matched_count = 0usize;

            for blk in &col_blocks {
                if cancel.load(Ordering::Relaxed) {
                    return matches;
                }
                if matched_count == row_count {
                    break;
                }
                if reader.seek(SeekFrom::Start(blk.file_offset)).is_err() {
                    return matches;
                }
                let Ok(col) = read_column_block(&mut reader, blk, row_count) else {
                    return matches;
                };
                if let ColumnData::Text(tc) = &col {
                    if let Some(dict_hits) =
                        tc.matching_dict_codes(|s| contains_ascii_ci_single_line(s, needle_lower))
                    {
                        let null_hits = contains_ascii_ci("null", needle_lower);
                        for (local, flag) in matched_local.iter_mut().enumerate() {
                            if *flag {
                                continue;
                            }
                            let hit = match tc.dict_code(local) {
                                Some(code) => dict_hits.get(code as usize).copied().unwrap_or(false),
                                None => null_hits,
                            };
                            if hit {
                                *flag = true;
                                matched_count += 1;
                            }
                        }
                        continue;
                    }
                }
                for (local, flag) in matched_local.iter_mut().enumerate() {
                    if !*flag && col.cell_matches_ascii_ci(local, needle_lower) {
                        *flag = true;
                        matched_count += 1;
                    }
                }
            }

            for (local, &hit) in matched_local.iter().enumerate() {
                if hit {
                    matches.push(row_start + local as u64);
                    if max_matches > 0 && matches.len() >= max_matches {
                        return matches;
                    }
                }
            }
        }
        matches
    }

    /// Computes quick column stats reading ONLY the single target column block per chunk.
    pub fn quick_column_stats_streaming(
        &self,
        col_idx: usize,
        row_indices: Option<&[u64]>,
        cancel: &AtomicBool,
    ) -> Option<GridQuickStats> {
        if col_idx >= self.columns.len() {
            return None;
        }
        let mut non_null = 0usize;
        let mut null_count = 0usize;
        let mut sum = 0.0f64;
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        let mut num_count = 0usize;

        if let Some(indices) = row_indices {
            for &r in indices {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let Some((col, local)) = self.locate_col_cell(r, col_idx) else {
                    continue;
                };
                accumulate_col_cell(
                    &col,
                    local,
                    &mut non_null,
                    &mut null_count,
                    &mut sum,
                    &mut min,
                    &mut max,
                    &mut num_count,
                );
            }
        } else {
            let blocks: Vec<(usize, ColBlockMeta)> = {
                let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                guard
                    .chunks
                    .iter()
                    .filter_map(|m| m.col_blocks.get(col_idx).cloned().map(|b| (m.row_count as usize, b)))
                    .collect()
            };
            let file = File::open(self.file_path()).ok()?;
            let mut reader = BufReader::with_capacity(128 * 1024, file);
            for (row_count, blk) in blocks {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                reader.seek(SeekFrom::Start(blk.file_offset)).ok()?;
                let col = read_column_block(&mut reader, &blk, row_count).ok()?;
                for local in 0..row_count {
                    accumulate_col_cell(
                        &col,
                        local,
                        &mut non_null,
                        &mut null_count,
                        &mut sum,
                        &mut min,
                        &mut max,
                        &mut num_count,
                    );
                }
            }
        }

        Some(GridQuickStats {
            count: non_null,
            null_count,
            sum: (num_count > 0).then_some(sum),
            avg: (num_count > 0).then_some(sum / num_count as f64),
            min: (num_count > 0).then_some(min),
            max: (num_count > 0).then_some(max),
        })
    }

    /// Background-safe sort reading ONLY the single target `col_idx` block per chunk.
    pub fn sort_column_streaming(
        &self,
        col_idx: usize,
        asc: bool,
        cancel: &AtomicBool,
    ) -> Option<Vec<u64>> {
        let total = self.total_rows();
        if total > MAX_SPILLED_SORT_ROWS {
            return None;
        }
        let col_type = self.columns.get(col_idx)?.col_type;
        let blocks: Vec<(u64, usize, ColBlockMeta)> = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .chunks
                .iter()
                .filter_map(|m| {
                    m.col_blocks
                        .get(col_idx)
                        .cloned()
                        .map(|b| (m.row_start, m.row_count as usize, b))
                })
                .collect()
        };
        let file = File::open(self.file_path()).ok()?;
        let mut reader = BufReader::with_capacity(128 * 1024, file);

        match col_type {
            ColumnType::Int64 => {
                let mut pairs: Vec<(Option<i64>, u64)> = Vec::with_capacity(total as usize);
                for (row_start, row_count, blk) in blocks {
                    if cancel.load(Ordering::Relaxed) {
                        return None;
                    }
                    reader.seek(SeekFrom::Start(blk.file_offset)).ok()?;
                    let col = read_column_block(&mut reader, &blk, row_count).ok()?;
                    for i in 0..row_count {
                        pairs.push((col.get_i64(i), row_start + i as u64));
                    }
                }
                pairs.sort_by(|a, b| if asc { a.0.cmp(&b.0) } else { b.0.cmp(&a.0) });
                Some(pairs.into_iter().map(|(_, r)| r).collect())
            }
            ColumnType::Float64 => {
                let mut pairs: Vec<(Option<f64>, u64)> = Vec::with_capacity(total as usize);
                for (row_start, row_count, blk) in blocks {
                    if cancel.load(Ordering::Relaxed) {
                        return None;
                    }
                    reader.seek(SeekFrom::Start(blk.file_offset)).ok()?;
                    let col = read_column_block(&mut reader, &blk, row_count).ok()?;
                    for i in 0..row_count {
                        pairs.push((col.get_f64(i), row_start + i as u64));
                    }
                }
                pairs.sort_by(|a, b| {
                    let ord = match (a.0, b.0) {
                        (None, None) => std::cmp::Ordering::Equal,
                        (None, Some(_)) => std::cmp::Ordering::Less,
                        (Some(_), None) => std::cmp::Ordering::Greater,
                        (Some(x), Some(y)) => x.total_cmp(&y),
                    };
                    if asc {
                        ord
                    } else {
                        ord.reverse()
                    }
                });
                Some(pairs.into_iter().map(|(_, r)| r).collect())
            }
            _ => {
                let mut pairs: Vec<(Option<String>, u64)> = Vec::with_capacity(total as usize);
                for (row_start, row_count, blk) in blocks {
                    if cancel.load(Ordering::Relaxed) {
                        return None;
                    }
                    reader.seek(SeekFrom::Start(blk.file_offset)).ok()?;
                    let col = read_column_block(&mut reader, &blk, row_count).ok()?;
                    for i in 0..row_count {
                        let k = if col.is_null(i) {
                            None
                        } else {
                            Some(col.format_cell(i).to_ascii_lowercase())
                        };
                        pairs.push((k, row_start + i as u64));
                    }
                }
                pairs.sort_by(|a, b| if asc { a.0.cmp(&b.0) } else { b.0.cmp(&a.0) });
                Some(pairs.into_iter().map(|(_, r)| r).collect())
            }
        }
    }

    /// Streams each spilled chunk into a temporary `ResultSet` without polluting the UI LRU cache.
    pub fn visit_chunks(
        &self,
        cancel: &AtomicBool,
        on_chunk: &mut dyn FnMut(u64, &ResultSet) -> Result<bool, DbError>,
    ) -> Result<(), DbError> {
        let specs: Vec<(u64, usize, Vec<ColBlockMeta>)> = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .chunks
                .iter()
                .map(|m| (m.row_start, m.row_count as usize, m.col_blocks.clone()))
                .collect()
        };
        let file = File::open(self.file_path())?;
        let mut reader = BufReader::with_capacity(128 * 1024, file);
        for (row_start, row_count, blocks) in specs {
            if cancel.load(Ordering::Relaxed) {
                return Err(DbError::Cancelled);
            }
            let mut data = Vec::with_capacity(blocks.len());
            for blk in &blocks {
                reader.seek(SeekFrom::Start(blk.file_offset))?;
                data.push(read_column_block(&mut reader, blk, row_count)?);
            }
            let rs = ResultSet {
                columns: self.columns.clone(),
                data,
            };
            if !on_chunk(row_start, &rs)? {
                break;
            }
        }
        Ok(())
    }

    /// Streams only `col_idx` block per chunk without polluting the UI LRU cache.
    pub fn visit_column_blocks(
        &self,
        col_idx: usize,
        cancel: &AtomicBool,
        on_block: &mut dyn FnMut(u64, &ColumnData) -> Result<bool, DbError>,
    ) -> Result<(), DbError> {
        let specs: Vec<(u64, usize, ColBlockMeta)> = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .chunks
                .iter()
                .filter_map(|m| {
                    m.col_blocks
                        .get(col_idx)
                        .cloned()
                        .map(|b| (m.row_start, m.row_count as usize, b))
                })
                .collect()
        };
        let file = File::open(self.file_path())?;
        let mut reader = BufReader::with_capacity(128 * 1024, file);
        for (row_start, row_count, blk) in specs {
            if cancel.load(Ordering::Relaxed) {
                return Err(DbError::Cancelled);
            }
            reader.seek(SeekFrom::Start(blk.file_offset))?;
            let col = read_column_block(&mut reader, &blk, row_count)?;
            if !on_block(row_start, &col)? {
                break;
            }
        }
        Ok(())
    }
}

type ZoneMapBounds = (Option<(i64, i64)>, Option<(f64, f64)>);

fn compute_col_zone_map(col: &ColumnData) -> ZoneMapBounds {
    match col {
        ColumnData::Int64(c) => {
            let mut min = i64::MAX;
            let mut max = i64::MIN;
            let mut any = false;
            for i in 0..c.len() {
                if let Some(v) = c.get(i) {
                    min = min.min(v);
                    max = max.max(v);
                    any = true;
                }
            }
            (any.then_some((min, max)), None)
        }
        ColumnData::Float64(c) => {
            let mut min = f64::INFINITY;
            let mut max = f64::NEG_INFINITY;
            let mut any = false;
            for i in 0..c.len() {
                if let Some(v) = c.get(i) {
                    if v.is_finite() {
                        min = min.min(v);
                        max = max.max(v);
                        any = true;
                    }
                }
            }
            (None, any.then_some((min, max)))
        }
        _ => (None, None),
    }
}

#[allow(clippy::too_many_arguments)]
fn accumulate_col_cell(
    col: &ColumnData,
    row: usize,
    non_null: &mut usize,
    null_count: &mut usize,
    sum: &mut f64,
    min: &mut f64,
    max: &mut f64,
    num_count: &mut usize,
) {
    if col.is_null(row) {
        *null_count += 1;
        return;
    }
    *non_null += 1;
    let num = match col {
        ColumnData::Int64(v) => v.get(row).map(|n| n as f64),
        ColumnData::Float64(v) => v.get(row).filter(|f| f.is_finite()),
        ColumnData::Text(v) => v
            .get(row)
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|f| f.is_finite()),
        _ => None,
    };
    if let Some(val) = num {
        *sum += val;
        *min = (*min).min(val);
        *max = (*max).max(val);
        *num_count += 1;
    }
}

fn touch_lru<K: Copy + Eq>(order: &mut VecDeque<K>, key: K) {
    if order.back() == Some(&key) {
        return;
    }
    if let Some(pos) = order.iter().position(|k| *k == key) {
        order.remove(pos);
    }
    order.push_back(key);
}

fn insert_lru_chunk<K: Copy + Eq + std::hash::Hash, V>(
    order: &mut VecDeque<K>,
    map: &mut HashMap<K, V>,
    max_items: usize,
    key: K,
    val: V,
) {
    if let std::collections::hash_map::Entry::Occupied(mut entry) = map.entry(key) {
        touch_lru(order, key);
        entry.insert(val);
        return;
    }
    while map.len() >= max_items.max(1) {
        if let Some(old_key) = order.pop_front() {
            map.remove(&old_key);
        } else {
            break;
        }
    }
    order.push_back(key);
    map.insert(key, val);
}

fn insert_lru_col_budgeted(
    order: &mut VecDeque<(usize, usize)>,
    map: &mut HashMap<(usize, usize), Arc<ColumnData>>,
    cached_bytes: &mut usize,
    max_bytes: usize,
    key: (usize, usize),
    col: Arc<ColumnData>,
) {
    let new_bytes = col.heap_bytes();
    if let Some(prev) = map.insert(key, col) {
        *cached_bytes = cached_bytes
            .saturating_sub(prev.heap_bytes())
            .saturating_add(new_bytes);
        touch_lru(order, key);
    } else {
        order.push_back(key);
        *cached_bytes = cached_bytes.saturating_add(new_bytes);
    }
    while *cached_bytes > max_bytes && map.len() > 1 {
        if let Some(old_key) = order.pop_front() {
            if old_key == key {
                order.push_back(old_key);
                break;
            }
            if let Some(evicted) = map.remove(&old_key) {
                *cached_bytes = cached_bytes.saturating_sub(evicted.heap_bytes());
            }
        } else {
            break;
        }
    }
}

fn push_nulls(buf: &mut Vec<u8>, nulls: &NullBitmap) {
    match nulls.words() {
        Some(words) => {
            buf.push(1u8);
            let wc = u32::try_from(words.len()).unwrap_or(u32::MAX);
            buf.extend_from_slice(&wc.to_le_bytes());
            for &word in words {
                buf.extend_from_slice(&word.to_le_bytes());
            }
        }
        None => buf.push(0u8),
    }
}

fn read_u32_slice(slice: &mut &[u8]) -> Result<u32, DbError> {
    if slice.len() < 4 {
        return Err(DbError::Io(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "truncated spill u32",
        )));
    }
    let (head, rest) = slice.split_at(4);
    *slice = rest;
    Ok(u32::from_le_bytes([head[0], head[1], head[2], head[3]]))
}

fn read_u8_slice(slice: &mut &[u8]) -> Result<u8, DbError> {
    let Some((&first, rest)) = slice.split_first() else {
        return Err(DbError::Io(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "truncated spill u8",
        )));
    };
    *slice = rest;
    Ok(first)
}

fn read_u64_vec(slice: &mut &[u8], count: usize) -> Result<Vec<u64>, DbError> {
    let need = count.saturating_mul(8);
    if slice.len() < need {
        return Err(DbError::Io(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "truncated spill u64 array",
        )));
    }
    let (head, rest) = slice.split_at(need);
    *slice = rest;
    let (chunks, _) = head.as_chunks::<8>();
    let mut out = Vec::with_capacity(count);
    for &c in chunks {
        out.push(u64::from_le_bytes(c));
    }
    Ok(out)
}

fn read_nulls_slice(slice: &mut &[u8], row_count: usize) -> Result<NullBitmap, DbError> {
    let flag = read_u8_slice(slice)?;
    if flag == 0 {
        return Ok(NullBitmap::from_raw(None, row_count));
    }
    let wc = read_u32_slice(slice)? as usize;
    let words = read_u64_vec(slice, wc)?;
    Ok(NullBitmap::from_raw(Some(words), row_count))
}

fn serialize_column_to_vec(col: &ColumnData, out: &mut Vec<u8>) {
    match col {
        ColumnData::Int64(c) => {
            out.push(1u8);
            push_nulls(out, c.nulls());
            for &v in c.values() {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        ColumnData::Float64(c) => {
            out.push(2u8);
            push_nulls(out, c.nulls());
            for &v in c.values() {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        ColumnData::Bool(c) => {
            out.push(3u8);
            push_nulls(out, c.nulls());
            let words = c.bits();
            let wc = u32::try_from(words.len()).unwrap_or(u32::MAX);
            out.extend_from_slice(&wc.to_le_bytes());
            for &w in words {
                out.extend_from_slice(&w.to_le_bytes());
            }
        }
        ColumnData::Text(c) => {
            if let Some((dict_offs, dict_raw, codes)) = c.dict_parts() {
                out.push(6u8);
                push_nulls(out, c.nulls());
                let oc = u32::try_from(dict_offs.len()).unwrap_or(u32::MAX);
                out.extend_from_slice(&oc.to_le_bytes());
                for &off in dict_offs {
                    out.extend_from_slice(&off.to_le_bytes());
                }
                let raw_len = u32::try_from(dict_raw.len()).unwrap_or(u32::MAX);
                out.extend_from_slice(&raw_len.to_le_bytes());
                out.extend_from_slice(dict_raw);
                for &code in codes {
                    out.extend_from_slice(&code.to_le_bytes());
                }
            } else if let Some((offs, raw)) = c.flat_parts() {
                out.push(4u8);
                push_nulls(out, c.nulls());
                for &off in offs {
                    out.extend_from_slice(&off.to_le_bytes());
                }
                let raw_len = u32::try_from(raw.len()).unwrap_or(u32::MAX);
                out.extend_from_slice(&raw_len.to_le_bytes());
                out.extend_from_slice(raw);
            }
        }
        ColumnData::Bytes(c) => {
            out.push(5u8);
            push_nulls(out, c.nulls());
            for &off in c.offsets() {
                out.extend_from_slice(&off.to_le_bytes());
            }
            let raw = c.as_bytes();
            let raw_len = u32::try_from(raw.len()).unwrap_or(u32::MAX);
            out.extend_from_slice(&raw_len.to_le_bytes());
            out.extend_from_slice(raw);
        }
    }
}

fn read_column_block<R: Read>(
    r: &mut R,
    meta: &ColBlockMeta,
    row_count: usize,
) -> Result<ColumnData, DbError> {
    let mut disk_buf = vec![0u8; meta.disk_len as usize];
    r.read_exact(&mut disk_buf)?;

    let raw_buf = if meta.compressed {
        zstd::bulk::decompress(&disk_buf, meta.raw_len as usize)
            .map_err(|e| DbError::Io(std::io::Error::other(format!("zstd spill decode: {e}"))))?
    } else {
        disk_buf
    };
    deserialize_column_from_slice(&raw_buf, row_count)
}

fn deserialize_column_from_slice(raw: &[u8], row_count: usize) -> Result<ColumnData, DbError> {
    let mut s = raw;
    let tag = read_u8_slice(&mut s)?;
    match tag {
        1 => {
            let nulls = read_nulls_slice(&mut s, row_count)?;
            let need = row_count.saturating_mul(8);
            if s.len() < need {
                return Err(DbError::Io(std::io::Error::other("truncated i64 spill col")));
            }
            let (chunks, _) = s[..need].as_chunks::<8>();
            let mut values = Vec::with_capacity(row_count);
            for &c in chunks {
                values.push(i64::from_le_bytes(c));
            }
            Ok(ColumnData::Int64(Int64Column::from_raw(values, nulls)))
        }
        2 => {
            let nulls = read_nulls_slice(&mut s, row_count)?;
            let need = row_count.saturating_mul(8);
            if s.len() < need {
                return Err(DbError::Io(std::io::Error::other("truncated f64 spill col")));
            }
            let (chunks, _) = s[..need].as_chunks::<8>();
            let mut values = Vec::with_capacity(row_count);
            for &c in chunks {
                values.push(f64::from_le_bytes(c));
            }
            Ok(ColumnData::Float64(Float64Column::from_raw(values, nulls)))
        }
        3 => {
            let nulls = read_nulls_slice(&mut s, row_count)?;
            let wc = read_u32_slice(&mut s)? as usize;
            let words = read_u64_vec(&mut s, wc)?;
            Ok(ColumnData::Bool(BoolColumn::from_raw(words, nulls)))
        }
        4 => {
            let nulls = read_nulls_slice(&mut s, row_count)?;
            let mut offsets = Vec::with_capacity(row_count + 1);
            for _ in 0..=row_count {
                offsets.push(read_u32_slice(&mut s)?);
            }
            let raw_len = read_u32_slice(&mut s)? as usize;
            if s.len() < raw_len {
                return Err(DbError::Io(std::io::Error::other("truncated flat text spill")));
            }
            let text = String::from_utf8(s[..raw_len].to_vec())
                .map_err(|e| DbError::Io(std::io::Error::other(format!("corrupt spill UTF-8: {e}"))))?;
            Ok(ColumnData::Text(TextColumn::from_raw(offsets, text, nulls)))
        }
        6 => {
            let nulls = read_nulls_slice(&mut s, row_count)?;
            let oc = read_u32_slice(&mut s)? as usize;
            let mut dict_offsets = Vec::with_capacity(oc);
            for _ in 0..oc {
                dict_offsets.push(read_u32_slice(&mut s)?);
            }
            let raw_len = read_u32_slice(&mut s)? as usize;
            if s.len() < raw_len {
                return Err(DbError::Io(std::io::Error::other("truncated dict text spill")));
            }
            let (raw_bytes, code_bytes) = s.split_at(raw_len);
            let dict_data = String::from_utf8(raw_bytes.to_vec())
                .map_err(|e| DbError::Io(std::io::Error::other(format!("corrupt dict UTF-8: {e}"))))?;
            let need_codes = row_count.saturating_mul(2);
            if code_bytes.len() < need_codes {
                return Err(DbError::Io(std::io::Error::other("truncated dict codes spill")));
            }
            let (code_chunks, _) = code_bytes[..need_codes].as_chunks::<2>();
            let mut codes = Vec::with_capacity(row_count);
            for &c in code_chunks {
                codes.push(u16::from_le_bytes(c));
            }
            Ok(ColumnData::Text(TextColumn::from_dict_raw(
                dict_offsets,
                dict_data,
                codes,
                nulls,
            )))
        }
        5 => {
            let nulls = read_nulls_slice(&mut s, row_count)?;
            let mut offsets = Vec::with_capacity(row_count + 1);
            for _ in 0..=row_count {
                offsets.push(read_u32_slice(&mut s)?);
            }
            let raw_len = read_u32_slice(&mut s)? as usize;
            if s.len() < raw_len {
                return Err(DbError::Io(std::io::Error::other("truncated bytes spill")));
            }
            Ok(ColumnData::Bytes(BytesColumn::from_raw(
                offsets,
                s[..raw_len].to_vec(),
                nulls,
            )))
        }
        other => Err(DbError::Io(std::io::Error::other(format!(
            "unknown spill column tag {other}"
        )))),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteTableSpec {
    pub schema: String,
    pub table: String,
    pub db_kind: DbKind,
    pub pk_columns: Vec<String>,
}

/// Bounded LRU virtual table browser for remote tables (10M..1B+ rows) using OFFSET/KEYSET SQL.
#[derive(Debug)]
pub struct RemotePagedStore {
    pub spec: RemoteTableSpec,
    pub columns: Vec<ColumnSchema>,
    pub total_rows: u64,
    pub page_size: usize,
    pub max_cached_pages: usize,
    pub max_cache_bytes: usize,
    pub sort: Option<(usize, bool)>,
    pub filter_text: String,
    pages: HashMap<u64, Arc<ResultSet>>,
    lru_order: VecDeque<u64>,
    in_flight: HashSet<u64>,
    last_keyset: Option<(u64, String)>,
}

impl RemotePagedStore {
    pub fn new(
        spec: RemoteTableSpec,
        columns: Vec<ColumnSchema>,
        total_rows: u64,
        first_page: Option<ResultSet>,
    ) -> Self {
        let mut pages = HashMap::new();
        let mut lru_order = VecDeque::new();
        if let Some(p0) = first_page {
            pages.insert(0, Arc::new(p0));
            lru_order.push_back(0);
        }
        Self {
            spec,
            columns,
            total_rows,
            page_size: DEFAULT_REMOTE_PAGE_SIZE,
            max_cached_pages: DEFAULT_REMOTE_LRU_PAGES,
            max_cache_bytes: DEFAULT_REMOTE_CACHE_BYTES,
            sort: None,
            filter_text: String::new(),
            pages,
            lru_order,
            in_flight: HashSet::new(),
            last_keyset: None,
        }
    }

    pub fn has_cached_pages(&self) -> bool {
        !self.pages.is_empty()
    }

    pub fn evict_cache(&mut self) {
        self.pages.clear();
        self.lru_order.clear();
    }

    pub fn insert_page(&mut self, page_idx: u64, mut page: ResultSet) {
        page.shrink_to_fit();
        self.in_flight.remove(&page_idx);
        if self.columns.is_empty() && !page.columns.is_empty() {
            self.columns = page.columns.clone();
        }
        if let Some(pk_name) = self.spec.pk_columns.first() {
            if self.spec.pk_columns.len() == 1
                && self.sort.is_none()
                && self.filter_text.trim().is_empty()
            {
                if let Some(pk_col) = self.columns.iter().position(|c| &c.name == pk_name) {
                    if page.row_count() > 0
                        && matches!(
                            page.columns.get(pk_col).map(|c| c.col_type),
                            Some(ColumnType::Int64)
                        )
                    {
                        if let Some(last_pk) =
                            page.data.get(pk_col).and_then(|c| c.get_i64(page.row_count() - 1))
                        {
                            self.last_keyset = Some((page_idx, last_pk.to_string()));
                        }
                    }
                }
            }
        }
        insert_lru_chunk(
            &mut self.lru_order,
            &mut self.pages,
            self.max_cached_pages,
            page_idx,
            Arc::new(page),
        );
        while self.estimated_ram_bytes() > self.max_cache_bytes && self.pages.len() > 1 {
            if let Some(old_page) = self.lru_order.pop_front() {
                if old_page == page_idx {
                    self.lru_order.push_back(old_page);
                    break;
                }
                self.pages.remove(&old_page);
            } else {
                break;
            }
        }
    }

    pub fn mark_in_flight(&mut self, page_idx: u64) -> bool {
        if self.pages.contains_key(&page_idx) || self.in_flight.contains(&page_idx) {
            return false;
        }
        self.in_flight.insert(page_idx);
        true
    }

    pub fn clear_in_flight(&mut self, page_idx: u64) {
        self.in_flight.remove(&page_idx);
    }

    pub fn clear_pages_for_requery(&mut self) {
        self.pages.clear();
        self.lru_order.clear();
        self.in_flight.clear();
        self.last_keyset = None;
    }

    pub fn needs_pages_for_range(&self, start_row: u64, end_row: u64) -> Vec<u64> {
        if self.total_rows == 0 || end_row <= start_row || self.page_size == 0 {
            return Vec::new();
        }
        let ps = self.page_size as u64;
        let first_page = start_row / ps;
        let last_page = end_row.saturating_sub(1) / ps;
        let mut missing = Vec::new();
        for p in first_page..=last_page {
            if !self.pages.contains_key(&p) && !self.in_flight.contains(&p) {
                missing.push(p);
            }
        }
        missing
    }

    pub fn cell_single_line(&mut self, row: u64, col: usize, max_chars: usize) -> CellDisplay {
        if self.page_size == 0 || row >= self.total_rows {
            return CellDisplay::Loaded {
                text: String::new(),
                is_null: true,
            };
        }
        let page_idx = row / self.page_size as u64;
        let local = (row % self.page_size as u64) as usize;
        if let Some(page) = self.pages.get(&page_idx).cloned() {
            touch_lru(&mut self.lru_order, page_idx);
            if local >= page.row_count() {
                return CellDisplay::Loaded {
                    text: String::new(),
                    is_null: true,
                };
            }
            let is_null = page.is_null(local, col);
            let text = if is_null {
                "NULL".to_string()
            } else {
                page.format_cell_single_line(local, col, max_chars)
            };
            CellDisplay::Loaded { text, is_null }
        } else {
            CellDisplay::Loading
        }
    }

    pub fn cell_full(&self, row: u64, col: usize) -> Option<String> {
        if self.page_size == 0 {
            return None;
        }
        let page_idx = row / self.page_size as u64;
        let local = (row % self.page_size as u64) as usize;
        let page = self.pages.get(&page_idx)?;
        (local < page.row_count()).then(|| page.format_cell(local, col).into_owned())
    }

    pub fn row_tsv(&self, row: u64) -> Option<String> {
        if self.page_size == 0 {
            return None;
        }
        let page_idx = row / self.page_size as u64;
        let local = (row % self.page_size as u64) as usize;
        let page = self.pages.get(&page_idx)?;
        (local < page.row_count()).then(|| page.format_row_tsv(local))
    }

    pub fn keyset_hint_for_page(&self, page_idx: u64) -> Option<String> {
        if page_idx == 0 {
            return None;
        }
        self.last_keyset
            .as_ref()
            .filter(|(prev_p, _)| *prev_p + 1 == page_idx)
            .map(|(_, val)| val.clone())
    }

    pub fn estimated_ram_bytes(&self) -> usize {
        self.pages.values().map(|p| p.estimated_heap_bytes()).sum()
    }

    pub fn cached_page_snapshot(&self) -> Vec<(u64, Arc<ResultSet>)> {
        let mut out: Vec<(u64, Arc<ResultSet>)> = self
            .pages
            .iter()
            .map(|(&p, rs)| (p, Arc::clone(rs)))
            .collect();
        out.sort_by_key(|(p, _)| *p);
        out
    }
}

pub fn quote_ident_for_kind(ident: &str, kind: DbKind) -> String {
    match kind {
        DbKind::Mssql => format!("[{}]", ident.replace(']', "]]")),
        DbKind::Mysql => format!("`{}`", ident.replace('`', "``")),
        DbKind::Postgres | DbKind::Sqlite => format!("\"{}\"", ident.replace('"', "\"\"")),
        DbKind::Mongo => escape_json_str(ident),
    }
}

pub fn qualified_table_for_kind(spec: &RemoteTableSpec) -> String {
    match spec.db_kind {
        DbKind::Mongo => spec.table.clone(),
        DbKind::Sqlite if spec.schema.is_empty() || spec.schema == "main" => {
            quote_ident_for_kind(&spec.table, spec.db_kind)
        }
        _ => format!(
            "{}.{}",
            quote_ident_for_kind(&spec.schema, spec.db_kind),
            quote_ident_for_kind(&spec.table, spec.db_kind)
        ),
    }
}

fn escape_sql_like(raw: &str) -> String {
    raw.replace('\'', "''")
}

fn escape_json_str(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('"');
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn escape_regex_json(raw: &str) -> String {
    let mut regex_escaped = String::with_capacity(raw.len() * 2);
    for ch in raw.chars() {
        if matches!(
            ch,
            '.' | '^' | '$' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '\\'
        ) {
            regex_escaped.push('\\');
        }
        regex_escaped.push(ch);
    }
    escape_json_str(&regex_escaped)
}

fn build_mongo_filter_json(columns: &[ColumnSchema], filter_text: &str) -> String {
    let trimmed = filter_text.trim();
    if trimmed.is_empty() || columns.is_empty() {
        return "{}".to_string();
    }
    let pat = escape_regex_json(trimmed);
    let clauses: Vec<String> = columns
        .iter()
        .take(12)
        .map(|col| {
            let key = escape_json_str(&col.name);
            format!("{{ {key}: {{ \"$regex\": {pat}, \"$options\": \"i\" }} }}")
        })
        .collect();
    format!("{{ \"$or\": [{}] }}", clauses.join(", "))
}

pub fn build_where_clause(spec: &RemoteTableSpec, columns: &[ColumnSchema], filter_text: &str) -> String {
    if spec.db_kind == DbKind::Mongo {
        return build_mongo_filter_json(columns, filter_text);
    }
    let trimmed = filter_text.trim();
    if trimmed.is_empty() || columns.is_empty() {
        return String::new();
    }
    let escaped = escape_sql_like(trimmed);
    let preds: Vec<String> = columns
        .iter()
        .take(12)
        .map(|col| {
            let qcol = quote_ident_for_kind(&col.name, spec.db_kind);
            match spec.db_kind {
                DbKind::Postgres => format!("CAST({qcol} AS TEXT) ILIKE '%{escaped}%'"),
                DbKind::Mssql => format!("CAST({qcol} AS NVARCHAR(256)) LIKE N'%{escaped}%'"),
                DbKind::Mysql => format!("CAST({qcol} AS CHAR) LIKE '%{escaped}%'"),
                DbKind::Sqlite => format!("CAST({qcol} AS TEXT) LIKE '%{escaped}%'"),
                DbKind::Mongo => unreachable!(),
            }
        })
        .collect();
    format!(" WHERE ({})", preds.join(" OR "))
}

pub fn build_count_sql(spec: &RemoteTableSpec, columns: &[ColumnSchema], filter_text: &str) -> String {
    if spec.db_kind == DbKind::Mongo {
        let coll = escape_json_str(&spec.table);
        let filter_json = build_mongo_filter_json(columns, filter_text);
        return format!("db.getCollection({coll}).countDocuments({filter_json})");
    }
    let qualified = qualified_table_for_kind(spec);
    let where_sql = build_where_clause(spec, columns, filter_text);
    format!("SELECT COUNT(*) FROM {qualified}{where_sql};")
}

pub fn build_paged_select_sql(
    spec: &RemoteTableSpec,
    columns: &[ColumnSchema],
    page_idx: u64,
    page_size: usize,
    sort: Option<(usize, bool)>,
    filter_text: &str,
    keyset_after_pk: Option<&str>,
) -> String {
    let limit = page_size.max(1);
    let offset = page_idx.saturating_mul(limit as u64);
    if spec.db_kind == DbKind::Mongo {
        let coll = escape_json_str(&spec.table);
        let filter_json = build_mongo_filter_json(columns, filter_text);
        let sort_json = build_order_by_sql(spec, columns, sort);
        return format!(
            "db.getCollection({coll}).find({filter_json}).sort({sort_json}).skip({offset}).limit({limit})"
        );
    }
    let qualified = qualified_table_for_kind(spec);

    if let Some(after_val) = keyset_after_pk {
        if spec.pk_columns.len() == 1 && sort.is_none() && filter_text.trim().is_empty() {
            let pk = quote_ident_for_kind(&spec.pk_columns[0], spec.db_kind);
            return match spec.db_kind {
                DbKind::Mssql => format!(
                    "SELECT TOP {limit} * FROM {qualified} WHERE {pk} > {after_val} ORDER BY {pk} ASC;"
                ),
                DbKind::Postgres | DbKind::Mysql | DbKind::Sqlite => format!(
                    "SELECT * FROM {qualified} WHERE {pk} > {after_val} ORDER BY {pk} ASC LIMIT {limit};"
                ),
                DbKind::Mongo => unreachable!(),
            };
        }
    }

    let where_sql = build_where_clause(spec, columns, filter_text);
    let order_sql = build_order_by_sql(spec, columns, sort);
    match spec.db_kind {
        DbKind::Mssql => format!(
            "SELECT * FROM {qualified}{where_sql}{order_sql} OFFSET {offset} ROWS FETCH NEXT {limit} ROWS ONLY;"
        ),
        DbKind::Postgres | DbKind::Mysql | DbKind::Sqlite => {
            format!("SELECT * FROM {qualified}{where_sql}{order_sql} LIMIT {limit} OFFSET {offset};")
        }
        DbKind::Mongo => unreachable!(),
    }
}

fn build_order_by_sql(
    spec: &RemoteTableSpec,
    columns: &[ColumnSchema],
    sort: Option<(usize, bool)>,
) -> String {
    if spec.db_kind == DbKind::Mongo {
        if let Some((col_idx, asc)) = sort {
            if let Some(col) = columns.get(col_idx) {
                let key = escape_json_str(&col.name);
                let dir = if asc { 1 } else { -1 };
                return format!("{{ {key}: {dir} }}");
            }
        }
        return "{ \"_id\": 1 }".to_string();
    }
    if let Some((col_idx, asc)) = sort {
        if let Some(col) = columns.get(col_idx) {
            let q = quote_ident_for_kind(&col.name, spec.db_kind);
            let dir = if asc { "ASC" } else { "DESC" };
            return format!(" ORDER BY {q} {dir}");
        }
    }
    if spec.pk_columns.is_empty() {
        if matches!(spec.db_kind, DbKind::Mssql) {
            return " ORDER BY (SELECT NULL)".to_string();
        }
        String::new()
    } else {
        let cols: Vec<String> = spec
            .pk_columns
            .iter()
            .map(|c| quote_ident_for_kind(c, spec.db_kind))
            .collect();
        format!(" ORDER BY {}", cols.join(", "))
    }
}

/// Unified grid data backend supporting <=100k InMemory, >100k Spilled, and >10M RemotePaged sources.
#[derive(Debug, Clone)]
pub enum VirtualGridSource {
    InMemory(Arc<ResultSet>),
    Spilled(Arc<SpilledColumnStore>),
    RemotePaged(Arc<Mutex<RemotePagedStore>>),
}

impl VirtualGridSource {
    pub fn columns(&self) -> Vec<ColumnSchema> {
        match self {
            Self::InMemory(rs) => rs.columns.clone(),
            Self::Spilled(store) => store.columns().to_vec(),
            Self::RemotePaged(store) => {
                let guard = store.lock().unwrap_or_else(|e| e.into_inner());
                guard.columns.clone()
            }
        }
    }

    pub fn total_rows(&self) -> u64 {
        match self {
            Self::InMemory(rs) => rs.row_count() as u64,
            Self::Spilled(store) => store.total_rows(),
            Self::RemotePaged(store) => {
                let guard = store.lock().unwrap_or_else(|e| e.into_inner());
                guard.total_rows
            }
        }
    }

    pub fn mode_label(&self) -> &'static str {
        match self {
            Self::InMemory(_) => "IN-MEMORY",
            Self::Spilled(_) => "DISK-SPILL",
            Self::RemotePaged(_) => "LIVE-PAGED",
        }
    }

    pub fn estimated_ram_bytes(&self) -> usize {
        match self {
            Self::InMemory(rs) => rs.estimated_heap_bytes(),
            Self::Spilled(store) => store.estimated_ram_bytes(),
            Self::RemotePaged(store) => {
                let guard = store.lock().unwrap_or_else(|e| e.into_inner());
                guard.estimated_ram_bytes()
            }
        }
    }

    pub fn evict_cache(&self) {
        match self {
            Self::InMemory(_) => {}
            Self::Spilled(store) => store.evict_cache(),
            Self::RemotePaged(store) => {
                if let Ok(mut guard) = store.lock() {
                    guard.evict_cache();
                }
            }
        }
    }

    pub fn cell_single_line(&self, row: u64, col: usize, max_chars: usize) -> CellDisplay {
        match self {
            Self::InMemory(rs) => {
                let r = row as usize;
                let is_null = rs.is_null(r, col);
                let text = if is_null {
                    "NULL".to_string()
                } else {
                    rs.format_cell_single_line(r, col, max_chars)
                };
                CellDisplay::Loaded { text, is_null }
            }
            Self::Spilled(store) => {
                let is_null = store.is_null(row, col);
                let text = if is_null {
                    "NULL".to_string()
                } else {
                    store.format_cell_single_line(row, col, max_chars)
                };
                CellDisplay::Loaded { text, is_null }
            }
            Self::RemotePaged(store) => {
                let mut guard = store.lock().unwrap_or_else(|e| e.into_inner());
                guard.cell_single_line(row, col, max_chars)
            }
        }
    }

    pub fn cell_full(&self, row: u64, col: usize) -> Option<String> {
        match self {
            Self::InMemory(rs) => {
                let r = row as usize;
                (r < rs.row_count()).then(|| rs.format_cell(r, col).into_owned())
            }
            Self::Spilled(store) => (row < store.total_rows()).then(|| store.format_cell(row, col)),
            Self::RemotePaged(store) => {
                let guard = store.lock().unwrap_or_else(|e| e.into_inner());
                guard.cell_full(row, col)
            }
        }
    }

    pub fn row_tsv(&self, row: u64) -> Option<String> {
        match self {
            Self::InMemory(rs) => {
                let r = row as usize;
                (r < rs.row_count()).then(|| rs.format_row_tsv(r))
            }
            Self::Spilled(store) => store.format_row_tsv(row),
            Self::RemotePaged(store) => {
                let guard = store.lock().unwrap_or_else(|e| e.into_inner());
                guard.row_tsv(row)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::ColumnType;

    fn sample_chunk(start_id: i64, rows: usize) -> ResultSet {
        let mut c0 = Int64Column::with_capacity(rows);
        let mut c1 = Float64Column::with_capacity(rows);
        let mut c2 = TextColumn::with_capacity(rows, 16);
        let mut c3 = BoolColumn::with_capacity(rows);
        for i in 0..rows {
            let id = start_id + i as i64;
            c0.push(Some(id));
            if id % 10 == 0 {
                c1.push(None);
            } else {
                c1.push(Some(id as f64 * 1.5));
            }
            c2.push_str(Some(&format!("ITEM-{id}")));
            c3.push(Some(id % 2 == 0));
        }
        ResultSet {
            columns: vec![
                ColumnSchema { name: "Id".into(), col_type: ColumnType::Int64 },
                ColumnSchema { name: "Amt".into(), col_type: ColumnType::Float64 },
                ColumnSchema { name: "Code".into(), col_type: ColumnType::Text },
                ColumnSchema { name: "Flag".into(), col_type: ColumnType::Bool },
            ],
            data: vec![
                ColumnData::Int64(c0),
                ColumnData::Float64(c1),
                ColumnData::Text(c2),
                ColumnData::Bool(c3),
            ],
        }
    }

    #[test]
    fn spilled_column_store_streams_random_access_filter_and_drops_temp_file() {
        let cols = sample_chunk(0, 1).columns;
        let store = SpilledColumnStore::create(cols, 2).expect("create spill store");
        let path = store.file_path();
        assert!(path.exists());

        store.append_chunk(sample_chunk(0, 100)).expect("chunk 0");
        store.append_chunk(sample_chunk(100, 100)).expect("chunk 1");
        store.append_chunk(sample_chunk(200, 50)).expect("chunk 2");

        assert_eq!(store.total_rows(), 250);
        assert_eq!(store.chunk_count(), 3);
        assert!(store.disk_bytes() > 0);
        assert_eq!(store.format_cell(0, 2), "ITEM-0");
        assert!(store.is_null(10, 1));
        assert_eq!(store.format_cell(249, 2), "ITEM-249");

        let cancel = AtomicBool::new(false);
        let hits = store.filter_streaming("item-199", &cancel, 100);
        assert_eq!(hits, vec![199]);

        let stats = store
            .quick_column_stats_streaming(1, None, &cancel)
            .expect("stats");
        assert_eq!(stats.null_count, 25);
        assert_eq!(stats.count, 225);

        let sorted = store
            .sort_column_streaming(0, false, &cancel)
            .expect("sorted");
        assert_eq!(sorted[0], 249);
        assert_eq!(sorted[249], 0);

        drop(store);
        assert!(!path.exists(), "spill file must be unlinked on Drop");
    }

    #[test]
    fn spilled_store_v2_lazy_column_projection_zstd_dict_and_cache_eviction() {
        const COLS: usize = 20;
        const ROWS: usize = 1_000;
        let schemas: Vec<ColumnSchema> = (0..COLS)
            .map(|c| ColumnSchema {
                name: format!("col_{c}"),
                col_type: if c == 0 {
                    ColumnType::Int64
                } else {
                    ColumnType::Text
                },
            })
            .collect();
        let store = SpilledColumnStore::create_with_budget(schemas.clone(), 512 * 1024)
            .expect("create v2 spill");
        let path = store.file_path();

        let mut data = Vec::with_capacity(COLS);
        let mut c0 = Int64Column::with_capacity(ROWS);
        for i in 0..ROWS {
            c0.push(Some(i as i64));
        }
        data.push(ColumnData::Int64(c0));
        for c in 1..COLS {
            let mut tc = TextColumn::with_capacity(ROWS, 24);
            for r in 0..ROWS {
                tc.push_str(Some(if (r + c) % 2 == 0 {
                    "ERP-STATUS-POSTED"
                } else {
                    "ERP-STATUS-DRAFT"
                }));
            }
            data.push(ColumnData::Text(tc));
        }
        store
            .append_chunk(ResultSet {
                columns: schemas,
                data,
            })
            .expect("append wide chunk");

        // Evict initial cache so we measure cold lazy projection of only 2 of 20 columns.
        store.evict_cache();
        assert_eq!(store.cached_column_count(), 0);

        assert_eq!(store.format_cell_single_line(42, 0, 32), "42");
        assert_eq!(store.format_cell_single_line(42, 1, 32), "ERP-STATUS-DRAFT");
        assert_eq!(
            store.cached_column_count(),
            2,
            "lazy projection must only load the 2 requested columns out of 20"
        );
        // 19 repetitive text columns compressed via Dict + Zstd should take minimal disk space.
        assert!(
            store.disk_bytes() < 32 * 1024,
            "expected dict+zstd disk < 32 KB, got {} B",
            store.disk_bytes()
        );

        drop(store);
        assert!(!path.exists());
    }

    #[test]
    fn remote_paged_store_generates_safe_sql_for_all_4_dialects_and_keyset() {
        let cols = vec![
            ColumnSchema { name: "Id".into(), col_type: ColumnType::Int64 },
            ColumnSchema { name: "Name".into(), col_type: ColumnType::Text },
        ];
        let ms_spec = RemoteTableSpec {
            schema: "dbo".into(),
            table: "Orders".into(),
            db_kind: DbKind::Mssql,
            pk_columns: vec!["Id".into()],
        };
        let sql_ms = build_paged_select_sql(&ms_spec, &cols, 5, 1000, None, "", None);
        assert_eq!(
            sql_ms,
            "SELECT * FROM [dbo].[Orders] ORDER BY [Id] OFFSET 5000 ROWS FETCH NEXT 1000 ROWS ONLY;"
        );
        let sql_keyset = build_paged_select_sql(&ms_spec, &cols, 1, 1000, None, "", Some("1000"));
        assert_eq!(
            sql_keyset,
            "SELECT TOP 1000 * FROM [dbo].[Orders] WHERE [Id] > 1000 ORDER BY [Id] ASC;"
        );

        let pg_spec = RemoteTableSpec {
            schema: "public".into(),
            table: "Orders".into(),
            db_kind: DbKind::Postgres,
            pk_columns: vec!["Id".into()],
        };
        let sql_pg = build_paged_select_sql(&pg_spec, &cols, 2, 500, Some((1, false)), "O'Reilly", None);
        assert!(sql_pg.contains("WHERE (CAST(\"Id\" AS TEXT) ILIKE '%O''Reilly%'"));
        assert!(sql_pg.contains("ORDER BY \"Name\" DESC LIMIT 500 OFFSET 1000;"));

        let mongo_spec = RemoteTableSpec {
            schema: "orders".into(),
            table: "invoices".into(),
            db_kind: DbKind::Mongo,
            pk_columns: vec!["_id".into()],
        };
        let m_count = build_count_sql(&mongo_spec, &cols, "a.b");
        assert_eq!(
            m_count,
            "db.getCollection(\"invoices\").countDocuments({ \"$or\": [{ \"Id\": { \"$regex\": \"a\\\\.b\", \"$options\": \"i\" } }, { \"Name\": { \"$regex\": \"a\\\\.b\", \"$options\": \"i\" } }] })"
        );
        let m_page = build_paged_select_sql(&mongo_spec, &cols, 2, 100, Some((1, false)), "", None);
        assert_eq!(
            m_page,
            "db.getCollection(\"invoices\").find({}).sort({ \"Name\": -1 }).skip(200).limit(100)"
        );
    }
}
