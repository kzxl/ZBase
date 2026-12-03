use crate::ddl::quote_ident;
use crate::error::DbError;
use crate::export::{write_csv_field, write_json_cell};
use crate::export_extra::{quote_qualified_table, write_md_escaped, write_sql_literal};
use crate::export_xlsx::{
    col_letter, push_xml_escaped, write_store_zip, CONTENT_TYPES_XML, ROOT_RELS_XML, STYLES_XML,
    WORKBOOK_RELS_XML, WORKBOOK_XML,
};
use crate::value::{ColumnData, ColumnSchema, ColumnType, ResultSet};
use crate::virtual_export::VirtualExportFormat;
use crate::virtual_store::VirtualGridSource;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Write;
use std::sync::Arc;

pub(crate) struct StreamExporter<'a, W: Write> {
    fmt: VirtualExportFormat,
    cols: &'a [ColumnSchema],
    dialect_mssql: bool,
    sql_prefix: String,
    json_keys: Vec<String>,
    row_emitted: u64,
    xlsx_xml: String,
    out: &'a mut W,
}

impl<'a, W: Write> StreamExporter<'a, W> {
    pub(crate) fn new(
        fmt: VirtualExportFormat,
        cols: &'a [ColumnSchema],
        table_hint: &str,
        dialect_mssql: bool,
        out: &'a mut W,
    ) -> Result<Self, DbError> {
        let mut sql_prefix = String::new();
        let mut json_keys = Vec::new();
        let mut xlsx_xml = String::new();

        match fmt {
            VirtualExportFormat::Csv => {
                for (i, c) in cols.iter().enumerate() {
                    if i > 0 {
                        out.write_all(b",")?;
                    }
                    write_csv_field(out, &c.name)?;
                }
                out.write_all(b"\r\n")?;
            }
            VirtualExportFormat::Json => {
                json_keys = cols
                    .iter()
                    .map(|c| {
                        serde_json::to_string(&c.name)
                            .map_err(|e| DbError::InvalidArgument(e.to_string()))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                out.write_all(b"[\n")?;
            }
            VirtualExportFormat::Markdown => {
                out.write_all(b"|")?;
                for c in cols {
                    out.write_all(b" ")?;
                    write_md_escaped(out, &c.name)?;
                    out.write_all(b" |")?;
                }
                out.write_all(b"\n|")?;
                for c in cols {
                    match c.col_type {
                        ColumnType::Int64 | ColumnType::Float64 => out.write_all(b" ---: |")?,
                        _ => out.write_all(b" --- |")?,
                    }
                }
                out.write_all(b"\n")?;
            }
            VirtualExportFormat::SqlInsert => {
                let tbl = if table_hint.trim().is_empty() {
                    "export_rows"
                } else {
                    table_hint.trim()
                };
                let qt = quote_qualified_table(tbl, dialect_mssql)?;
                let qcols = cols
                    .iter()
                    .map(|c| quote_ident(&c.name, dialect_mssql))
                    .collect::<Vec<_>>()
                    .join(", ");
                sql_prefix = format!("INSERT INTO {qt} ({qcols}) VALUES (");
            }
            VirtualExportFormat::Xlsx => {
                xlsx_xml.push_str(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
                     <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
                     <sheetData><row r=\"1\">",
                );
                for (c, col) in cols.iter().enumerate() {
                    let cref = format!("{}1", col_letter(c));
                    let _ = write!(xlsx_xml, "<c r=\"{cref}\" t=\"inlineStr\" s=\"1\"><is><t>");
                    push_xml_escaped(&mut xlsx_xml, &col.name);
                    xlsx_xml.push_str("</t></is></c>");
                }
                xlsx_xml.push_str("</row>");
            }
        }

        Ok(Self {
            fmt,
            cols,
            dialect_mssql,
            sql_prefix,
            json_keys,
            row_emitted: 0,
            xlsx_xml,
            out,
        })
    }

    pub(crate) fn write_rs_row(&mut self, rs: &ResultSet, row: usize) -> Result<(), DbError> {
        let col_count = self.cols.len();
        match self.fmt {
            VirtualExportFormat::Csv => {
                for c in 0..col_count {
                    if c > 0 {
                        self.out.write_all(b",")?;
                    }
                    let cell = rs.format_cell(row, c);
                    write_csv_field(self.out, cell.as_ref())?;
                }
                self.out.write_all(b"\r\n")?;
            }
            VirtualExportFormat::Json => {
                if self.row_emitted > 0 {
                    self.out.write_all(b",\n")?;
                }
                self.out.write_all(b"  {")?;
                for (c, key) in self.json_keys.iter().enumerate() {
                    if c > 0 {
                        self.out.write_all(b", ")?;
                    }
                    self.out.write_all(key.as_bytes())?;
                    self.out.write_all(b": ")?;
                    write_json_cell(rs.data.get(c), row, self.out)?;
                }
                self.out.write_all(b"}")?;
            }
            VirtualExportFormat::Markdown => {
                self.out.write_all(b"|")?;
                for c in 0..col_count {
                    self.out.write_all(b" ")?;
                    let cell = rs.format_cell(row, c);
                    write_md_escaped(self.out, cell.as_ref())?;
                    self.out.write_all(b" |")?;
                }
                self.out.write_all(b"\n")?;
            }
            VirtualExportFormat::SqlInsert => {
                self.out.write_all(self.sql_prefix.as_bytes())?;
                for c in 0..col_count {
                    if c > 0 {
                        self.out.write_all(b", ")?;
                    }
                    write_sql_literal(rs.data.get(c), row, self.dialect_mssql, self.out)?;
                }
                self.out.write_all(b");\n")?;
            }
            VirtualExportFormat::Xlsx => {
                let excel_row = (self.row_emitted + 2) as usize;
                let _ = write!(self.xlsx_xml, "<row r=\"{excel_row}\">");
                for c in 0..col_count {
                    if rs.is_null(row, c) {
                        continue;
                    }
                    let cref = format!("{}{}", col_letter(c), excel_row);
                    write_xlsx_col_cell(&mut self.xlsx_xml, &cref, rs.data.get(c), row);
                }
                self.xlsx_xml.push_str("</row>");
            }
        }
        self.row_emitted += 1;
        Ok(())
    }

    pub(crate) fn write_virtual_row(
        &mut self,
        vs: &VirtualGridSource,
        remote: Option<&(usize, HashMap<u64, Arc<ResultSet>>)>,
        row_idx: u64,
    ) -> Result<(), DbError> {
        match vs {
            VirtualGridSource::InMemory(rs) => {
                if let Ok(r) = usize::try_from(row_idx) {
                    if r < rs.row_count() {
                        return self.write_rs_row(rs, r);
                    }
                }
                Ok(())
            }
            VirtualGridSource::Spilled(store) => {
                let col_count = self.cols.len();
                let mut cols: Vec<Option<(Arc<ColumnData>, usize)>> = Vec::with_capacity(col_count);
                for c in 0..col_count {
                    cols.push(store.locate_col_cell(row_idx, c));
                }
                self.write_dyn_cells(&cols)
            }
            VirtualGridSource::RemotePaged(_) => {
                if let Some((ps, map)) = remote {
                    let page_idx = row_idx / (*ps as u64);
                    let local = (row_idx % (*ps as u64)) as usize;
                    if let Some(rs) = map.get(&page_idx) {
                        if local < rs.row_count() {
                            return self.write_rs_row(rs, local);
                        }
                    }
                }
                Ok(())
            }
        }
    }

    fn write_dyn_cells(&mut self, cells: &[Option<(Arc<ColumnData>, usize)>]) -> Result<(), DbError> {
        match self.fmt {
            VirtualExportFormat::Csv => {
                for (c, cell) in cells.iter().enumerate() {
                    if c > 0 {
                        self.out.write_all(b",")?;
                    }
                    let txt = cell
                        .as_ref()
                        .map(|(col, r)| col.format_cell(*r))
                        .unwrap_or_else(|| std::borrow::Cow::Borrowed("NULL"));
                    write_csv_field(self.out, txt.as_ref())?;
                }
                self.out.write_all(b"\r\n")?;
            }
            VirtualExportFormat::Json => {
                if self.row_emitted > 0 {
                    self.out.write_all(b",\n")?;
                }
                self.out.write_all(b"  {")?;
                for (c, key) in self.json_keys.iter().enumerate() {
                    if c > 0 {
                        self.out.write_all(b", ")?;
                    }
                    self.out.write_all(key.as_bytes())?;
                    self.out.write_all(b": ")?;
                    match cells.get(c).and_then(|o| o.as_ref()) {
                        Some((col, r)) => write_json_cell(Some(col.as_ref()), *r, self.out)?,
                        None => self.out.write_all(b"null")?,
                    }
                }
                self.out.write_all(b"}")?;
            }
            VirtualExportFormat::Markdown => {
                self.out.write_all(b"|")?;
                for cell in cells {
                    self.out.write_all(b" ")?;
                    let txt = cell
                        .as_ref()
                        .map(|(col, r)| col.format_cell(*r))
                        .unwrap_or_else(|| std::borrow::Cow::Borrowed("NULL"));
                    write_md_escaped(self.out, txt.as_ref())?;
                    self.out.write_all(b" |")?;
                }
                self.out.write_all(b"\n")?;
            }
            VirtualExportFormat::SqlInsert => {
                self.out.write_all(self.sql_prefix.as_bytes())?;
                for (c, cell) in cells.iter().enumerate() {
                    if c > 0 {
                        self.out.write_all(b", ")?;
                    }
                    match cell.as_ref() {
                        Some((col, r)) => {
                            write_sql_literal(Some(col.as_ref()), *r, self.dialect_mssql, self.out)?
                        }
                        None => self.out.write_all(b"NULL")?,
                    }
                }
                self.out.write_all(b");\n")?;
            }
            VirtualExportFormat::Xlsx => {
                let excel_row = (self.row_emitted + 2) as usize;
                let _ = write!(self.xlsx_xml, "<row r=\"{excel_row}\">");
                for (c, cell) in cells.iter().enumerate() {
                    let Some((col, r)) = cell.as_ref() else {
                        continue;
                    };
                    if col.is_null(*r) {
                        continue;
                    }
                    let cref = format!("{}{}", col_letter(c), excel_row);
                    write_xlsx_col_cell(&mut self.xlsx_xml, &cref, Some(col.as_ref()), *r);
                }
                self.xlsx_xml.push_str("</row>");
            }
        }
        self.row_emitted += 1;
        Ok(())
    }

    pub(crate) fn finish(mut self) -> Result<(), DbError> {
        match self.fmt {
            VirtualExportFormat::Json => {
                if self.row_emitted == 0 {
                    self.out.write_all(b"]\n")?;
                } else {
                    self.out.write_all(b"\n]\n")?;
                }
            }
            VirtualExportFormat::Xlsx => {
                self.xlsx_xml.push_str("</sheetData></worksheet>");
                let entries: [(&str, &[u8]); 6] = [
                    ("[Content_Types].xml", CONTENT_TYPES_XML.as_bytes()),
                    ("_rels/.rels", ROOT_RELS_XML.as_bytes()),
                    ("xl/workbook.xml", WORKBOOK_XML.as_bytes()),
                    ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS_XML.as_bytes()),
                    ("xl/styles.xml", STYLES_XML.as_bytes()),
                    ("xl/worksheets/sheet1.xml", self.xlsx_xml.as_bytes()),
                ];
                write_store_zip(&entries, self.out)?;
            }
            _ => {}
        }
        self.out.flush()?;
        Ok(())
    }
}

fn write_xlsx_col_cell(xml: &mut String, cref: &str, col: Option<&ColumnData>, row: usize) {
    match col {
        Some(ColumnData::Int64(v)) => {
            if let Some(n) = v.get(row) {
                let _ = write!(xml, "<c r=\"{cref}\"><v>{n}</v></c>");
            }
        }
        Some(ColumnData::Float64(v)) => {
            if let Some(f) = v.get(row) {
                if f.is_finite() {
                    let _ = write!(xml, "<c r=\"{cref}\"><v>{f}</v></c>");
                } else {
                    let _ = write!(xml, "<c r=\"{cref}\" t=\"inlineStr\"><is><t>{f}</t></is></c>");
                }
            }
        }
        Some(c) => {
            let s = c.format_cell(row);
            let _ = write!(xml, "<c r=\"{cref}\" t=\"inlineStr\"><is><t>");
            push_xml_escaped(xml, s.as_ref());
            xml.push_str("</t></is></c>");
        }
        None => {}
    }
}
