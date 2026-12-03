use crate::column::{BytesColumn, Float64Column, Int64Column, TextColumn};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::io::Write as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColumnType {
    Int64,
    Float64,
    Text,
    Bool,
    Bytes,
    Null,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnSchema {
    pub name: String,
    pub col_type: ColumnType,
}

/// Typed compact columnar storage avoiding per-cell heap allocations for large result sets.
#[derive(Debug, Clone, PartialEq)]
pub enum ColumnData {
    Int64(Int64Column),
    Float64(Float64Column),
    Text(TextColumn),
    Bool(Vec<Option<bool>>),
    Bytes(BytesColumn),
}

impl ColumnData {
    pub fn empty_for_type(col_type: ColumnType) -> Self {
        match col_type {
            ColumnType::Int64 => Self::Int64(Int64Column::new()),
            ColumnType::Float64 => Self::Float64(Float64Column::new()),
            ColumnType::Bool => Self::Bool(Vec::new()),
            ColumnType::Bytes => Self::Bytes(BytesColumn::new()),
            ColumnType::Text | ColumnType::Null => Self::Text(TextColumn::new()),
        }
    }

    pub fn from_i64(values: Vec<Option<i64>>) -> Self {
        Self::Int64(Int64Column::from(values))
    }

    pub fn from_f64(values: Vec<Option<f64>>) -> Self {
        Self::Float64(Float64Column::from(values))
    }

    pub fn from_text(values: Vec<Option<String>>) -> Self {
        Self::Text(TextColumn::from(values))
    }

    pub fn from_bool(values: Vec<Option<bool>>) -> Self {
        Self::Bool(values)
    }

    pub fn from_bytes(values: Vec<Option<Vec<u8>>>) -> Self {
        Self::Bytes(BytesColumn::from(values))
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Int64(v) => v.len(),
            Self::Float64(v) => v.len(),
            Self::Text(v) => v.len(),
            Self::Bool(v) => v.len(),
            Self::Bytes(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub fn is_null(&self, row: usize) -> bool {
        match self {
            Self::Int64(v) => v.is_null(row),
            Self::Float64(v) => v.is_null(row),
            Self::Text(v) => v.is_null(row),
            Self::Bool(v) => v.get(row).is_none_or(Option::is_none),
            Self::Bytes(v) => v.is_null(row),
        }
    }

    #[inline]
    pub fn get_i64(&self, row: usize) -> Option<i64> {
        match self {
            Self::Int64(v) => v.get(row),
            _ => None,
        }
    }

    #[inline]
    pub fn get_f64(&self, row: usize) -> Option<f64> {
        match self {
            Self::Float64(v) => v.get(row),
            _ => None,
        }
    }

    #[inline]
    pub fn get_bool(&self, row: usize) -> Option<bool> {
        match self {
            Self::Bool(v) => v.get(row).copied().flatten(),
            _ => None,
        }
    }

    #[inline]
    pub fn get_str(&self, row: usize) -> Option<&str> {
        match self {
            Self::Text(v) => v.get(row),
            _ => None,
        }
    }

    #[inline]
    pub fn get_bytes(&self, row: usize) -> Option<&[u8]> {
        match self {
            Self::Bytes(v) => v.get(row),
            _ => None,
        }
    }

    pub fn shrink_to_fit(&mut self) {
        match self {
            Self::Int64(v) => v.shrink_to_fit(),
            Self::Float64(v) => v.shrink_to_fit(),
            Self::Text(v) => v.shrink_to_fit(),
            Self::Bool(v) => v.shrink_to_fit(),
            Self::Bytes(v) => v.shrink_to_fit(),
        }
    }

    pub fn heap_bytes(&self) -> usize {
        match self {
            Self::Int64(v) => v.heap_bytes(),
            Self::Float64(v) => v.heap_bytes(),
            Self::Text(v) => v.heap_bytes(),
            Self::Bool(v) => v.capacity() * std::mem::size_of::<Option<bool>>(),
            Self::Bytes(v) => v.heap_bytes(),
        }
    }

    pub fn format_cell(&self, row: usize) -> Cow<'_, str> {
        match self {
            Self::Int64(v) => match v.get(row) {
                Some(n) => Cow::Owned(n.to_string()),
                None => Cow::Borrowed("NULL"),
            },
            Self::Float64(v) => match v.get(row) {
                Some(f) => Cow::Owned(format!("{f:.4}")),
                None => Cow::Borrowed("NULL"),
            },
            Self::Text(v) => match v.get(row) {
                Some(s) => Cow::Borrowed(s),
                None => Cow::Borrowed("NULL"),
            },
            Self::Bool(v) => match v.get(row) {
                Some(Some(true)) => Cow::Borrowed("true"),
                Some(Some(false)) => Cow::Borrowed("false"),
                _ => Cow::Borrowed("NULL"),
            },
            Self::Bytes(v) => match v.get(row) {
                Some(b) => Cow::Owned(format!("<{} bytes>", b.len())),
                None => Cow::Borrowed("NULL"),
            },
        }
    }

    /// Zero-allocation case-insensitive ASCII substring check matching single-line grid display.
    pub fn cell_matches_ascii_ci(&self, row: usize, needle_lower: &str) -> bool {
        if needle_lower.is_empty() {
            return true;
        }
        match self {
            Self::Int64(v) => match v.get(row) {
                Some(n) => {
                    let mut buf = [0u8; 32];
                    let mut cur = &mut buf[..];
                    if write!(cur, "{n}").is_ok() {
                        let written = 32 - cur.len();
                        let s = std::str::from_utf8(&buf[..written]).unwrap_or("");
                        contains_ascii_ci(s, needle_lower)
                    } else {
                        false
                    }
                }
                None => contains_ascii_ci("null", needle_lower),
            },
            Self::Float64(v) => match v.get(row) {
                Some(f) => {
                    let mut buf = [0u8; 64];
                    let mut cur = &mut buf[..];
                    if write!(cur, "{f:.4}").is_ok() {
                        let written = 64 - cur.len();
                        let s = std::str::from_utf8(&buf[..written]).unwrap_or("");
                        contains_ascii_ci(s, needle_lower)
                    } else {
                        false
                    }
                }
                None => contains_ascii_ci("null", needle_lower),
            },
            Self::Bool(v) => match v.get(row).copied().flatten() {
                Some(true) => contains_ascii_ci("true", needle_lower),
                Some(false) => contains_ascii_ci("false", needle_lower),
                None => contains_ascii_ci("null", needle_lower),
            },
            Self::Text(v) => match v.get(row) {
                Some(s) => contains_ascii_ci_single_line(s, needle_lower),
                None => contains_ascii_ci("null", needle_lower),
            },
            Self::Bytes(v) => match v.get(row) {
                Some(b) => {
                    let mut buf = [0u8; 40];
                    let mut cur = &mut buf[..];
                    if write!(cur, "<{} bytes>", b.len()).is_ok() {
                        let written = 40 - cur.len();
                        let s = std::str::from_utf8(&buf[..written]).unwrap_or("");
                        contains_ascii_ci(s, needle_lower)
                    } else {
                        false
                    }
                }
                None => contains_ascii_ci("null", needle_lower),
            },
        }
    }
}

/// ASCII case-insensitive substring check (`needle_lower` must already be ASCII-lowercased).
#[inline]
pub fn contains_ascii_ci(haystack: &str, needle_lower: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle_lower.as_bytes();
    if n.is_empty() {
        return true;
    }
    if n.len() > h.len() {
        return false;
    }
    h.windows(n.len())
        .any(|w| w.iter().zip(n).all(|(a, b)| a.to_ascii_lowercase() == *b))
}

#[inline]
fn contains_ascii_ci_single_line(haystack: &str, needle_lower: &str) -> bool {
    if !haystack.bytes().any(|b| matches!(b, b'\r' | b'\n' | b'\t')) {
        return contains_ascii_ci(haystack, needle_lower);
    }
    let normalized: String = haystack
        .chars()
        .map(|ch| match ch {
            '\r' | '\n' | '\t' => ' ',
            other => other,
        })
        .collect();
    contains_ascii_ci(&normalized, needle_lower)
}

/// Columnar query result set supporting O(1) virtualized cell access.
#[derive(Debug, Clone, Default)]
pub struct ResultSet {
    pub columns: Vec<ColumnSchema>,
    pub data: Vec<ColumnData>,
}

impl ResultSet {
    pub fn column_count(&self) -> usize {
        self.columns.len()
    }

    pub fn row_count(&self) -> usize {
        self.data.first().map(ColumnData::len).unwrap_or(0)
    }

    pub fn format_cell(&self, row: usize, col: usize) -> Cow<'_, str> {
        self.data
            .get(col)
            .map(|c| c.format_cell(row))
            .unwrap_or(Cow::Borrowed(""))
    }

    pub fn is_null(&self, row: usize, col: usize) -> bool {
        self.data.get(col).is_none_or(|c| c.is_null(row))
    }

    pub fn format_cell_single_line(&self, row: usize, col: usize, max_chars: usize) -> String {
        let raw = self.format_cell(row, col);
        let cap = max_chars.max(4);
        let mut out = String::with_capacity(raw.len().min(cap * 4));
        let mut count = 0usize;
        let mut prev_space = false;
        let mut truncated = false;

        for ch in raw.chars() {
            let mapped = match ch {
                '\r' | '\n' | '\t' => ' ',
                other => other,
            };
            if mapped == ' ' && prev_space {
                continue;
            }
            if count >= cap {
                truncated = true;
                break;
            }
            out.push(mapped);
            count += 1;
            prev_space = mapped == ' ';
        }
        if truncated {
            let keep = cap.saturating_sub(3);
            let mut trimmed: String = out.chars().take(keep).collect();
            trimmed.push_str("...");
            trimmed
        } else {
            out
        }
    }

    pub fn format_headers_tsv(&self) -> String {
        self.columns
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>()
            .join("\t")
    }

    pub fn format_row_tsv_with_headers(&self, row_idx: usize) -> String {
        format!(
            "{}\n{}",
            self.format_headers_tsv(),
            self.format_row_tsv(row_idx)
        )
    }

    pub fn shrink_to_fit(&mut self) {
        for col in &mut self.data {
            col.shrink_to_fit();
        }
    }

    pub fn estimated_heap_bytes(&self) -> usize {
        self.data.iter().map(ColumnData::heap_bytes).sum::<usize>()
            + self.columns.capacity() * std::mem::size_of::<ColumnSchema>()
            + self.columns.iter().map(|c| c.name.capacity()).sum::<usize>()
    }

    #[inline]
    pub fn row_matches_ascii_ci(&self, row: usize, needle_lower: &str) -> bool {
        self.data
            .iter()
            .any(|col| col.cell_matches_ascii_ci(row, needle_lower))
    }

    pub fn sorted_row_indices(&self, col_idx: usize, asc: bool) -> Vec<u32> {
        let count = self.row_count();
        let mut indices: Vec<u32> = (0..count).map(|i| i as u32).collect();
        let Some(col) = self.data.get(col_idx) else {
            return indices;
        };
        indices.sort_by(|&a, &b| {
            let ord = compare_column_cells(col, a as usize, b as usize);
            if asc {
                ord
            } else {
                ord.reverse()
            }
        });
        indices
    }

    pub fn format_row_tsv(&self, row_idx: usize) -> String {
        let cols = self.column_count();
        let mut out = String::new();
        for c in 0..cols {
            if c > 0 {
                out.push('\t');
            }
            let cell = self.format_cell(row_idx, c);
            for ch in cell.chars() {
                match ch {
                    '\t' | '\r' | '\n' => out.push(' '),
                    _ => out.push(ch),
                }
            }
        }
        out
    }
}

fn compare_column_cells(col: &ColumnData, a: usize, b: usize) -> std::cmp::Ordering {
    match col {
        ColumnData::Int64(v) => v.get(a).cmp(&v.get(b)),
        ColumnData::Float64(v) => match (v.get(a), v.get(b)) {
            (None, None) => std::cmp::Ordering::Equal,
            (None, Some(_)) => std::cmp::Ordering::Less,
            (Some(_), None) => std::cmp::Ordering::Greater,
            (Some(x), Some(y)) => x.total_cmp(&y),
        },
        ColumnData::Bool(v) => v.get(a).copied().flatten().cmp(&v.get(b).copied().flatten()),
        ColumnData::Text(v) => match (v.get(a), v.get(b)) {
            (None, None) => std::cmp::Ordering::Equal,
            (None, Some(_)) => std::cmp::Ordering::Less,
            (Some(_), None) => std::cmp::Ordering::Greater,
            (Some(x), Some(y)) => x
                .bytes()
                .map(|b| b.to_ascii_lowercase())
                .cmp(y.bytes().map(|b| b.to_ascii_lowercase())),
        },
        ColumnData::Bytes(v) => match (v.get(a), v.get(b)) {
            (None, None) => std::cmp::Ordering::Equal,
            (None, Some(_)) => std::cmp::Ordering::Less,
            (Some(_), None) => std::cmp::Ordering::Greater,
            (Some(x), Some(y)) => x.len().cmp(&y.len()).then_with(|| x.cmp(y)),
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MessageSeverity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryMessage {
    pub severity: MessageSeverity,
    pub line: Option<u32>,
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct QueryOutput {
    pub result_sets: Vec<ResultSet>,
    pub messages: Vec<QueryMessage>,
    pub affected_rows: u64,
    pub elapsed_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columnar_result_set_formats_typed_cells_and_nulls() {
        let rs = ResultSet {
            columns: vec![
                ColumnSchema {
                    name: "id".into(),
                    col_type: ColumnType::Int64,
                },
                ColumnSchema {
                    name: "code".into(),
                    col_type: ColumnType::Text,
                },
                ColumnSchema {
                    name: "active".into(),
                    col_type: ColumnType::Bool,
                },
            ],
            data: vec![
                ColumnData::from_i64(vec![Some(101), None]),
                ColumnData::from_text(vec![Some("INV-01".into()), None]),
                ColumnData::from_bool(vec![Some(true), Some(false)]),
            ],
        };

        assert_eq!(rs.column_count(), 3);
        assert_eq!(rs.row_count(), 2);
        assert_eq!(rs.format_cell(0, 0), "101");
        assert_eq!(rs.format_cell(0, 1), "INV-01");
        assert_eq!(rs.format_cell(0, 2), "true");
        assert_eq!(rs.format_cell(1, 0), "NULL");
        assert_eq!(rs.format_cell(1, 1), "NULL");
        assert_eq!(rs.format_cell(1, 2), "false");
        assert_eq!(rs.format_row_tsv(0), "101\tINV-01\ttrue");
        assert!(rs.row_matches_ascii_ci(0, "inv"));
        assert!(rs.row_matches_ascii_ci(0, "101"));
        assert!(rs.row_matches_ascii_ci(1, "null"));
        assert!(!rs.row_matches_ascii_ci(0, "null"));
        assert!(rs.estimated_heap_bytes() > 0);
    }

    #[test]
    fn sorts_numeric_and_text_columns_with_nulls() {
        let rs = ResultSet {
            columns: vec![
                ColumnSchema {
                    name: "num".into(),
                    col_type: ColumnType::Int64,
                },
                ColumnSchema {
                    name: "label".into(),
                    col_type: ColumnType::Text,
                },
            ],
            data: vec![
                ColumnData::from_i64(vec![Some(30), None, Some(10)]),
                ColumnData::from_text(vec![Some("b".into()), Some("A".into()), Some("c".into())]),
            ],
        };

        assert_eq!(rs.sorted_row_indices(0, true), vec![1, 2, 0]);
        assert_eq!(rs.sorted_row_indices(0, false), vec![0, 2, 1]);
        assert_eq!(rs.sorted_row_indices(1, true), vec![1, 0, 2]);
        assert_eq!(rs.sorted_row_indices(1, false), vec![2, 0, 1]);

        let text_rs = ResultSet {
            columns: vec![ColumnSchema {
                name: "s".into(),
                col_type: ColumnType::Text,
            }],
            data: vec![ColumnData::from_text(vec![
                Some("beta".into()),
                None,
                Some("Alpha".into()),
                Some("CHARLIE".into()),
                Some("alpha".into()),
            ])],
        };
        assert_eq!(text_rs.sorted_row_indices(0, true), vec![1, 2, 4, 0, 3]);
    }

    #[test]
    fn single_line_formatting_null_checks_and_header_tsv_work() {
        let rs = ResultSet {
            columns: vec![
                ColumnSchema {
                    name: "Id".into(),
                    col_type: ColumnType::Int64,
                },
                ColumnSchema {
                    name: "Note".into(),
                    col_type: ColumnType::Text,
                },
            ],
            data: vec![
                ColumnData::from_i64(vec![Some(1), None]),
                ColumnData::from_text(vec![
                    Some("Dòng một\r\n\tDòng hai tiếng Việt dài hơn giới hạn".into()),
                    Some("NULL".into()),
                ]),
            ],
        };
        assert!(!rs.is_null(0, 0));
        assert!(rs.is_null(1, 0));
        assert!(!rs.is_null(1, 1));
        assert_eq!(
            rs.format_cell_single_line(0, 1, 20),
            "Dòng một Dòng hai..."
        );
        assert_eq!(
            rs.format_row_tsv_with_headers(1),
            "Id\tNote\nNULL\tNULL"
        );
    }
}
