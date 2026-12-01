use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DbKind {
    Mssql,
    Sqlite,
    Postgres,
    Mysql,
}

impl DbKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mssql => "mssql",
            Self::Sqlite => "sqlite",
            Self::Postgres => "postgres",
            Self::Mysql => "mysql",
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
