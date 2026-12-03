use crate::value::{ColumnData, ColumnType, ResultSet};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub struct NumericStats {
    pub min: f64,
    pub max: f64,
    pub sum: f64,
    pub avg: f64,
    pub p50: f64,
    pub p95: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColumnProfile {
    pub col_name: String,
    pub col_type: ColumnType,
    pub total_rows: usize,
    pub non_null_count: usize,
    pub null_pct: f64,
    pub distinct_count: usize,
    pub numeric: Option<NumericStats>,
    pub histogram_bins: Vec<(String, usize)>,
    pub top_values: Vec<(String, usize)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GridQuickStats {
    pub count: usize,
    pub null_count: usize,
    pub sum: Option<f64>,
    pub avg: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

pub fn compute_quick_column_stats(
    rs: &ResultSet,
    col_idx: usize,
    row_indices: Option<&[u32]>,
) -> Option<GridQuickStats> {
    let col = rs.data.get(col_idx)?;
    let row_count = rs.row_count();
    let mut non_null = 0usize;
    let mut null_count = 0usize;
    let mut sum = 0.0f64;
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut num_count = 0usize;

    let mut visit = |r: usize| {
        if r >= row_count {
            return;
        }
        if col.is_null(r) {
            null_count += 1;
            return;
        }
        non_null += 1;
        if let Some(v) = extract_numeric_col(col, r) {
            sum += v;
            min = min.min(v);
            max = max.max(v);
            num_count += 1;
        }
    };

    if let Some(indices) = row_indices {
        for &raw in indices {
            visit(raw as usize);
        }
    } else {
        for r in 0..row_count {
            visit(r);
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

pub fn profile_column(
    rs: &ResultSet,
    col_idx: usize,
    row_indices: Option<&[u32]>,
) -> Option<ColumnProfile> {
    let schema = rs.columns.get(col_idx)?;
    let col = rs.data.get(col_idx)?;
    let row_count = rs.row_count();
    let total_rows = row_indices.map_or(row_count, |s| s.len());
    let mut non_null_count = 0usize;
    let mut distinct = HashSet::new();
    let mut freq: HashMap<String, usize> = HashMap::new();
    let mut nums = Vec::new();

    let mut visit = |r: usize| {
        if r >= row_count || col.is_null(r) {
            return;
        }
        non_null_count += 1;
        let text = rs.format_cell_single_line(r, col_idx, 120);
        distinct.insert(text.clone());
        *freq.entry(text).or_insert(0) += 1;
        if let Some(v) = extract_numeric_col(col, r) {
            nums.push(v);
        }
    };

    if let Some(indices) = row_indices {
        for &raw in indices {
            visit(raw as usize);
        }
    } else {
        for r in 0..row_count {
            visit(r);
        }
    }

    let null_pct = if total_rows == 0 {
        0.0
    } else {
        ((total_rows - non_null_count) as f64 / total_rows as f64) * 100.0
    };

    let (numeric, histogram_bins) = if !nums.is_empty() && nums.len() == non_null_count {
        compute_numeric_stats_and_bins(&mut nums)
    } else {
        (None, Vec::new())
    };

    let mut top_values: Vec<(String, usize)> = freq.into_iter().collect();
    top_values.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_values.truncate(6);

    Some(ColumnProfile {
        col_name: schema.name.clone(),
        col_type: schema.col_type,
        total_rows,
        non_null_count,
        null_pct,
        distinct_count: distinct.len(),
        numeric,
        histogram_bins,
        top_values,
    })
}

#[inline]
pub(crate) fn extract_numeric_col(col: &ColumnData, row: usize) -> Option<f64> {
    match col {
        ColumnData::Int64(v) => v.get(row).map(|n| n as f64),
        ColumnData::Float64(v) => v.get(row).filter(|f| f.is_finite()),
        ColumnData::Text(v) => v
            .get(row)
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|f| f.is_finite()),
        _ => None,
    }
}

pub(crate) fn compute_numeric_stats_and_bins(nums: &mut [f64]) -> (Option<NumericStats>, Vec<(String, usize)>) {
    nums.sort_by(f64::total_cmp);
    let len = nums.len();
    let min = nums[0];
    let max = nums[len - 1];
    let sum: f64 = nums.iter().sum();
    let avg = sum / len as f64;
    let p50 = percentile_sorted(nums, 0.50);
    let p95 = percentile_sorted(nums, 0.95);

    let bin_count = 8usize.min(len.max(1));
    let span = (max - min).abs();
    let mut bins = Vec::with_capacity(bin_count);
    if span < 1e-9 {
        bins.push((format!("{min:.2}"), len));
    } else {
        let mut counts = vec![0usize; bin_count];
        for &v in nums.iter() {
            let ratio = ((v - min) / span).clamp(0.0, 0.999_999);
            let b = ((ratio * bin_count as f64) as usize).min(bin_count - 1);
            counts[b] += 1;
        }
        let step = span / bin_count as f64;
        for (i, c) in counts.into_iter().enumerate() {
            let lo = min + i as f64 * step;
            let hi = lo + step;
            bins.push((format!("{lo:.0}..{hi:.0}"), c));
        }
    }

    (
        Some(NumericStats {
            min,
            max,
            sum,
            avg,
            p50,
            p95,
        }),
        bins,
    )
}

fn percentile_sorted(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = (((sorted.len() - 1) as f64) * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::ColumnSchema;

    #[test]
    fn profiles_numeric_and_categorical_columns_with_quick_stats() {
        let rs = ResultSet {
            columns: vec![
                ColumnSchema { name: "Amount".into(), col_type: ColumnType::Float64 },
                ColumnSchema { name: "Branch".into(), col_type: ColumnType::Text },
            ],
            data: vec![
                ColumnData::from_f64(vec![Some(10.0), Some(20.0), Some(30.0), Some(100.0), None]),
                ColumnData::from_text(vec![
                    Some("HCM".into()),
                    Some("HCM".into()),
                    Some("HN".into()),
                    None,
                    Some("DN".into()),
                ]),
            ],
        };

        let amt = profile_column(&rs, 0, None).expect("amount profile");
        assert_eq!(amt.total_rows, 5);
        assert_eq!(amt.non_null_count, 4);
        assert!((amt.null_pct - 20.0).abs() < 0.01);
        let num = amt.numeric.expect("numeric stats");
        assert_eq!(num.min, 10.0);
        assert_eq!(num.max, 100.0);
        assert_eq!(num.sum, 160.0);
        assert_eq!(num.avg, 40.0);
        assert!(!amt.histogram_bins.is_empty());

        let branch = profile_column(&rs, 1, None).expect("branch profile");
        assert_eq!(branch.distinct_count, 3);
        assert_eq!(branch.top_values[0], ("HCM".into(), 2));

        let quick = compute_quick_column_stats(&rs, 0, Some(&[0, 2])).expect("quick");
        assert_eq!(quick.count, 2);
        assert_eq!(quick.sum, Some(40.0));
        assert_eq!(quick.avg, Some(20.0));
    }
}
