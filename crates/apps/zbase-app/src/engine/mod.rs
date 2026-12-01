use std::sync::Arc;
use zbase_catalog::{CatalogIndex, SearchHit};
use zbase_core::{
    CatalogNode, ConnectionProfile, DbDriver, DbError, DbSession, ObjectDependency, ParameterDef,
    ParameterDirection, ProgrammableKind, ProgrammableObject, QueryOutput,
};
use zbase_git::unified_diff;
use zbase_mssql::{build_exec_script, ParamValue};
use zbase_sqlite::SqliteDriver;
use zero_concurrency::GenerationGate;

/// Headless workbench service bridge connecting `zbase-app` to core drivers, FTS5 catalog, and Git diff.
pub struct WorkbenchEngine {
    session: Option<Box<dyn DbSession>>,
    catalog: Option<CatalogIndex>,
    demo_sps: Vec<ProgrammableObject>,
    pub search_gate: Arc<GenerationGate>,
}

impl Default for WorkbenchEngine {
    fn default() -> Self {
        Self {
            session: None,
            catalog: None,
            demo_sps: sample_mssql_sps(),
            search_gate: Arc::new(GenerationGate::new()),
        }
    }
}

impl WorkbenchEngine {
    pub fn bootstrap_demo(&mut self) -> Result<Vec<CatalogNode>, DbError> {
        let profile = ConnectionProfile::sqlite_memory("ERP_DEV (Sample)");
        let session = SqliteDriver.connect(&profile)?;
        session.execute(
            "CREATE TABLE Invoices (Id INTEGER PRIMARY KEY, Code TEXT, Branch TEXT, Amount REAL, Status TEXT);
             INSERT INTO Invoices VALUES
               (1, 'INV-2026-001', 'HCM-01', 1450.00, 'POSTED'),
               (2, 'INV-2026-002', 'HN-02', 820.50, 'PENDING'),
               (3, 'INV-2026-003', 'HCM-01', 3190.25, 'POSTED'),
               (4, 'INV-2026-004', 'DN-01', 540.00, 'DRAFT');
             CREATE TABLE StockLedger (Id INTEGER PRIMARY KEY, InvoiceId INTEGER, Sku TEXT, Qty INTEGER);
             INSERT INTO StockLedger VALUES
               (10, 1, 'SKU-SERVO-A1', -4),
               (11, 3, 'SKU-PLC-M4', -2);
             CREATE VIEW vw_PostedInvoices AS SELECT Id, Code, Branch, Amount FROM Invoices WHERE Status = 'POSTED';",
        )?;

        let catalog = CatalogIndex::open_in_memory()?;
        for sp in &self.demo_sps {
            catalog.upsert_object(sp)?;
        }
        catalog.replace_dependencies(&sample_dependencies())?;

        let mut nodes = session.list_nodes(None)?;
        for folder in ["folder:tables", "folder:views"] {
            nodes.extend(session.list_nodes(Some(folder))?);
        }

        self.session = Some(session);
        self.catalog = Some(catalog);
        Ok(nodes)
    }

    pub fn execute_sql(&self, sql: &str) -> Result<QueryOutput, DbError> {
        let Some(ref session) = self.session else {
            return Err(DbError::Connection("no active database session".into()));
        };
        session.execute(sql)
    }

    pub fn search_catalog(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>, DbError> {
        let Some(ref catalog) = self.catalog else {
            return Ok(Vec::new());
        };
        catalog.search(query, limit)
    }

    pub fn dependencies_for(&self, key: &str) -> (Vec<ObjectDependency>, Vec<ObjectDependency>) {
        let Some(ref catalog) = self.catalog else {
            return (Vec::new(), Vec::new());
        };
        let uses = catalog.uses(key).unwrap_or_default();
        let used_by = catalog.used_by(key).unwrap_or_default();
        (uses, used_by)
    }

    pub fn sample_sp(&self, index: usize) -> Option<&ProgrammableObject> {
        self.demo_sps.get(index)
    }

    pub fn sample_sp_exec_preview(&self, index: usize, dry_run: bool) -> String {
        let Some(sp) = self.demo_sps.get(index) else {
            return String::new();
        };
        let params: Vec<ParamValue> = sp
            .parameters
            .iter()
            .map(|p| ParamValue {
                def: p.clone(),
                value_sql: p.default_expr.clone().or_else(|| Some("1".into())),
            })
            .collect();
        build_exec_script(&sp.schema, &sp.name, &params, dry_run)
    }

    pub fn sample_git_diff(&self) -> String {
        let Some(sp) = self.demo_sps.first() else {
            return String::new();
        };
        let modified = format!(
            "{}\n    -- Hotfix: enforce warehouse lock\n",
            sp.definition.trim_end()
        );
        unified_diff(
            "git/dbo.usp_PostInvoice.sql",
            &sp.definition,
            "db/dbo.usp_PostInvoice.sql",
            &modified,
        )
    }
}

fn sample_mssql_sps() -> Vec<ProgrammableObject> {
    vec![
        ProgrammableObject {
            schema: "dbo".into(),
            name: "usp_PostInvoice".into(),
            kind: ProgrammableKind::Procedure,
            definition: "CREATE PROCEDURE dbo.usp_PostInvoice\n    @InvoiceId INT,\n    @OutStatus NVARCHAR(64) OUTPUT\nAS\nBEGIN\n    INSERT INTO dbo.StockLedger (InvoiceId, Qty)\n    SELECT Id, Qty FROM dbo.InvoiceLines WHERE InvoiceId = @InvoiceId;\n    SET @OutStatus = N'POSTED';\nEND;\n".into(),
            parameters: vec![
                ParameterDef {
                    name: "@InvoiceId".into(),
                    sql_type: "INT".into(),
                    direction: ParameterDirection::In,
                    has_default: false,
                    default_expr: Some("1001".into()),
                },
                ParameterDef {
                    name: "@OutStatus".into(),
                    sql_type: "NVARCHAR(64)".into(),
                    direction: ParameterDirection::Out,
                    has_default: false,
                    default_expr: None,
                },
            ],
        },
        ProgrammableObject {
            schema: "dbo".into(),
            name: "vw_PostedInvoices".into(),
            kind: ProgrammableKind::View,
            definition: "CREATE VIEW dbo.vw_PostedInvoices AS\nSELECT Id, Code, Branch, Amount FROM dbo.Invoices WHERE Status = 'POSTED';\n".into(),
            parameters: Vec::new(),
        },
    ]
}

fn sample_dependencies() -> Vec<ObjectDependency> {
    vec![
        ObjectDependency {
            caller_key: "dbo.usp_PostInvoice".into(),
            callee_key: "dbo.StockLedger".into(),
            relation: "WRITE".into(),
        },
        ObjectDependency {
            caller_key: "dbo.usp_PostInvoice".into(),
            callee_key: "dbo.InvoiceLines".into(),
            relation: "READ".into(),
        },
        ObjectDependency {
            caller_key: "dbo.vw_PostedInvoices".into(),
            callee_key: "dbo.Invoices".into(),
            relation: "READ".into(),
        },
    ]
}
