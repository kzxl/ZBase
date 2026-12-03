use crate::error::DbError;
use crate::value::{ColumnData, ResultSet};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

/// Streams a `ResultSet` as a valid OOXML `.xlsx` workbook using a pure-Rust uncompressed ZIP container.
pub fn export_xlsx(rs: &ResultSet, out: &mut impl Write) -> Result<usize, DbError> {
    if rs.columns.is_empty() {
        return Err(DbError::InvalidArgument(
            "cannot export XLSX for empty column list".into(),
        ));
    }
    let sheet_xml = build_sheet_xml(rs);
    let entries: [(&str, &[u8]); 6] = [
        ("[Content_Types].xml", CONTENT_TYPES_XML.as_bytes()),
        ("_rels/.rels", ROOT_RELS_XML.as_bytes()),
        ("xl/workbook.xml", WORKBOOK_XML.as_bytes()),
        ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS_XML.as_bytes()),
        ("xl/styles.xml", STYLES_XML.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet_xml.as_bytes()),
    ];
    write_store_zip(&entries, out)?;
    out.flush()?;
    Ok(rs.row_count())
}

pub fn export_xlsx_file(rs: &ResultSet, path: &Path) -> Result<usize, DbError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);
    export_xlsx(rs, &mut writer)
}

fn build_sheet_xml(rs: &ResultSet) -> String {
    let mut xml = String::with_capacity(1024 + rs.row_count() * rs.column_count() * 24);
    xml.push_str(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
         <sheetData>",
    );

    // Header row (Excel row 1)
    xml.push_str("<row r=\"1\">");
    for (c, col) in rs.columns.iter().enumerate() {
        let cell_ref = cell_coord(c, 1);
        let _ = write!(xml, "<c r=\"{cell_ref}\" t=\"inlineStr\" s=\"1\"><is><t>");
        push_xml_escaped(&mut xml, &col.name);
        xml.push_str("</t></is></c>");
    }
    xml.push_str("</row>");

    for r in 0..rs.row_count() {
        let excel_row = r + 2;
        let _ = write!(xml, "<row r=\"{excel_row}\">");
        for c in 0..rs.column_count() {
            if rs.is_null(r, c) {
                continue;
            }
            let cell_ref = cell_coord(c, excel_row);
            match rs.data.get(c) {
                Some(ColumnData::Int64(v)) => {
                    if let Some(n) = v.get(r) {
                        let _ = write!(xml, "<c r=\"{cell_ref}\"><v>{n}</v></c>");
                    }
                }
                Some(ColumnData::Float64(v)) => {
                    if let Some(f) = v.get(r) {
                        if f.is_finite() {
                            let _ = write!(xml, "<c r=\"{cell_ref}\"><v>{f}</v></c>");
                        } else {
                            let _ = write!(xml, "<c r=\"{cell_ref}\" t=\"inlineStr\"><is><t>{f}</t></is></c>");
                        }
                    }
                }
                _ => {
                    let s = rs.format_cell(r, c);
                    let _ = write!(xml, "<c r=\"{cell_ref}\" t=\"inlineStr\"><is><t>");
                    push_xml_escaped(&mut xml, s.as_ref());
                    xml.push_str("</t></is></c>");
                }
            }
        }
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData></worksheet>");
    xml
}

pub(crate) fn col_letter(mut idx: usize) -> String {
    let mut buf = Vec::new();
    loop {
        buf.push((b'A' + (idx % 26) as u8) as char);
        if idx < 26 {
            break;
        }
        idx = (idx / 26) - 1;
    }
    buf.into_iter().rev().collect()
}

fn cell_coord(col_idx: usize, excel_row: usize) -> String {
    format!("{}{}", col_letter(col_idx), excel_row)
}

pub(crate) fn push_xml_escaped(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && c != '\t' && c != '\n' && c != '\r' => {}
            c => out.push(c),
        }
    }
}

struct CentralEntry<'a> {
    name: &'a [u8],
    crc: u32,
    size: u32,
    offset: u32,
}

pub(crate) fn write_store_zip(entries: &[(&str, &[u8])], out: &mut impl Write) -> Result<(), DbError> {
    let mut central = Vec::with_capacity(entries.len());
    let mut offset = 0u32;

    for &(name, data) in entries {
        let name_b = name.as_bytes();
        let crc = crc32_ieee(data);
        let size = u32::try_from(data.len())
            .map_err(|_| DbError::InvalidArgument("XLSX entry exceeds 4GB ZIP limit".into()))?;

        // Local file header (30 bytes + name)
        out.write_all(&0x0403_4b50u32.to_le_bytes())?;
        out.write_all(&20u16.to_le_bytes())?; // version needed 2.0
        out.write_all(&0x0800u16.to_le_bytes())?; // UTF-8 filename flag
        out.write_all(&0u16.to_le_bytes())?; // method 0 = STORE
        out.write_all(&0u16.to_le_bytes())?; // mod time
        out.write_all(&0x5421u16.to_le_bytes())?; // mod date
        out.write_all(&crc.to_le_bytes())?;
        out.write_all(&size.to_le_bytes())?;
        out.write_all(&size.to_le_bytes())?;
        out.write_all(&(name_b.len() as u16).to_le_bytes())?;
        out.write_all(&0u16.to_le_bytes())?; // extra len
        out.write_all(name_b)?;
        out.write_all(data)?;

        central.push(CentralEntry {
            name: name_b,
            crc,
            size,
            offset,
        });
        offset = offset
            .checked_add(30 + name_b.len() as u32 + size)
            .ok_or_else(|| DbError::InvalidArgument("XLSX archive offset overflow".into()))?;
    }

    let cd_offset = offset;
    let mut cd_size = 0u32;
    for entry in &central {
        out.write_all(&0x0201_4b50u32.to_le_bytes())?;
        out.write_all(&20u16.to_le_bytes())?; // version made by
        out.write_all(&20u16.to_le_bytes())?; // version needed
        out.write_all(&0x0800u16.to_le_bytes())?; // UTF-8
        out.write_all(&0u16.to_le_bytes())?; // STORE
        out.write_all(&0u16.to_le_bytes())?; // time
        out.write_all(&0x5421u16.to_le_bytes())?; // date
        out.write_all(&entry.crc.to_le_bytes())?;
        out.write_all(&entry.size.to_le_bytes())?;
        out.write_all(&entry.size.to_le_bytes())?;
        out.write_all(&(entry.name.len() as u16).to_le_bytes())?;
        out.write_all(&0u16.to_le_bytes())?; // extra
        out.write_all(&0u16.to_le_bytes())?; // comment
        out.write_all(&0u16.to_le_bytes())?; // disk start
        out.write_all(&0u16.to_le_bytes())?; // internal attrs
        out.write_all(&0u32.to_le_bytes())?; // external attrs
        out.write_all(&entry.offset.to_le_bytes())?;
        out.write_all(entry.name)?;
        cd_size += 46 + entry.name.len() as u32;
    }

    let count = central.len() as u16;
    out.write_all(&0x0605_4b50u32.to_le_bytes())?;
    out.write_all(&0u16.to_le_bytes())?;
    out.write_all(&0u16.to_le_bytes())?;
    out.write_all(&count.to_le_bytes())?;
    out.write_all(&count.to_le_bytes())?;
    out.write_all(&cd_size.to_le_bytes())?;
    out.write_all(&cd_offset.to_le_bytes())?;
    out.write_all(&0u16.to_le_bytes())?;
    Ok(())
}

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

pub(crate) const CONTENT_TYPES_XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
<Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>\
</Types>";

pub(crate) const ROOT_RELS_XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
</Relationships>";

pub(crate) const WORKBOOK_XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
<sheets><sheet name=\"Results\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>";

pub(crate) const WORKBOOK_RELS_XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\
</Relationships>";

pub(crate) const STYLES_XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
<fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts>\
<fills count=\"1\"><fill><patternFill patternType=\"none\"/></fill></fills>\
<borders count=\"1\"><border/></borders>\
<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
<cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/></cellXfs>\
</styleSheet>";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{ColumnSchema, ColumnType};

    #[test]
    fn generates_valid_xlsx_zip_and_col_letters() {
        assert_eq!(col_letter(0), "A");
        assert_eq!(col_letter(25), "Z");
        assert_eq!(col_letter(26), "AA");
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);

        let rs = ResultSet {
            columns: vec![
                ColumnSchema { name: "id".into(), col_type: ColumnType::Int64 },
                ColumnSchema { name: "note".into(), col_type: ColumnType::Text },
            ],
            data: vec![
                ColumnData::from_i64(vec![Some(1), None]),
                ColumnData::from_text(vec![Some("A & <B>".into()), Some("row2".into())]),
            ],
        };
        let mut bytes = Vec::new();
        let rows = export_xlsx(&rs, &mut bytes).expect("export xlsx");
        assert_eq!(rows, 2);
        assert!(bytes.starts_with(b"PK\x03\x04"));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("xl/worksheets/sheet1.xml"));
        assert!(text.contains("A &amp; &lt;B&gt;"));
        assert!(text.contains("<v>1</v>"));
    }
}
