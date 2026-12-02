use crate::catalog::TableSchemaInfo;

impl TableSchemaInfo {
    /// Generates a `CREATE TABLE` DDL statement plus secondary `CREATE INDEX` statements.
    pub fn build_create_table_sql(&self, dialect_mssql: bool) -> String {
        let target = qualified_table(&self.schema, &self.name, dialect_mssql);
        let mut defs: Vec<String> = self
            .columns
            .iter()
            .map(|c| {
                let col_name = quote_ident(&c.name, dialect_mssql);
                let null_str = if c.nullable { "NULL" } else { "NOT NULL" };
                let default_str = c
                    .default_expr
                    .as_deref()
                    .map(str::trim)
                    .filter(|d| !d.is_empty())
                    .map(|d| format!(" DEFAULT {d}"))
                    .unwrap_or_default();
                format!("    {col_name} {} {null_str}{default_str}", c.sql_type)
            })
            .collect();

        let pk_cols: Vec<String> = self
            .columns
            .iter()
            .filter(|c| c.is_primary_key)
            .map(|c| quote_ident(&c.name, dialect_mssql))
            .collect();
        if !pk_cols.is_empty() {
            let pk_name = quote_ident(&format!("PK_{}", self.name), dialect_mssql);
            defs.push(format!(
                "    CONSTRAINT {pk_name} PRIMARY KEY ({})",
                pk_cols.join(", ")
            ));
        }

        let mut out = format!("CREATE TABLE {target} (\n{}\n);", defs.join(",\n"));
        for ix in self.indexes.iter().filter(|ix| !ix.is_primary_key && !ix.columns.is_empty()) {
            let unique = if ix.is_unique { "UNIQUE " } else { "" };
            let ix_name = quote_ident(&ix.name, dialect_mssql);
            let cols = ix
                .columns
                .iter()
                .map(|c| quote_ident(c, dialect_mssql))
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!("\nCREATE {unique}INDEX {ix_name} ON {target} ({cols});"));
        }
        out
    }

    /// Generates an `INSERT INTO` parameter template from the table's columns.
    pub fn build_insert_template_sql(&self, dialect_mssql: bool) -> String {
        let target = qualified_table(&self.schema, &self.name, dialect_mssql);
        let cols = self
            .columns
            .iter()
            .map(|c| quote_ident(&c.name, dialect_mssql))
            .collect::<Vec<_>>()
            .join(", ");
        let vals = self
            .columns
            .iter()
            .map(|c| param_placeholder(&c.name, dialect_mssql))
            .collect::<Vec<_>>()
            .join(", ");
        format!("INSERT INTO {target} ({cols})\nVALUES ({vals});")
    }

    /// Generates an `UPDATE` parameter template anchored on primary-key columns when present.
    pub fn build_update_template_sql(&self, dialect_mssql: bool) -> String {
        let target = qualified_table(&self.schema, &self.name, dialect_mssql);
        let mut set_cols: Vec<String> = self
            .columns
            .iter()
            .filter(|c| !c.is_primary_key)
            .map(|c| {
                format!(
                    "    {} = {}",
                    quote_ident(&c.name, dialect_mssql),
                    param_placeholder(&c.name, dialect_mssql)
                )
            })
            .collect();
        if set_cols.is_empty() {
            set_cols = self
                .columns
                .iter()
                .map(|c| {
                    format!(
                        "    {} = {}",
                        quote_ident(&c.name, dialect_mssql),
                        param_placeholder(&c.name, dialect_mssql)
                    )
                })
                .collect();
        }
        let where_clause = self.build_pk_where_clause(dialect_mssql);
        format!("UPDATE {target}\nSET\n{}\nWHERE {where_clause};", set_cols.join(",\n"))
    }

    /// Generates a `DELETE FROM` parameter template anchored on primary-key columns when present.
    pub fn build_delete_template_sql(&self, dialect_mssql: bool) -> String {
        let target = qualified_table(&self.schema, &self.name, dialect_mssql);
        let where_clause = self.build_pk_where_clause(dialect_mssql);
        format!("DELETE FROM {target}\nWHERE {where_clause};")
    }

    fn build_pk_where_clause(&self, dialect_mssql: bool) -> String {
        let preds: Vec<String> = self
            .columns
            .iter()
            .filter(|c| c.is_primary_key)
            .map(|c| {
                format!(
                    "{} = {}",
                    quote_ident(&c.name, dialect_mssql),
                    param_placeholder(&c.name, dialect_mssql)
                )
            })
            .collect();
        if preds.is_empty() {
            "1 = 0 /* add condition */".to_string()
        } else {
            preds.join(" AND ")
        }
    }
}

pub(crate) fn qualified_table(schema: &str, name: &str, dialect_mssql: bool) -> String {
    if dialect_mssql {
        format!(
            "{}.{}",
            quote_ident(schema, true),
            quote_ident(name, true)
        )
    } else {
        quote_ident(name, false)
    }
}

pub(crate) fn quote_ident(name: &str, dialect_mssql: bool) -> String {
    if dialect_mssql {
        format!("[{}]", name.replace(']', "]]"))
    } else {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

fn param_placeholder(name: &str, dialect_mssql: bool) -> String {
    let prefix = if dialect_mssql { '@' } else { ':' };
    let clean: String = name
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() || ch == '_' { ch } else { '_' })
        .collect();
    format!("{prefix}{clean}")
}

#[cfg(test)]
mod tests {
    use crate::catalog::{TableColumnInfo, TableIndexInfo, TableSchemaInfo};

    fn sample_schema_with_pk() -> TableSchemaInfo {
        TableSchemaInfo {
            schema: "dbo".into(),
            name: "Orders".into(),
            columns: vec![
                TableColumnInfo {
                    name: "Id".into(),
                    sql_type: "INT".into(),
                    nullable: false,
                    is_primary_key: true,
                    default_expr: None,
                },
                TableColumnInfo {
                    name: "Code".into(),
                    sql_type: "NVARCHAR(32)".into(),
                    nullable: false,
                    is_primary_key: false,
                    default_expr: Some("''".into()),
                },
                TableColumnInfo {
                    name: "Note".into(),
                    sql_type: "NVARCHAR(200)".into(),
                    nullable: true,
                    is_primary_key: false,
                    default_expr: None,
                },
            ],
            indexes: vec![
                TableIndexInfo {
                    name: "PK_Orders".into(),
                    is_unique: true,
                    is_primary_key: true,
                    columns: vec!["Id".into()],
                },
                TableIndexInfo {
                    name: "UX_Orders_Code".into(),
                    is_unique: true,
                    is_primary_key: false,
                    columns: vec!["Code".into()],
                },
            ],
            foreign_keys: vec![],
        }
    }

    #[test]
    fn generates_create_table_and_crud_templates_for_mssql_and_sqlite() {
        let info = sample_schema_with_pk();

        let ddl_ms = info.build_create_table_sql(true);
        assert!(ddl_ms.contains("CREATE TABLE [dbo].[Orders] ("));
        assert!(ddl_ms.contains("[Code] NVARCHAR(32) NOT NULL DEFAULT ''"));
        assert!(ddl_ms.contains("CONSTRAINT [PK_Orders] PRIMARY KEY ([Id])"));
        assert!(ddl_ms.contains("CREATE UNIQUE INDEX [UX_Orders_Code] ON [dbo].[Orders] ([Code]);"));

        assert_eq!(
            info.build_insert_template_sql(true),
            "INSERT INTO [dbo].[Orders] ([Id], [Code], [Note])\nVALUES (@Id, @Code, @Note);"
        );
        assert_eq!(
            info.build_update_template_sql(true),
            "UPDATE [dbo].[Orders]\nSET\n    [Code] = @Code,\n    [Note] = @Note\nWHERE [Id] = @Id;"
        );
        assert_eq!(
            info.build_delete_template_sql(false),
            "DELETE FROM \"Orders\"\nWHERE \"Id\" = :Id;"
        );
    }

    #[test]
    fn falls_back_to_safe_where_guard_when_table_has_no_pk() {
        let info = TableSchemaInfo {
            schema: "main".into(),
            name: "AuditLog".into(),
            columns: vec![TableColumnInfo {
                name: "Message".into(),
                sql_type: "TEXT".into(),
                nullable: true,
                is_primary_key: false,
                default_expr: None,
            }],
            indexes: vec![],
            foreign_keys: vec![],
        };
        assert!(info.build_update_template_sql(false).contains("WHERE 1 = 0 /* add condition */"));
        assert!(info.build_delete_template_sql(true).contains("WHERE 1 = 0 /* add condition */"));
    }
}
