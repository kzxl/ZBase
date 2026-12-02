use crate::catalog::{TableForeignKeyInfo, TableSchemaInfo};
use crate::ddl::{qualified_table, quote_ident};
use crate::import_data::quote_sql_string;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct ErTableNode {
    pub key: String,
    pub title: String,
    pub columns: Vec<(String, String, bool, bool)>,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErEdge {
    pub from_idx: usize,
    pub to_idx: usize,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ErDiagramModel {
    pub nodes: Vec<ErTableNode>,
    pub edges: Vec<ErEdge>,
    pub canvas_w: f32,
    pub canvas_h: f32,
}

/// Lays out inspected tables and resolves FK relationship connectors for GPU canvas rendering.
pub fn build_er_diagram(tables: &[TableSchemaInfo]) -> ErDiagramModel {
    let mut nodes = Vec::with_capacity(tables.len());
    let mut idx_by_key: HashMap<String, usize> = HashMap::new();
    let cols_per_row = 3usize;
    let card_w = 210.0f32;
    let gap_x = 44.0f32;
    let gap_y = 36.0f32;

    let mut cur_y = 18.0f32;
    let mut row_max_h = 0.0f32;
    let mut max_w = 500.0f32;

    for (i, tbl) in tables.iter().enumerate() {
        let grid_col = i % cols_per_row;
        if grid_col == 0 && i > 0 {
            cur_y += row_max_h + gap_y;
            row_max_h = 0.0;
        }
        let x = 18.0 + grid_col as f32 * (card_w + gap_x);
        let vis_cols: Vec<(String, String, bool, bool)> = tbl
            .columns
            .iter()
            .take(8)
            .map(|c| {
                let is_fk = tbl
                    .foreign_keys
                    .iter()
                    .any(|fk| fk.column.eq_ignore_ascii_case(&c.name));
                (c.name.clone(), c.sql_type.clone(), c.is_primary_key, is_fk)
            })
            .collect();
        let h = 34.0 + (vis_cols.len().max(1) as f32) * 18.0 + 10.0;
        row_max_h = row_max_h.max(h);
        max_w = max_w.max(x + card_w + 24.0);

        idx_by_key.insert(tbl.key().to_ascii_lowercase(), i);
        idx_by_key.entry(tbl.name.to_ascii_lowercase()).or_insert(i);
        nodes.push(ErTableNode {
            key: tbl.key(),
            title: tbl.name.clone(),
            columns: vis_cols,
            x,
            y: cur_y,
            w: card_w,
            h,
        });
    }

    let canvas_h = (cur_y + row_max_h + 24.0).max(260.0);
    let mut edges = Vec::new();
    for (from_idx, tbl) in tables.iter().enumerate() {
        for fk in &tbl.foreign_keys {
            let ref_full = format!("{}.{}", fk.ref_schema, fk.ref_table).to_ascii_lowercase();
            let target = idx_by_key
                .get(&ref_full)
                .or_else(|| idx_by_key.get(&fk.ref_table.to_ascii_lowercase()))
                .copied();
            if let Some(to_idx) = target {
                if to_idx != from_idx {
                    edges.push(ErEdge {
                        from_idx,
                        to_idx,
                        label: format!("{} -> {}", fk.column, fk.ref_column),
                    });
                }
            }
        }
    }

    ErDiagramModel {
        nodes,
        edges,
        canvas_w: max_w,
        canvas_h,
    }
}

/// Generates a Mermaid `erDiagram` document from table schemas and foreign keys.
pub fn export_mermaid_erd(tables: &[TableSchemaInfo]) -> String {
    let mut out = String::from("erDiagram\n");
    for tbl in tables {
        let name = mermaid_ident(&tbl.name);
        out.push_str(&format!("    {name} {{\n"));
        for col in &tbl.columns {
            let ty = mermaid_ident(&col.sql_type);
            let cname = mermaid_ident(&col.name);
            let tag = if col.is_primary_key {
                " PK"
            } else if tbl
                .foreign_keys
                .iter()
                .any(|fk| fk.column.eq_ignore_ascii_case(&col.name))
            {
                " FK"
            } else {
                ""
            };
            out.push_str(&format!("        {ty} {cname}{tag}\n"));
        }
        out.push_str("    }\n");
    }
    for tbl in tables {
        let from = mermaid_ident(&tbl.name);
        for fk in &tbl.foreign_keys {
            let to = mermaid_ident(&fk.ref_table);
            out.push_str(&format!("    {from} }}o--|| {to} : \"{}\"\n", fk.column));
        }
    }
    out
}

/// Builds a parameterized/escaped lookup query to jump straight to the referenced parent row.
pub fn build_fk_jump_sql(
    fk: &TableForeignKeyInfo,
    cell_value: &str,
    is_numeric: bool,
    dialect_mssql: bool,
) -> String {
    let table_q = qualified_table(&fk.ref_schema, &fk.ref_table, dialect_mssql);
    let col_q = quote_ident(&fk.ref_column, dialect_mssql);
    let rhs = if is_numeric && cell_value.trim().parse::<f64>().is_ok() {
        cell_value.trim().to_string()
    } else {
        quote_sql_string(cell_value, dialect_mssql)
    };
    if dialect_mssql {
        format!("SELECT TOP 50 * FROM {table_q} WHERE {col_q} = {rhs};")
    } else {
        format!("SELECT * FROM {table_q} WHERE {col_q} = {rhs} LIMIT 50;")
    }
}

fn mermaid_ident(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::TableColumnInfo;

    #[test]
    fn builds_er_graph_mermaid_and_fk_jump_sql() {
        let parent = TableSchemaInfo {
            schema: "main".into(),
            name: "Invoices".into(),
            columns: vec![TableColumnInfo {
                name: "Id".into(),
                sql_type: "INTEGER".into(),
                nullable: false,
                is_primary_key: true,
                default_expr: None,
            }],
            indexes: vec![],
            foreign_keys: vec![],
        };
        let child = TableSchemaInfo {
            schema: "main".into(),
            name: "StockLedger".into(),
            columns: vec![TableColumnInfo {
                name: "InvoiceId".into(),
                sql_type: "INTEGER".into(),
                nullable: false,
                is_primary_key: false,
                default_expr: None,
            }],
            indexes: vec![],
            foreign_keys: vec![TableForeignKeyInfo {
                name: "FK_Stock_Inv".into(),
                column: "InvoiceId".into(),
                ref_schema: "main".into(),
                ref_table: "Invoices".into(),
                ref_column: "Id".into(),
            }],
        };

        let diagram = build_er_diagram(&[parent.clone(), child.clone()]);
        assert_eq!(diagram.nodes.len(), 2);
        assert_eq!(diagram.edges.len(), 1);
        assert_eq!(diagram.edges[0].from_idx, 1);
        assert_eq!(diagram.edges[0].to_idx, 0);

        let mmd = export_mermaid_erd(&[parent, child.clone()]);
        assert!(mmd.starts_with("erDiagram\n"));
        assert!(mmd.contains("StockLedger }o--|| Invoices : \"InvoiceId\""));

        let jump = build_fk_jump_sql(&child.foreign_keys[0], "42", true, false);
        assert_eq!(jump, "SELECT * FROM \"Invoices\" WHERE \"Id\" = 42 LIMIT 50;");
    }
}
