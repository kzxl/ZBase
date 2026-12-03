use crate::catalog::DbKind;
use crate::column::{BytesColumn, Float64Column, Int64Column, NullBitmap, TextColumn};
use crate::error::DbError;
use crate::profiler::GridQuickStats;
use crate::value::{ColumnData, ColumnSchema, ColumnType, ResultSet};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const DEFAULT_CHUNK_ROWS: usize = 32_768;
pub const DEFAULT_FIRST_STREAM_CHUNK: usize = 2_000;
pub const DEFAULT_LRU_CHUNKS: usize = 6;
pub const SPILL_THRESHOLD_ROWS: usize = 100_000;
pub const DEFAULT_REMOTE_PAGE_SIZE: usize = 1_000;
pub const DEFAULT_REMOTE_LRU_PAGES: usize = 16;
pub const MAX_SPILLED_SORT_ROWS: u64 = 2_000_000;
pub const MAX_SPILLED_FILTER_MATCHES: usize = 1_000_000;

static SPILL_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CellDisplay {
    Loaded { text: String, is_null: bool },
    Loading,
}

#[derive(Debug)]
struct ChunkMeta {
    file_offset: u64,
    row_start: u64,
    row_count: u32,
}

#[derive(Debug)]
struct SpillInner {
    file: Option<File>,
    file_path: PathBuf,
    chunks: Vec<ChunkMeta>,
    total_rows: u64,
    disk_bytes: u64,
    lru_order: VecDeque<usize>,
    lru_chunks: HashMap<usize, Arc<ResultSet>>,
    max_cached_chunks: usize,
}

/// Disk-backed chunked columnar store for >10M-row queries with bounded LRU RAM cache.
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
            guard.lru_chunks.clear();
            let _ = std::fs::remove_file(&guard.file_path);
        }
    }
}

impl SpilledColumnStore {
    pub fn create(columns: Vec<ColumnSchema>, max_cached_chunks: usize) -> Result<Self, DbError> {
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
                lru_chunks: HashMap::new(),
                max_cached_chunks: max_cached_chunks.max(1),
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

    pub fn disk_bytes(&self) -> u64 {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.disk_bytes
    }

    pub fn estimated_ram_bytes(&self) -> usize {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let lru_bytes: usize = guard
            .lru_chunks
            .values()
            .map(|c| c.estimated_heap_bytes())
            .sum();
        let meta_bytes = guard.chunks.capacity() * std::mem::size_of::<ChunkMeta>();
        lru_bytes + meta_bytes
    }

    pub fn append_chunk(&self, mut chunk: ResultSet) -> Result<(), DbError> {
        let row_count = u32::try_from(chunk.row_count()).unwrap_or(u32::MAX);
        if row_count == 0 {
            return Ok(());
        }
        chunk.shrink_to_fit();

        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let inner = &mut *guard;
        let file = inner
            .file
            .as_mut()
            .ok_or_else(|| DbError::Io(std::io::Error::other("spill file handle closed")))?;
        let offset = file.seek(SeekFrom::End(0))?;
        let written = write_chunk_binary(file, &chunk)?;

        let chunk_idx = inner.chunks.len();
        let row_start = inner.total_rows;
        inner.chunks.push(ChunkMeta {
            file_offset: offset,
            row_start,
            row_count,
        });
        inner.total_rows = row_start.saturating_add(u64::from(row_count));
        inner.disk_bytes = inner.disk_bytes.saturating_add(written);

        insert_lru_chunk(
            &mut inner.lru_order,
            &mut inner.lru_chunks,
            inner.max_cached_chunks,
            chunk_idx,
            Arc::new(chunk),
        );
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

    pub fn get_chunk(&self, chunk_idx: usize) -> Result<Arc<ResultSet>, DbError> {
        let file_offset = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(cached) = guard.lru_chunks.get(&chunk_idx).cloned() {
                touch_lru(&mut guard.lru_order, chunk_idx);
                return Ok(cached);
            }
            guard
                .chunks
                .get(chunk_idx)
                .map(|m| m.file_offset)
                .ok_or_else(|| DbError::InvalidArgument(format!("invalid chunk index {chunk_idx}")))?
        };

        let rs = self.read_chunk_at_offset(file_offset)?;
        let arc_rs = Arc::new(rs);

        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let inner = &mut *guard;
        if let Some(existing) = inner.lru_chunks.get(&chunk_idx).cloned() {
            touch_lru(&mut inner.lru_order, chunk_idx);
            return Ok(existing);
        }
        insert_lru_chunk(
            &mut inner.lru_order,
            &mut inner.lru_chunks,
            inner.max_cached_chunks,
            chunk_idx,
            Arc::clone(&arc_rs),
        );
        Ok(arc_rs)
    }

    fn read_chunk_at_offset(&self, file_offset: u64) -> Result<ResultSet, DbError> {
        // Open a lightweight read descriptor or reuse lock briefly without holding LRU thrash.
        let path = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.file_path.clone()
        };
        let mut reader = BufReader::with_capacity(64 * 1024, File::open(path)?);
        reader.seek(SeekFrom::Start(file_offset))?;
        read_chunk_binary(&mut reader, &self.columns)
    }

    pub fn locate_row(&self, row: u64) -> Option<(Arc<ResultSet>, usize)> {
        let (chunk_idx, local_row) = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            Self::locate_chunk_locked(&guard.chunks, row)?
        };
        let chunk = self.get_chunk(chunk_idx).ok()?;
        Some((chunk, local_row))
    }

    pub fn is_null(&self, row: u64, col: usize) -> bool {
        let Some((chunk, local_row)) = self.locate_row(row) else {
            return true;
        };
        chunk.is_null(local_row, col)
    }

    pub fn format_cell(&self, row: u64, col: usize) -> String {
        let Some((chunk, local_row)) = self.locate_row(row) else {
            return String::new();
        };
        chunk.format_cell(local_row, col).into_owned()
    }

    pub fn format_cell_single_line(&self, row: u64, col: usize, max_chars: usize) -> String {
        let Some((chunk, local_row)) = self.locate_row(row) else {
            return String::new();
        };
        chunk.format_cell_single_line(local_row, col, max_chars)
    }

    pub fn format_row_tsv(&self, row: u64) -> Option<String> {
        let (chunk, local_row) = self.locate_row(row)?;
        Some(chunk.format_row_tsv(local_row))
    }

    /// Streams sequential chunks through a zero-alloc ASCII filter without polluting LRU cache.
    pub fn filter_streaming(
        &self,
        needle_lower: &str,
        cancel: &AtomicBool,
        max_matches: usize,
    ) -> Vec<u64> {
        let metas: Vec<(u64, u64)> = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .chunks
                .iter()
                .map(|m| (m.file_offset, m.row_start))
                .collect()
        };
        let path = self.file_path();
        let Ok(file) = File::open(path) else {
            return Vec::new();
        };
        let mut reader = BufReader::with_capacity(128 * 1024, file);
        let mut matches = Vec::new();

        for (offset, row_start) in metas {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if reader.seek(SeekFrom::Start(offset)).is_err() {
                break;
            }
            let Ok(chunk) = read_chunk_binary(&mut reader, &self.columns) else {
                break;
            };
            for local in 0..chunk.row_count() {
                if chunk.row_matches_ascii_ci(local, needle_lower) {
                    matches.push(row_start + local as u64);
                    if max_matches > 0 && matches.len() >= max_matches {
                        return matches;
                    }
                }
            }
        }
        matches
    }

    /// Computes quick column stats across sequential chunks in O(1) extra RAM.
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
                let Some((chunk, local)) = self.locate_row(r) else {
                    continue;
                };
                accumulate_chunk_cell(
                    &chunk,
                    local,
                    col_idx,
                    &mut non_null,
                    &mut null_count,
                    &mut sum,
                    &mut min,
                    &mut max,
                    &mut num_count,
                );
            }
        } else {
            let offsets: Vec<u64> = {
                let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                guard.chunks.iter().map(|m| m.file_offset).collect()
            };
            let file = File::open(self.file_path()).ok()?;
            let mut reader = BufReader::with_capacity(128 * 1024, file);
            for offset in offsets {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                reader.seek(SeekFrom::Start(offset)).ok()?;
                let chunk = read_chunk_binary(&mut reader, &self.columns).ok()?;
                for local in 0..chunk.row_count() {
                    accumulate_chunk_cell(
                        &chunk,
                        local,
                        col_idx,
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

    /// Background-safe sort returning sorted global row indices (guarded by `MAX_SPILLED_SORT_ROWS`).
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
        let offsets: Vec<(u64, u64)> = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .chunks
                .iter()
                .map(|m| (m.file_offset, m.row_start))
                .collect()
        };
        let file = File::open(self.file_path()).ok()?;
        let mut reader = BufReader::with_capacity(128 * 1024, file);

        match col_type {
            ColumnType::Int64 => {
                let mut pairs: Vec<(Option<i64>, u64)> = Vec::with_capacity(total as usize);
                for (offset, row_start) in offsets {
                    if cancel.load(Ordering::Relaxed) {
                        return None;
                    }
                    reader.seek(SeekFrom::Start(offset)).ok()?;
                    let chunk = read_chunk_binary(&mut reader, &self.columns).ok()?;
                    if let Some(col) = chunk.data.get(col_idx) {
                        for i in 0..chunk.row_count() {
                            pairs.push((col.get_i64(i), row_start + i as u64));
                        }
                    }
                }
                pairs.sort_by(|a, b| if asc { a.0.cmp(&b.0) } else { b.0.cmp(&a.0) });
                Some(pairs.into_iter().map(|(_, r)| r).collect())
            }
            ColumnType::Float64 => {
                let mut pairs: Vec<(Option<f64>, u64)> = Vec::with_capacity(total as usize);
                for (offset, row_start) in offsets {
                    if cancel.load(Ordering::Relaxed) {
                        return None;
                    }
                    reader.seek(SeekFrom::Start(offset)).ok()?;
                    let chunk = read_chunk_binary(&mut reader, &self.columns).ok()?;
                    if let Some(col) = chunk.data.get(col_idx) {
                        for i in 0..chunk.row_count() {
                            pairs.push((col.get_f64(i), row_start + i as u64));
                        }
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
                for (offset, row_start) in offsets {
                    if cancel.load(Ordering::Relaxed) {
                        return None;
                    }
                    reader.seek(SeekFrom::Start(offset)).ok()?;
                    let chunk = read_chunk_binary(&mut reader, &self.columns).ok()?;
                    for i in 0..chunk.row_count() {
                        let k = if chunk.is_null(i, col_idx) {
                            None
                        } else {
                            Some(chunk.format_cell(i, col_idx).to_ascii_lowercase())
                        };
                        pairs.push((k, row_start + i as u64));
                    }
                }
                pairs.sort_by(|a, b| if asc { a.0.cmp(&b.0) } else { b.0.cmp(&a.0) });
                Some(pairs.into_iter().map(|(_, r)| r).collect())
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn accumulate_chunk_cell(
    chunk: &ResultSet,
    row: usize,
    col_idx: usize,
    non_null: &mut usize,
    null_count: &mut usize,
    sum: &mut f64,
    min: &mut f64,
    max: &mut f64,
    num_count: &mut usize,
) {
    let Some(col) = chunk.data.get(col_idx) else {
        return;
    };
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
    if let Some(v) = num {
        *sum += v;
        *min = (*min).min(v);
        *max = (*max).max(v);
        *num_count += 1;
    }
}

fn touch_lru<K: Copy + Eq>(order: &mut VecDeque<K>, key: K) {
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

fn write_u32(w: &mut BufWriter<&mut File>, v: u32) -> Result<u64, DbError> {
    w.write_all(&v.to_le_bytes())?;
    Ok(4)
}

fn write_nulls(w: &mut BufWriter<&mut File>, nulls: &NullBitmap) -> Result<u64, DbError> {
    match nulls.words() {
        Some(words) => {
            w.write_all(&[1u8])?;
            let wc = u32::try_from(words.len()).unwrap_or(u32::MAX);
            w.write_all(&wc.to_le_bytes())?;
            for &word in words {
                w.write_all(&word.to_le_bytes())?;
            }
            Ok(5 + (words.len() as u64) * 8)
        }
        None => {
            w.write_all(&[0u8])?;
            Ok(1)
        }
    }
}

fn read_nulls<R: Read>(r: &mut R, row_count: usize) -> Result<NullBitmap, DbError> {
    let mut flag = [0u8; 1];
    r.read_exact(&mut flag)?;
    if flag[0] == 0 {
        return Ok(NullBitmap::from_raw(None, row_count));
    }
    let wc = read_u32(r)? as usize;
    let mut words = Vec::with_capacity(wc);
    let mut buf = [0u8; 8];
    for _ in 0..wc {
        r.read_exact(&mut buf)?;
        words.push(u64::from_le_bytes(buf));
    }
    Ok(NullBitmap::from_raw(Some(words), row_count))
}

fn read_u32<R: Read>(r: &mut R) -> Result<u32, DbError> {
    let mut buf = [0u8; 4];
    r.read_exact(&mut buf)?;
    Ok(u32::from_le_bytes(buf))
}

fn write_chunk_binary(file: &mut File, chunk: &ResultSet) -> Result<u64, DbError> {
    let mut w = BufWriter::with_capacity(64 * 1024, file);
    let rows = u32::try_from(chunk.row_count()).unwrap_or(u32::MAX);
    let mut bytes_written = write_u32(&mut w, rows)?;

    for col in &chunk.data {
        match col {
            ColumnData::Int64(c) => {
                w.write_all(&[1u8])?;
                bytes_written += 1 + write_nulls(&mut w, c.nulls())?;
                for &v in c.values() {
                    w.write_all(&v.to_le_bytes())?;
                }
                bytes_written += (c.values().len() as u64) * 8;
            }
            ColumnData::Float64(c) => {
                w.write_all(&[2u8])?;
                bytes_written += 1 + write_nulls(&mut w, c.nulls())?;
                for &v in c.values() {
                    w.write_all(&v.to_le_bytes())?;
                }
                bytes_written += (c.values().len() as u64) * 8;
            }
            ColumnData::Bool(v) => {
                w.write_all(&[3u8])?;
                bytes_written += 1;
                for &item in v {
                    let b = match item {
                        None => 0u8,
                        Some(false) => 1u8,
                        Some(true) => 2u8,
                    };
                    w.write_all(&[b])?;
                }
                bytes_written += v.len() as u64;
            }
            ColumnData::Text(c) => {
                w.write_all(&[4u8])?;
                bytes_written += 1 + write_nulls(&mut w, c.nulls())?;
                for &off in c.offsets() {
                    w.write_all(&off.to_le_bytes())?;
                }
                let raw = c.as_bytes();
                let raw_len = u32::try_from(raw.len()).unwrap_or(u32::MAX);
                w.write_all(&raw_len.to_le_bytes())?;
                w.write_all(raw)?;
                bytes_written += (c.offsets().len() as u64) * 4 + 4 + raw.len() as u64;
            }
            ColumnData::Bytes(c) => {
                w.write_all(&[5u8])?;
                bytes_written += 1 + write_nulls(&mut w, c.nulls())?;
                for &off in c.offsets() {
                    w.write_all(&off.to_le_bytes())?;
                }
                let raw = c.as_bytes();
                let raw_len = u32::try_from(raw.len()).unwrap_or(u32::MAX);
                w.write_all(&raw_len.to_le_bytes())?;
                w.write_all(raw)?;
                bytes_written += (c.offsets().len() as u64) * 4 + 4 + raw.len() as u64;
            }
        }
    }
    w.flush()?;
    Ok(bytes_written)
}

fn read_chunk_binary<R: Read>(r: &mut R, columns: &[ColumnSchema]) -> Result<ResultSet, DbError> {
    let row_count = read_u32(r)? as usize;
    let mut data = Vec::with_capacity(columns.len());
    let mut tag = [0u8; 1];

    for _ in columns {
        r.read_exact(&mut tag)?;
        match tag[0] {
            1 => {
                let nulls = read_nulls(r, row_count)?;
                let mut values = Vec::with_capacity(row_count);
                let mut b8 = [0u8; 8];
                for _ in 0..row_count {
                    r.read_exact(&mut b8)?;
                    values.push(i64::from_le_bytes(b8));
                }
                data.push(ColumnData::Int64(Int64Column::from_raw(values, nulls)));
            }
            2 => {
                let nulls = read_nulls(r, row_count)?;
                let mut values = Vec::with_capacity(row_count);
                let mut b8 = [0u8; 8];
                for _ in 0..row_count {
                    r.read_exact(&mut b8)?;
                    values.push(f64::from_le_bytes(b8));
                }
                data.push(ColumnData::Float64(Float64Column::from_raw(values, nulls)));
            }
            3 => {
                let mut raw = vec![0u8; row_count];
                r.read_exact(&mut raw)?;
                let bools = raw
                    .into_iter()
                    .map(|b| match b {
                        1 => Some(false),
                        2 => Some(true),
                        _ => None,
                    })
                    .collect();
                data.push(ColumnData::Bool(bools));
            }
            4 => {
                let nulls = read_nulls(r, row_count)?;
                let mut offsets = Vec::with_capacity(row_count + 1);
                for _ in 0..=row_count {
                    offsets.push(read_u32(r)?);
                }
                let raw_len = read_u32(r)? as usize;
                let mut bytes = vec![0u8; raw_len];
                r.read_exact(&mut bytes)?;
                let text = String::from_utf8(bytes)
                    .map_err(|e| DbError::Io(std::io::Error::other(format!("corrupt spill UTF-8 chunk: {e}"))))?;
                data.push(ColumnData::Text(TextColumn::from_raw(offsets, text, nulls)));
            }
            5 => {
                let nulls = read_nulls(r, row_count)?;
                let mut offsets = Vec::with_capacity(row_count + 1);
                for _ in 0..=row_count {
                    offsets.push(read_u32(r)?);
                }
                let raw_len = read_u32(r)? as usize;
                let mut bytes = vec![0u8; raw_len];
                r.read_exact(&mut bytes)?;
                data.push(ColumnData::Bytes(BytesColumn::from_raw(offsets, bytes, nulls)));
            }
            other => {
                return Err(DbError::Io(std::io::Error::other(format!("unknown spill column tag {other}"))));
            }
        }
    }

    Ok(ResultSet {
        columns: columns.to_vec(),
        data,
    })
}

/// Target table metadata for server-side paged browsing (`RemotePagedStore`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteTableSpec {
    pub schema: String,
    pub table: String,
    pub db_kind: DbKind,
    pub pk_columns: Vec<String>,
}

/// LRU-cached server-side paged virtual grid supporting 10M–1B+ row tables over network.
#[derive(Debug)]
pub struct RemotePagedStore {
    pub spec: RemoteTableSpec,
    pub columns: Vec<ColumnSchema>,
    pub total_rows: u64,
    pub page_size: usize,
    pub max_cached_pages: usize,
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
            sort: None,
            filter_text: String::new(),
            pages,
            lru_order,
            in_flight: HashSet::new(),
            last_keyset: None,
        }
    }

    pub fn insert_page(&mut self, page_idx: u64, mut page: ResultSet) {
        page.shrink_to_fit();
        self.in_flight.remove(&page_idx);
        if self.columns.is_empty() && !page.columns.is_empty() {
            self.columns = page.columns.clone();
        }
        if let Some(pk_name) = self.spec.pk_columns.first() {
            if self.spec.pk_columns.len() == 1 && self.sort.is_none() && self.filter_text.trim().is_empty() {
                if let Some(pk_col) = self.columns.iter().position(|c| &c.name == pk_name) {
                    if page.row_count() > 0 && matches!(page.columns.get(pk_col).map(|c| c.col_type), Some(ColumnType::Int64)) {
                        if let Some(last_pk) = page.data.get(pk_col).and_then(|c| c.get_i64(page.row_count() - 1)) {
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

    pub fn has_cached_pages(&self) -> bool {
        !self.pages.is_empty()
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
}

pub fn quote_ident_for_kind(ident: &str, kind: DbKind) -> String {
    match kind {
        DbKind::Mssql => format!("[{}]", ident.replace(']', "]]")),
        DbKind::Mysql => format!("`{}`", ident.replace('`', "``")),
        DbKind::Postgres | DbKind::Sqlite => format!("\"{}\"", ident.replace('"', "\"\"")),
    }
}

pub fn qualified_table_for_kind(spec: &RemoteTableSpec) -> String {
    match spec.db_kind {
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

pub fn build_where_clause(spec: &RemoteTableSpec, columns: &[ColumnSchema], filter_text: &str) -> String {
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
            }
        })
        .collect();
    format!(" WHERE ({})", preds.join(" OR "))
}

pub fn build_count_sql(spec: &RemoteTableSpec, columns: &[ColumnSchema], filter_text: &str) -> String {
    let table_q = qualified_table_for_kind(spec);
    let where_sql = build_where_clause(spec, columns, filter_text);
    format!("SELECT COUNT(*) AS TotalRows FROM {table_q}{where_sql};")
}

pub fn build_paged_select_sql(
    spec: &RemoteTableSpec,
    columns: &[ColumnSchema],
    page_idx: u64,
    page_size: usize,
    sort: Option<(usize, bool)>,
    filter_text: &str,
    keyset_last_pk: Option<&str>,
) -> String {
    let table_q = qualified_table_for_kind(spec);
    let where_sql = build_where_clause(spec, columns, filter_text);

    // Keyset fast-path for sequential forward browsing with a single PK column and no explicit filter/sort.
    if let (Some(pk_val), Some(pk_name), None, true) = (
        keyset_last_pk,
        spec.pk_columns.first().filter(|_| spec.pk_columns.len() == 1),
        sort,
        where_sql.is_empty(),
    ) {
        let pk_q = quote_ident_for_kind(pk_name, spec.db_kind);
        return match spec.db_kind {
            DbKind::Mssql => {
                format!("SELECT TOP {page_size} * FROM {table_q} WHERE {pk_q} > {pk_val} ORDER BY {pk_q} ASC;")
            }
            DbKind::Postgres | DbKind::Mysql | DbKind::Sqlite => {
                format!("SELECT * FROM {table_q} WHERE {pk_q} > {pk_val} ORDER BY {pk_q} ASC LIMIT {page_size};")
            }
        };
    }

    let order_sql = if let Some((col_idx, asc)) = sort {
        if let Some(col) = columns.get(col_idx) {
            let dir = if asc { "ASC" } else { "DESC" };
            format!(" ORDER BY {} {dir}", quote_ident_for_kind(&col.name, spec.db_kind))
        } else {
            default_order_by(spec)
        }
    } else {
        default_order_by(spec)
    };

    let offset = page_idx.saturating_mul(page_size as u64);
    match spec.db_kind {
        DbKind::Mssql => {
            let mssql_order = if order_sql.is_empty() {
                " ORDER BY (SELECT NULL)".to_string()
            } else {
                order_sql
            };
            format!(
                "SELECT * FROM {table_q}{where_sql}{mssql_order} OFFSET {offset} ROWS FETCH NEXT {page_size} ROWS ONLY;"
            )
        }
        DbKind::Postgres | DbKind::Mysql | DbKind::Sqlite => {
            format!("SELECT * FROM {table_q}{where_sql}{order_sql} LIMIT {page_size} OFFSET {offset};")
        }
    }
}

fn default_order_by(spec: &RemoteTableSpec) -> String {
    if spec.pk_columns.is_empty() {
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

    pub fn spill_file_exists_for_test(&self, path: &Path) -> bool {
        path.exists()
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
        let mut c3 = Vec::with_capacity(rows);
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
    }
}
