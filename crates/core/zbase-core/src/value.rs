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
    }
}
