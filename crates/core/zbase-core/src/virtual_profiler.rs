use crate::profiler::{
    compute_numeric_stats_and_bins, extract_numeric_col, profile_column, ColumnProfile, NumericStats,
};
use crate::value::{format_single_line_str, ColumnData};
use crate::virtual_store::VirtualGridSource;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

const MAX_DISTINCT_CAP: usize = 20_000;
const RESERVOIR_CAP: usize = 16_384;

pub fn profile_virtual_column(
    vs: &VirtualGridSource,
    col_idx: usize,
    row_indices: Option<&[u64]>,
    cancel: &AtomicBool,
) -> Option<ColumnProfile> {
    if let VirtualGridSource::InMemory(rs) = vs {
        let u32_idx = row_indices.map(|slice| {
            slice
                .iter()
                .filter_map(|&r| u32::try_from(r).ok())
                .collect::<Vec<_>>()
        });
        return profile_column(rs, col_idx, u32_idx.as_deref());
    }

    let cols = vs.columns();
    let schema = cols.get(col_idx)?.clone();
    let mut acc = ColProfileAcc::new();

    match vs {
        VirtualGridSource::InMemory(_) => unreachable!(),
        VirtualGridSource::Spilled(store) => {
            if let Some(indices) = row_indices {
                for &r in indices {
                    if cancel.load(Ordering::Relaxed) {
                        return None;
                    }
                    acc.total_rows += 1;
                    if let Some((col, local)) = store.locate_col_cell(r, col_idx) {
                        acc.push_cell(&col, local);
                    }
                }
            } else {
                store
                    .visit_column_blocks(col_idx, cancel, &mut |_start, col| {
                        let len = col.len();
                        for local in 0..len {
                            if cancel.load(Ordering::Relaxed) {
                                return Ok(false);
                            }
                            acc.total_rows += 1;
                            acc.push_cell(col, local);
                        }
                        Ok(true)
                    })
                    .ok()?;
            }
        }
        VirtualGridSource::RemotePaged(store) => {
            let pages = {
                let guard = store.lock().unwrap_or_else(|e| e.into_inner());
                guard.cached_page_snapshot()
            };
            for (_idx, page) in pages {
                if let Some(col) = page.data.get(col_idx) {
                    for local in 0..page.row_count() {
                        if cancel.load(Ordering::Relaxed) {
                            return None;
                        }
                        acc.total_rows += 1;
                        acc.push_cell(col, local);
                    }
                }
            }
        }
    }

    Some(acc.finish(schema.name, schema.col_type))
}

struct ColProfileAcc {
    total_rows: usize,
    non_null_count: usize,
    freq: HashMap<String, usize>,
    distinct_capped: bool,
    min: f64,
    max: f64,
    sum: f64,
    num_count: usize,
    sample: Vec<f64>,
    rng_state: u64,
}

impl ColProfileAcc {
    fn new() -> Self {
        Self {
            total_rows: 0,
            non_null_count: 0,
            freq: HashMap::new(),
            distinct_capped: false,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
            sum: 0.0,
            num_count: 0,
            sample: Vec::new(),
            rng_state: 0x9E37_79B9_7F4A_7C15,
        }
    }

    fn next_rand_usize(&mut self, upper: usize) -> usize {
        self.rng_state ^= self.rng_state >> 12;
        self.rng_state ^= self.rng_state << 25;
        self.rng_state ^= self.rng_state >> 27;
        let z = self.rng_state.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (z as usize) % upper.max(1)
    }

    fn push_cell(&mut self, col: &ColumnData, local: usize) {
        if col.is_null(local) {
            return;
        }
        self.non_null_count += 1;
        let raw = col.format_cell(local);
        let key = format_single_line_str(raw.as_ref(), 120);
        if let Some(cnt) = self.freq.get_mut(&key) {
            *cnt += 1;
        } else if self.freq.len() < MAX_DISTINCT_CAP {
            self.freq.insert(key, 1);
        } else {
            self.distinct_capped = true;
        }

        if let Some(v) = extract_numeric_col(col, local) {
            self.min = self.min.min(v);
            self.max = self.max.max(v);
            self.sum += v;
            self.num_count += 1;
            if self.sample.len() < RESERVOIR_CAP {
                self.sample.push(v);
            } else {
                let slot = self.next_rand_usize(self.num_count);
                if slot < RESERVOIR_CAP {
                    self.sample[slot] = v;
                }
            }
        }
    }

    fn finish(mut self, col_name: String, col_type: crate::value::ColumnType) -> ColumnProfile {
        let null_pct = if self.total_rows == 0 {
            0.0
        } else {
            ((self.total_rows - self.non_null_count) as f64 / self.total_rows as f64) * 100.0
        };
        let (numeric, mut histogram_bins) =
            if self.num_count > 0 && self.num_count == self.non_null_count {
                let (sample_stats, bins) = compute_numeric_stats_and_bins(&mut self.sample);
                let exact = sample_stats.map(|st| NumericStats {
                    min: self.min,
                    max: self.max,
                    sum: self.sum,
                    avg: self.sum / self.num_count as f64,
                    p50: st.p50,
                    p95: st.p95,
                });
                (exact, bins)
            } else {
                (None, Vec::new())
            };
        if self.num_count > self.sample.len() && !self.sample.is_empty() {
            let scale = self.num_count as f64 / self.sample.len() as f64;
            for (_, cnt) in &mut histogram_bins {
                *cnt = ((*cnt as f64) * scale).round() as usize;
            }
        }
        let distinct_count = self.freq.len();
        let mut top_values: Vec<(String, usize)> = self.freq.into_iter().collect();
        top_values.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        top_values.truncate(6);

        ColumnProfile {
            col_name,
            col_type,
            total_rows: self.total_rows,
            non_null_count: self.non_null_count,
            null_pct,
            distinct_count,
            numeric,
            histogram_bins,
            top_values,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{ColumnSchema, ColumnType, ResultSet};
    use crate::virtual_store::SpilledColumnStore;
    use std::sync::Arc;

    #[test]
    fn virtual_profiler_matches_numeric_and_categorical_stats_across_chunks() {
        let cols = vec![
            ColumnSchema { name: "amt".into(), col_type: ColumnType::Float64 },
            ColumnSchema { name: "grp".into(), col_type: ColumnType::Text },
        ];
        let store = Arc::new(SpilledColumnStore::create(cols.clone(), 2).expect("spill"));
        store
            .append_chunk(ResultSet {
                columns: cols.clone(),
                data: vec![
                    ColumnData::from_f64(vec![Some(10.0), Some(20.0), None]),
                    ColumnData::from_text(vec![Some("A".into()), Some("A".into()), Some("B".into())]),
                ],
            })
            .expect("c1");
        store
            .append_chunk(ResultSet {
                columns: cols,
                data: vec![
                    ColumnData::from_f64(vec![Some(30.0), Some(100.0)]),
                    ColumnData::from_text(vec![None, Some("A".into())]),
                ],
            })
            .expect("c2");
        let vs = VirtualGridSource::Spilled(store);
        let cancel = AtomicBool::new(false);

        let p_amt = profile_virtual_column(&vs, 0, None, &cancel).expect("amt");
        assert_eq!(p_amt.total_rows, 5);
        assert_eq!(p_amt.non_null_count, 4);
        let num = p_amt.numeric.expect("num");
        assert_eq!(num.min, 10.0);
        assert_eq!(num.max, 100.0);
        assert_eq!(num.sum, 160.0);
        assert_eq!(num.avg, 40.0);

        let p_grp = profile_virtual_column(&vs, 1, Some(&[0, 1, 2, 4]), &cancel).expect("grp");
        assert_eq!(p_grp.total_rows, 4);
        assert_eq!(p_grp.distinct_count, 2);
        assert_eq!(p_grp.top_values[0], ("A".into(), 3));
    }
}
