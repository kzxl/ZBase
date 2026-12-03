use std::path::Path;
use zbase_core::{
    export_csv_file, export_json_file, export_markdown_file, export_sql_insert_file, DbError,
    ResultSet,
};

pub(crate) fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let pos = args.iter().position(|a| a == flag)?;
    args.get(pos + 1).map(String::as_str)
}

pub(crate) fn apply_export_flags(
    args: &[String],
    rs: &ResultSet,
    dialect_mssql: bool,
) -> Result<(), DbError> {
    if let Some(csv_path) = flag_value(args, "--export-csv") {
        let count = export_csv_file(rs, Path::new(csv_path))?;
        println!("Exported {count} CSV row(s) to {csv_path}");
    }
    if let Some(json_path) = flag_value(args, "--export-json") {
        let count = export_json_file(rs, Path::new(json_path))?;
        println!("Exported {count} JSON row(s) to {json_path}");
    }
    if let Some(md_path) = flag_value(args, "--export-md") {
        let count = export_markdown_file(rs, Path::new(md_path))?;
        println!("Exported {count} Markdown row(s) to {md_path}");
    }
    if let Some(sql_path) = flag_value(args, "--export-sql") {
        let table = flag_value(args, "--table").unwrap_or("export_rows");
        let count = export_sql_insert_file(rs, table, dialect_mssql, Path::new(sql_path))?;
        println!("Exported {count} SQL INSERT row(s) to {sql_path}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};
    use zbase_core::{ColumnData, ColumnSchema, ColumnType};

    #[test]
    fn exports_all_four_formats_via_cli_flags() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("zbase_cli_export_{nanos}"));
        let csv_p = dir.join("out.csv");
        let json_p = dir.join("out.json");
        let md_p = dir.join("out.md");
        let sql_p = dir.join("out.sql");

        let rs = ResultSet {
            columns: vec![
                ColumnSchema {
                    name: "id".into(),
                    col_type: ColumnType::Int64,
                },
                ColumnSchema {
                    name: "label".into(),
                    col_type: ColumnType::Text,
                },
            ],
            data: vec![
                ColumnData::from_i64(vec![Some(10)]),
                ColumnData::from_text(vec![Some("alpha".into())]),
            ],
        };

        let args = vec![
            "--export-csv".into(),
            csv_p.to_string_lossy().into_owned(),
            "--export-json".into(),
            json_p.to_string_lossy().into_owned(),
            "--export-md".into(),
            md_p.to_string_lossy().into_owned(),
            "--export-sql".into(),
            sql_p.to_string_lossy().into_owned(),
            "--table".into(),
            "dbo.Items".into(),
        ];

        apply_export_flags(&args, &rs, true).expect("apply exports");
        assert!(fs::read_to_string(&csv_p).expect("csv").contains("10,alpha"));
        assert!(fs::read_to_string(&json_p).expect("json").contains("\"label\": \"alpha\""));
        assert!(fs::read_to_string(&md_p).expect("md").contains("| 10 | alpha |"));
        assert!(fs::read_to_string(&sql_p)
            .expect("sql")
            .contains("INSERT INTO [dbo].[Items] ([id], [label]) VALUES (10, 'alpha');"));

        let _ = fs::remove_dir_all(&dir);
    }
}
