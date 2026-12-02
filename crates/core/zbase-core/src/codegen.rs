use crate::catalog::{TableColumnInfo, TableSchemaInfo};
use crate::value::{ColumnType, ResultSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelLang {
    CSharp,
    Rust,
    TypeScript,
    JsonSchema,
}

impl ModelLang {
    pub const ALL: [Self; 4] = [Self::CSharp, Self::Rust, Self::TypeScript, Self::JsonSchema];

    pub const fn to_index(self) -> usize {
        match self {
            Self::CSharp => 0,
            Self::Rust => 1,
            Self::TypeScript => 2,
            Self::JsonSchema => 3,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::CSharp => "C#",
            Self::Rust => "Rust",
            Self::TypeScript => "TypeScript",
            Self::JsonSchema => "JSON Schema",
        }
    }
}

#[derive(Clone, Copy)]
enum FieldTypeKind {
    Int64,
    Float64,
    Bool,
    Bytes,
    Text,
}

struct FieldSpec {
    name: String,
    kind: FieldTypeKind,
    nullable: bool,
}

pub fn generate_model_from_table(schema: &TableSchemaInfo, lang: ModelLang) -> String {
    let fields: Vec<FieldSpec> = schema
        .columns
        .iter()
        .map(|c| FieldSpec {
            name: c.name.clone(),
            kind: classify_sql_type(c),
            nullable: c.nullable,
        })
        .collect();
    render_model(&schema.name, &fields, lang)
}

pub fn generate_model_from_result_set(type_name: &str, rs: &ResultSet, lang: ModelLang) -> String {
    let fields: Vec<FieldSpec> = rs
        .columns
        .iter()
        .enumerate()
        .map(|(col_idx, col)| {
            let has_null = (0..rs.row_count()).any(|r| rs.is_null(r, col_idx));
            let kind = match col.col_type {
                ColumnType::Int64 => FieldTypeKind::Int64,
                ColumnType::Float64 => FieldTypeKind::Float64,
                ColumnType::Bool => FieldTypeKind::Bool,
                ColumnType::Bytes => FieldTypeKind::Bytes,
                ColumnType::Text | ColumnType::Null => FieldTypeKind::Text,
            };
            FieldSpec {
                name: col.name.clone(),
                kind,
                nullable: has_null,
            }
        })
        .collect();
    render_model(type_name, &fields, lang)
}

fn classify_sql_type(c: &TableColumnInfo) -> FieldTypeKind {
    let u = c.sql_type.to_ascii_uppercase();
    if u.contains("INT") || u.contains("SERIAL") {
        FieldTypeKind::Int64
    } else if u.contains("DEC")
        || u.contains("NUM")
        || u.contains("FLOAT")
        || u.contains("REAL")
        || u.contains("DOUBLE")
        || u.contains("MONEY")
    {
        FieldTypeKind::Float64
    } else if u.contains("BIT") || u.contains("BOOL") {
        FieldTypeKind::Bool
    } else if u.contains("BINARY") || u.contains("BLOB") || u.contains("BYTEA") {
        FieldTypeKind::Bytes
    } else {
        FieldTypeKind::Text
    }
}

fn render_model(raw_name: &str, fields: &[FieldSpec], lang: ModelLang) -> String {
    let type_name = to_pascal_case(raw_name);
    let type_name = if type_name.is_empty() {
        "QueryRow".to_string()
    } else {
        type_name
    };
    match lang {
        ModelLang::CSharp => render_csharp(&type_name, fields),
        ModelLang::Rust => render_rust(&type_name, fields),
        ModelLang::TypeScript => render_ts(&type_name, fields),
        ModelLang::JsonSchema => render_json_schema(&type_name, fields),
    }
}

fn render_csharp(name: &str, fields: &[FieldSpec]) -> String {
    let mut out = format!("public sealed record {name}Dto(\n");
    for (i, f) in fields.iter().enumerate() {
        let base = match f.kind {
            FieldTypeKind::Int64 => "long",
            FieldTypeKind::Float64 => "double",
            FieldTypeKind::Bool => "bool",
            FieldTypeKind::Bytes => "byte[]",
            FieldTypeKind::Text => "string",
        };
        let suffix = if f.nullable { "?" } else { "" };
        let comma = if i + 1 == fields.len() { "" } else { "," };
        out.push_str(&format!("    {base}{suffix} {}{comma}\n", to_pascal_case(&f.name)));
    }
    out.push_str(");\n");
    out
}

fn render_rust(name: &str, fields: &[FieldSpec]) -> String {
    let mut out = String::from("#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]\n");
    out.push_str(&format!("pub struct {name} {{\n"));
    for f in fields {
        let base = match f.kind {
            FieldTypeKind::Int64 => "i64",
            FieldTypeKind::Float64 => "f64",
            FieldTypeKind::Bool => "bool",
            FieldTypeKind::Bytes => "Vec<u8>",
            FieldTypeKind::Text => "String",
        };
        let ty = if f.nullable {
            format!("Option<{base}>")
        } else {
            base.to_string()
        };
        out.push_str(&format!("    pub {}: {ty},\n", to_snake_case(&f.name)));
    }
    out.push_str("}\n");
    out
}

fn render_ts(name: &str, fields: &[FieldSpec]) -> String {
    let mut out = format!("export interface {name} {{\n");
    for f in fields {
        let base = match f.kind {
            FieldTypeKind::Int64 | FieldTypeKind::Float64 => "number",
            FieldTypeKind::Bool => "boolean",
            FieldTypeKind::Bytes => "Uint8Array",
            FieldTypeKind::Text => "string",
        };
        let ty = if f.nullable {
            format!("{base} | null")
        } else {
            base.to_string()
        };
        out.push_str(&format!("  {}: {ty};\n", to_camel_case(&f.name)));
    }
    out.push_str("}\n");
    out
}

fn render_json_schema(name: &str, fields: &[FieldSpec]) -> String {
    let mut out = format!(
        "{{\n  \"$schema\": \"https://json-schema.org/draft/2020-12/schema\",\n  \"title\": \"{name}\",\n  \"type\": \"object\",\n  \"properties\": {{\n"
    );
    let mut required = Vec::new();
    for (i, f) in fields.iter().enumerate() {
        if !f.nullable {
            required.push(format!("\"{}\"", f.name));
        }
        let jty = match f.kind {
            FieldTypeKind::Int64 => "integer",
            FieldTypeKind::Float64 => "number",
            FieldTypeKind::Bool => "boolean",
            FieldTypeKind::Bytes | FieldTypeKind::Text => "string",
        };
        let comma = if i + 1 == fields.len() { "" } else { "," };
        let ty_val = if f.nullable {
            format!("[\"{jty}\", \"null\"]")
        } else {
            format!("\"{jty}\"")
        };
        out.push_str(&format!("    \"{}\": {{ \"type\": {ty_val} }}{comma}\n", f.name));
    }
    out.push_str("  },\n");
    out.push_str(&format!("  \"required\": [{}]\n}}\n", required.join(", ")));
    out
}

fn to_pascal_case(s: &str) -> String {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
            }
        })
        .collect()
}

fn to_camel_case(s: &str) -> String {
    let pascal = to_pascal_case(s);
    let mut chars = pascal.chars();
    match chars.next() {
        None => "col".into(),
        Some(first) => first.to_ascii_lowercase().to_string() + chars.as_str(),
    }
}

fn to_snake_case(s: &str) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() && i > 0 && !out.ends_with('_') {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    if out.is_empty() { "field".into() } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_csharp_rust_ts_and_json_schema_models() {
        let schema = TableSchemaInfo {
            schema: "dbo".into(),
            name: "Invoices".into(),
            columns: vec![
                TableColumnInfo {
                    name: "Id".into(),
                    sql_type: "INT".into(),
                    nullable: false,
                    is_primary_key: true,
                    default_expr: None,
                },
                TableColumnInfo {
                    name: "TotalAmount".into(),
                    sql_type: "DECIMAL(18,2)".into(),
                    nullable: true,
                    is_primary_key: false,
                    default_expr: None,
                },
            ],
            indexes: vec![],
            foreign_keys: vec![],
        };
        assert!(generate_model_from_table(&schema, ModelLang::CSharp).contains("long Id,"));
        assert!(generate_model_from_table(&schema, ModelLang::Rust).contains("pub total_amount: Option<f64>"));
        assert!(generate_model_from_table(&schema, ModelLang::TypeScript).contains("totalAmount: number | null;"));
        assert!(generate_model_from_table(&schema, ModelLang::JsonSchema).contains("\"required\": [\"Id\"]"));
    }
}
