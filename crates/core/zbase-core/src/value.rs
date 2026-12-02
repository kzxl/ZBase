use serde::{Deserialize, Serialize};
use std::borrow::Cow;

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

/// Typed columnar storage avoiding per-cell `String` heap allocations for large result sets.
#[derive(Debug, Clone, PartialEq)]
pub enum ColumnData {
    Int64(Vec<Option<i64>>),
    Float64(Vec<Option<f64>>),
    Text(Vec<Option<String>>),
    Bool(Vec<Option<bool>>),
    Bytes(Vec<Option<Vec<u8>>>),
}

impl ColumnData {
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

    pub fn is_null(&self, row: usize) -> bool {
        match self {
            Self::Int64(v) => v.get(row).is_none_or(Option::is_none),
            Self::Float64(v) => v.get(row).is_none_or(Option::is_none),
            Self::Text(v) => v.get(row).is_none_or(Option::is_none),
            Self::Bool(v) => v.get(row).is_none_or(Option::is_none),
            Self::Bytes(v) => v.get(row).is_none_or(Option::is_none),
        }
    }

    pub fn format_cell(&self, row: usize) -> Cow<'_, str> {
        match self {
            Self::Int64(v) => match v.get(row) {
                Some(Some(n)) => Cow::Owned(n.to_string()),
                _ => Cow::Borrowed("NULL"),
            },
            Self::Float64(v) => match v.get(row) {
                Some(Some(f)) => Cow::Owned(format!("{f:.4}")),
                _ => Cow::Borrowed("NULL"),
            },
            Self::Text(v) => match v.get(row) {
                Some(Some(s)) => Cow::Borrowed(s.as_str()),
                _ => Cow::Borrowed("NULL"),
            },
            Self::Bool(v) => match v.get(row) {
                Some(Some(true)) => Cow::Borrowed("true"),
                Some(Some(false)) => Cow::Borrowed("false"),
                _ => Cow::Borrowed("NULL"),
            },
            Self::Bytes(v) => match v.get(row) {
                Some(Some(b)) => Cow::Owned(format!("<{} bytes>", b.len())),
                _ => Cow::Borrowed("NULL"),
            },
        }
    }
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

    pub fn sorted_row_indices(&self, col_idx: usize, asc: bool) -> Vec<usize> {
        let mut indices: Vec<usize> = (0..self.row_count()).collect();
        let Some(col) = self.data.get(col_idx) else {
            return indices;
        };
        indices.sort_by(|&a, &b| {
            let ord = compare_column_cells(col, a, b);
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
        ColumnData::Int64(v) => v.get(a).copied().flatten().cmp(&v.get(b).copied().flatten()),
        ColumnData::Float64(v) => match (v.get(a).copied().flatten(), v.get(b).copied().flatten()) {
            (None, None) => std::cmp::Ordering::Equal,
            (None, Some(_)) => std::cmp::Ordering::Less,
            (Some(_), None) => std::cmp::Ordering::Greater,
            (Some(x), Some(y)) => x.total_cmp(&y),
        },
        ColumnData::Bool(v) => v.get(a).copied().flatten().cmp(&v.get(b).copied().flatten()),
        ColumnData::Text(v) => {
            match (
                v.get(a).and_then(|s| s.as_deref()),
                v.get(b).and_then(|s| s.as_deref()),
            ) {
                (None, None) => std::cmp::Ordering::Equal,
                (None, Some(_)) => std::cmp::Ordering::Less,
                (Some(_), None) => std::cmp::Ordering::Greater,
                (Some(x), Some(y)) => x
                    .bytes()
                    .map(|b| b.to_ascii_lowercase())
                    .cmp(y.bytes().map(|b| b.to_ascii_lowercase())),
            }
        }
        ColumnData::Bytes(v) => match (
            v.get(a).and_then(|x| x.as_deref()),
            v.get(b).and_then(|x| x.as_deref()),
        ) {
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
                ColumnData::Int64(vec![Some(101), None]),
                ColumnData::Text(vec![Some("INV-01".into()), None]),
                ColumnData::Bool(vec![Some(true), Some(false)]),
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
                ColumnData::Int64(vec![Some(30), None, Some(10)]),
                ColumnData::Text(vec![Some("b".into()), Some("A".into()), Some("c".into())]),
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
            data: vec![ColumnData::Text(vec![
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
                ColumnData::Int64(vec![Some(1), None]),
                ColumnData::Text(vec![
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
