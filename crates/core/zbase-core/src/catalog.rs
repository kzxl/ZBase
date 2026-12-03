use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DbKind {
    Mssql,
    Sqlite,
    Postgres,
    Mysql,
    Mongo,
}

impl DbKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mssql => "mssql",
            Self::Sqlite => "sqlite",
            Self::Postgres => "postgres",
            Self::Mysql => "mysql",
            Self::Mongo => "mongo",
        }
    }

    pub fn default_port(self) -> u16 {
        match self {
            Self::Mssql => 1433,
            Self::Postgres => 5432,
            Self::Mysql => 3306,
            Self::Mongo => 27017,
            Self::Sqlite => 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnvTier {
    Dev,
    Staging,
    Prod,
}

impl EnvTier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dev => "DEV",
            Self::Staging => "STAGING",
            Self::Prod => "PROD",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CatalogNodeKind {
    Database,
    Schema,
    Folder,
    Table,
    View,
    Procedure,
    Function,
    Trigger,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogNode {
    pub id: String,
    pub parent_id: Option<String>,
    pub label: String,
    pub kind: CatalogNodeKind,
    pub has_children: bool,
    pub badge: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParameterDirection {
    In,
    Out,
    InOut,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParameterDef {
    pub name: String,
    pub sql_type: String,
    pub direction: ParameterDirection,
    pub has_default: bool,
    pub default_expr: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProgrammableKind {
    Procedure,
    View,
    Function,
    Trigger,
}

impl ProgrammableKind {
    pub fn dir_name(self) -> &'static str {
        match self {
            Self::Procedure => "procedures",
            Self::View => "views",
            Self::Function => "functions",
            Self::Trigger => "triggers",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Procedure => "PROCEDURE",
            Self::View => "VIEW",
            Self::Function => "FUNCTION",
            Self::Trigger => "TRIGGER",
        }
    }

    pub fn from_str_name(s: &str) -> Option<Self> {
        match s.to_ascii_uppercase().as_str() {
            "PROCEDURE" | "P" => Some(Self::Procedure),
            "VIEW" | "V" => Some(Self::View),
            "FUNCTION" | "FN" | "IF" | "TF" => Some(Self::Function),
            "TRIGGER" | "TR" => Some(Self::Trigger),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgrammableObject {
    pub schema: String,
    pub name: String,
    pub kind: ProgrammableKind,
    pub definition: String,
    pub parameters: Vec<ParameterDef>,
}

impl ProgrammableObject {
    pub fn key(&self) -> String {
        format!("{}.{}", self.schema, self.name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectDependency {
    pub caller_key: String,
    pub callee_key: String,
    pub relation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableColumnInfo {
    pub name: String,
    pub sql_type: String,
    pub nullable: bool,
    pub is_primary_key: bool,
    pub default_expr: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableIndexInfo {
    pub name: String,
    pub is_unique: bool,
    pub is_primary_key: bool,
    pub columns: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableForeignKeyInfo {
    pub name: String,
    pub column: String,
    pub ref_schema: String,
    pub ref_table: String,
    pub ref_column: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableSchemaInfo {
    pub schema: String,
    pub name: String,
    pub columns: Vec<TableColumnInfo>,
    pub indexes: Vec<TableIndexInfo>,
    #[serde(default)]
    pub foreign_keys: Vec<TableForeignKeyInfo>,
}

impl TableSchemaInfo {
    pub fn key(&self) -> String {
        format!("{}.{}", self.schema, self.name)
    }

    pub fn column_list_sql(&self, dialect_mssql: bool) -> String {
        self.columns
            .iter()
            .map(|c| quote_ident(&c.name, dialect_mssql))
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn build_select_sql(&self, dialect_mssql: bool, limit: usize) -> String {
        let cols_block = if self.columns.is_empty() {
            "    *".to_string()
        } else {
            self.columns
                .iter()
                .map(|c| format!("    {}", quote_ident(&c.name, dialect_mssql)))
                .collect::<Vec<_>>()
                .join(",\n")
        };

        if dialect_mssql {
            let schema = quote_ident(&self.schema, true);
            let table = quote_ident(&self.name, true);
            format!("SELECT TOP {limit}\n{cols_block}\nFROM {schema}.{table};")
        } else {
            let table = quote_ident(&self.name, false);
            format!("SELECT\n{cols_block}\nFROM {table}\nLIMIT {limit};")
        }
    }
}

fn quote_ident(name: &str, dialect_mssql: bool) -> String {
    if dialect_mssql {
        format!("[{}]", name.replace(']', "]]"))
    } else {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_column_lists_and_select_sql_for_mssql_and_sqlite() {
        let info = TableSchemaInfo {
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
                    name: "Code".into(),
                    sql_type: "NVARCHAR(32)".into(),
                    nullable: true,
                    is_primary_key: false,
                    default_expr: None,
                },
            ],
            indexes: vec![],
            foreign_keys: vec![],
        };

        assert_eq!(info.key(), "dbo.Invoices");
        assert_eq!(info.column_list_sql(true), "[Id], [Code]");
        assert_eq!(info.column_list_sql(false), "\"Id\", \"Code\"");
        assert_eq!(
            info.build_select_sql(true, 100),
            "SELECT TOP 100\n    [Id],\n    [Code]\nFROM [dbo].[Invoices];"
        );
        assert_eq!(
            info.build_select_sql(false, 100),
            "SELECT\n    \"Id\",\n    \"Code\"\nFROM \"Invoices\"\nLIMIT 100;"
        );
    }
}
