use crate::error::DbError;
use crate::value::{ColumnData, ColumnType, ResultSet};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

/// Streams a `ResultSet` as SQL `INSERT INTO ... VALUES (...);` statements.
pub fn export_sql_insert(
    rs: &ResultSet,
    table_name: &str,
    dialect_mssql: bool,
    out: &mut impl Write,
) -> Result<usize, DbError> {
    let trimmed_table = table_name.trim();
    if trimmed_table.is_empty() {
        return Err(DbError::InvalidArgument("table name cannot be empty".into()));
    }
    if rs.columns.is_empty() {
        return Err(DbError::InvalidArgument(
            "cannot export SQL INSERT for empty column list".into(),
        ));
    }

    let rows = rs.row_count();
    if rows == 0 {
        out.flush()?;
        return Ok(0);
    }

    let quoted_table = quote_qualified_table(trimmed_table, dialect_mssql)?;
    let quoted_cols = rs
        .columns
        .iter()
        .map(|c| quote_ident(&c.name, dialect_mssql))
        .collect::<Vec<_>>()
        .join(", ");

    let cols = rs.column_count();
    for r in 0..rows {
        write!(out, "INSERT INTO {quoted_table} ({quoted_cols}) VALUES (")?;
        for c in 0..cols {
            if c > 0 {
                out.write_all(b", ")?;
            }
            write_sql_literal(rs.data.get(c), r, dialect_mssql, out)?;
        }
        out.write_all(b");\n")?;
    }
    out.flush()?;
    Ok(rows)
}

pub fn export_sql_insert_file(
    rs: &ResultSet,
    table_name: &str,
    dialect_mssql: bool,
    path: &Path,
) -> Result<usize, DbError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);
    export_sql_insert(rs, table_name, dialect_mssql, &mut writer)
}

/// Streams a `ResultSet` as a GitHub-Flavored Markdown pipe table.
pub fn export_markdown(rs: &ResultSet, out: &mut impl Write) -> Result<usize, DbError> {
    if rs.columns.is_empty() {
        return Err(DbError::InvalidArgument(
            "cannot export Markdown for empty column list".into(),
        ));
    }

    out.write_all(b"|")?;
    for col in &rs.columns {
        out.write_all(b" ")?;
        write_md_escaped(out, &col.name)?;
        out.write_all(b" |")?;
    }
    out.write_all(b"\n|")?;

    for col in &rs.columns {
        match col.col_type {
            ColumnType::Int64 | ColumnType::Float64 => out.write_all(b" ---: |")?,
            _ => out.write_all(b" --- |")?,
        }
    }
    out.write_all(b"\n")?;

    let rows = rs.row_count();
    let cols = rs.column_count();
    for r in 0..rows {
        out.write_all(b"|")?;
        for c in 0..cols {
            out.write_all(b" ")?;
            let cell = rs.format_cell(r, c);
            write_md_escaped(out, cell.as_ref())?;
            out.write_all(b" |")?;
        }
        out.write_all(b"\n")?;
    }
    out.flush()?;
    Ok(rows)
}

pub fn export_markdown_file(rs: &ResultSet, path: &Path) -> Result<usize, DbError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);
    export_markdown(rs, &mut writer)
}

fn quote_qualified_table(raw: &str, dialect_mssql: bool) -> Result<String, DbError> {
    let mut parts = Vec::new();
    for seg in raw.split('.') {
        let s = strip_ident_quotes(seg.trim());
        if s.is_empty() {
            return Err(DbError::InvalidArgument(format!(
                "invalid table name '{raw}'"
            )));
        }
        parts.push(quote_ident(s, dialect_mssql));
    }
    Ok(parts.join("."))
}

fn strip_ident_quotes(s: &str) -> &str {
    let wrapped = (s.starts_with('[') && s.ends_with(']'))
        || (s.starts_with('"') && s.ends_with('"'))
        || (s.starts_with('`') && s.ends_with('`'));
    if wrapped && s.len() >= 2 {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

fn quote_ident(name: &str, dialect_mssql: bool) -> String {
    if dialect_mssql {
        format!("[{}]", name.replace(']', "]]"))
    } else {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

fn write_sql_literal(
    col: Option<&ColumnData>,
    row: usize,
    dialect_mssql: bool,
    out: &mut impl Write,
) -> Result<(), DbError> {
    let Some(col) = col else {
        out.write_all(b"NULL")?;
        return Ok(());
    };
    match col {
        ColumnData::Int64(v) => match v.get(row).and_then(|x| *x) {
            Some(n) => write!(out, "{n}")?,
            None => out.write_all(b"NULL")?,
        },
        ColumnData::Float64(v) => match v.get(row).and_then(|x| *x) {
            Some(f) if f.is_finite() => write!(out, "{f}")?,
            _ => out.write_all(b"NULL")?,
        },
        ColumnData::Bool(v) => match v.get(row).and_then(|x| *x) {
            Some(true) => out.write_all(if dialect_mssql { b"1" } else { b"TRUE" })?,
            Some(false) => out.write_all(if dialect_mssql { b"0" } else { b"FALSE" })?,
            None => out.write_all(b"NULL")?,
        },
        ColumnData::Text(v) => match v.get(row).and_then(|x| x.as_deref()) {
            Some(s) => {
                if dialect_mssql && !s.is_ascii() {
                    out.write_all(b"N'")?;
                } else {
                    out.write_all(b"'")?;
                }
                for ch in s.chars() {
                    if ch == '\'' {
                        out.write_all(b"''")?;
                    } else {
                        let mut buf = [0u8; 4];
                        out.write_all(ch.encode_utf8(&mut buf).as_bytes())?;
                    }
                }
                out.write_all(b"'")?;
            }
            None => out.write_all(b"NULL")?,
        },
        ColumnData::Bytes(v) => match v.get(row).and_then(|x| x.as_ref()) {
            Some(bytes) => {
                out.write_all(if dialect_mssql { b"0x" } else { b"X'" })?;
                for b in bytes {
                    write!(out, "{b:02X}")?;
                }
                if !dialect_mssql {
                    out.write_all(b"'")?;
                }
            }
            None => out.write_all(b"NULL")?,
        },
    }
    Ok(())
}

fn write_md_escaped(out: &mut impl Write, raw: &str) -> Result<(), DbError> {
    for ch in raw.chars() {
        match ch {
            '|' => out.write_all(b"\\|")?,
            '\r' => {}
            '\n' => out.write_all(b" ")?,
            other => {
                let mut buf = [0u8; 4];
                out.write_all(other.encode_utf8(&mut buf).as_bytes())?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{ColumnSchema, ColumnType};

    fn sample_rs() -> ResultSet {
        ResultSet {
            columns: vec![
                ColumnSchema {
                    name: "id".into(),
                    col_type: ColumnType::Int64,
                },
                ColumnSchema {
                    name: "name".into(),
                    col_type: ColumnType::Text,
                },
                ColumnSchema {
                    name: "active".into(),
                    col_type: ColumnType::Bool,
                },
                ColumnSchema {
                    name: "score".into(),
                    col_type: ColumnType::Float64,
                },
                ColumnSchema {
                    name: "blob".into(),
                    col_type: ColumnType::Bytes,
                },
            ],
            data: vec![
                ColumnData::Int64(vec![Some(1), None]),
                ColumnData::Text(vec![Some("O'Reilly | Café".into()), Some("a\nb".into())]),
                ColumnData::Bool(vec![Some(true), Some(false)]),
                ColumnData::Float64(vec![Some(9.5), Some(f64::NAN)]),
                ColumnData::Bytes(vec![Some(vec![0xAB, 0x0F]), None]),
            ],
        }
    }

    #[test]
    fn exports_sql_insert_for_mssql_and_sqlite_and_validates_inputs() {
        let rs = sample_rs();

        let mut ms_buf = Vec::new();
        assert_eq!(export_sql_insert(&rs, "dbo.Users", true, &mut ms_buf).expect("ms"), 2);
        let ms_sql = String::from_utf8(ms_buf).expect("utf8");
        assert!(ms_sql.contains(
            "INSERT INTO [dbo].[Users] ([id], [name], [active], [score], [blob]) VALUES (1, N'O''Reilly | Café', 1, 9.5, 0xAB0F);"
        ));
        assert!(ms_sql.contains(
            "INSERT INTO [dbo].[Users] ([id], [name], [active], [score], [blob]) VALUES (NULL, 'a\nb', 0, NULL, NULL);"
        ));

        let mut sq_buf = Vec::new();
        assert_eq!(export_sql_insert(&rs, "\"Users\"", false, &mut sq_buf).expect("sq"), 2);
        let sq_sql = String::from_utf8(sq_buf).expect("utf8");
        assert!(sq_sql.contains("INSERT INTO \"Users\" (\"id\", \"name\", \"active\", \"score\", \"blob\") VALUES (1, 'O''Reilly | Café', TRUE, 9.5, X'AB0F');"));

        assert!(export_sql_insert(&rs, "  ", true, &mut Vec::new()).is_err());
        let empty_cols = ResultSet::default();
        assert!(export_sql_insert(&empty_cols, "Users", false, &mut Vec::new()).is_err());
    }

    #[test]
    fn exports_markdown_table_with_numeric_alignment_and_escaping() {
        let rs = sample_rs();
        let mut md_buf = Vec::new();
        assert_eq!(export_markdown(&rs, &mut md_buf).expect("md"), 2);
        let md = String::from_utf8(md_buf).expect("utf8");
        let lines: Vec<&str> = md.lines().collect();
        assert_eq!(lines[0], "| id | name | active | score | blob |");
        assert_eq!(lines[1], "| ---: | --- | --- | ---: | --- |");
        assert_eq!(lines[2], "| 1 | O'Reilly \\| Café | true | 9.5000 | <2 bytes> |");
        assert_eq!(lines[3], "| NULL | a b | false | NaN | NULL |");
    }
}
