use crate::value::ResultSet;
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffRowKind {
    Unchanged,
    Added,
    Removed,
    Modified,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffRowEntry {
    pub kind: DiffRowKind,
    pub row_key: String,
    /// `(display_val, baseline_val_if_changed, is_changed)`
    pub cells: Vec<(String, Option<String>, bool)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResultDiffReport {
    pub columns: Vec<String>,
    pub rows: Vec<DiffRowEntry>,
    pub added: usize,
    pub removed: usize,
    pub modified: usize,
    pub unchanged: usize,
}

/// Compares `baseline` vs `current` result sets, aligning by unique first-column keys or row order.
pub fn diff_result_sets(baseline: &ResultSet, current: &ResultSet) -> ResultDiffReport {
    let col_count = baseline.column_count().max(current.column_count());
    let mut columns = Vec::with_capacity(col_count);
    for c in 0..col_count {
        let name = current
            .columns
            .get(c)
            .or_else(|| baseline.columns.get(c))
            .map(|s| s.name.clone())
            .unwrap_or_else(|| format!("col_{c}"));
        columns.push(name);
    }

    let use_pk_col0 = col_count > 0 && has_unique_col0(baseline) && has_unique_col0(current);
    let base_map = index_rows(baseline, use_pk_col0);
    let curr_map = index_rows(current, use_pk_col0);

    let mut rows = Vec::new();
    let mut added = 0usize;
    let mut removed = 0usize;
    let mut modified = 0usize;
    let mut unchanged = 0usize;

    for (key, &curr_r) in &curr_map {
        match base_map.get(key) {
            None => {
                added += 1;
                let cells = (0..col_count)
                    .map(|c| (fmt_cell(current, curr_r, c), None, true))
                    .collect();
                rows.push(DiffRowEntry {
                    kind: DiffRowKind::Added,
                    row_key: key.clone(),
                    cells,
                });
            }
            Some(&base_r) => {
                let mut any_diff = false;
                let mut cells = Vec::with_capacity(col_count);
                for c in 0..col_count {
                    let cur_s = fmt_cell(current, curr_r, c);
                    let base_s = fmt_cell(baseline, base_r, c);
                    if cur_s != base_s {
                        any_diff = true;
                        cells.push((cur_s, Some(base_s), true));
                    } else {
                        cells.push((cur_s, None, false));
                    }
                }
                if any_diff {
                    modified += 1;
                } else {
                    unchanged += 1;
                }
                rows.push(DiffRowEntry {
                    kind: if any_diff {
                        DiffRowKind::Modified
                    } else {
                        DiffRowKind::Unchanged
                    },
                    row_key: key.clone(),
                    cells,
                });
            }
        }
    }

    for (key, &base_r) in &base_map {
        if !curr_map.contains_key(key) {
            removed += 1;
            let cells = (0..col_count)
                .map(|c| (fmt_cell(baseline, base_r, c), None, true))
                .collect();
            rows.push(DiffRowEntry {
                kind: DiffRowKind::Removed,
                row_key: key.clone(),
                cells,
            });
        }
    }

    ResultDiffReport {
        columns,
        rows,
        added,
        removed,
        modified,
        unchanged,
    }
}

fn has_unique_col0(rs: &ResultSet) -> bool {
    if rs.row_count() == 0 || rs.column_count() == 0 {
        return false;
    }
    let mut seen = HashSet::with_capacity(rs.row_count());
    for r in 0..rs.row_count() {
        if rs.is_null(r, 0) {
            return false;
        }
        if !seen.insert(rs.format_cell_single_line(r, 0, 120)) {
            return false;
        }
    }
    true
}

fn index_rows(rs: &ResultSet, use_col0: bool) -> BTreeMap<String, usize> {
    let mut map = BTreeMap::new();
    for r in 0..rs.row_count() {
        let key = if use_col0 {
            rs.format_cell_single_line(r, 0, 120)
        } else {
            format!("#{r:06}")
        };
        map.insert(key, r);
    }
    map
}

fn fmt_cell(rs: &ResultSet, r: usize, c: usize) -> String {
    if c >= rs.column_count() || r >= rs.row_count() {
        String::new()
    } else if rs.is_null(r, c) {
        "NULL".into()
    } else {
        rs.format_cell_single_line(r, c, 120)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{ColumnData, ColumnSchema, ColumnType};

    #[test]
    fn diffs_added_removed_modified_and_unchanged_rows_by_key() {
        let cols = vec![
            ColumnSchema { name: "Id".into(), col_type: ColumnType::Int64 },
            ColumnSchema { name: "Amt".into(), col_type: ColumnType::Float64 },
        ];
        let base = ResultSet {
            columns: cols.clone(),
            data: vec![
                ColumnData::from_i64(vec![Some(1), Some(2), Some(3)]),
                ColumnData::from_f64(vec![Some(100.0), Some(200.0), Some(300.0)]),
            ],
        };
        let curr = ResultSet {
            columns: cols,
            data: vec![
                ColumnData::from_i64(vec![Some(1), Some(2), Some(4)]),
                ColumnData::from_f64(vec![Some(100.0), Some(250.0), Some(400.0)]),
            ],
        };

        let report = diff_result_sets(&base, &curr);
        assert_eq!(report.unchanged, 1);
        assert_eq!(report.modified, 1);
        assert_eq!(report.added, 1);
        assert_eq!(report.removed, 1);
        let mod_row = report
            .rows
            .iter()
            .find(|r| r.kind == DiffRowKind::Modified)
            .expect("modified row");
        assert_eq!(mod_row.cells[1].1.as_deref(), Some("200.0000"));
        assert!(mod_row.cells[1].2);
    }
}
