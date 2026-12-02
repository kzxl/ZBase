use crate::schema::escape_pg_literal;
use crate::session::PostgresSession;
use zbase_core::{
    DbError, ObjectDependency, ProgrammableExt, ProgrammableKind, ProgrammableObject,
};

impl ProgrammableExt for PostgresSession {
    fn list_programmables(&self) -> Result<Vec<ProgrammableObject>, DbError> {
        let sql = "SELECT table_schema, table_name, 'VIEW' AS kind,
                          'CREATE OR REPLACE VIEW \"' || table_schema || '\".\"' || table_name || '\" AS\n' || COALESCE(view_definition, '') AS def
                   FROM information_schema.views
                   WHERE table_schema NOT IN ('pg_catalog', 'information_schema')
                   UNION ALL
                   SELECT n.nspname, p.proname, 'FUNCTION' AS kind,
                          COALESCE(pg_catalog.pg_get_functiondef(p.oid), '') AS def
                   FROM pg_catalog.pg_proc p
                   INNER JOIN pg_catalog.pg_namespace n ON n.oid = p.pronamespace
                   WHERE n.nspname NOT IN ('pg_catalog', 'information_schema')
                   ORDER BY 1, 2;";
        let sets = self.run_raw_query(sql, 0)?;
        let Some((rs, _)) = sets.first() else {
            return Ok(Vec::new());
        };
        let mut objs = Vec::with_capacity(rs.row_count());
        for r in 0..rs.row_count() {
            let kind_str = rs.format_cell(r, 2);
            let kind = if kind_str == "VIEW" {
                ProgrammableKind::View
            } else {
                ProgrammableKind::Function
            };
            objs.push(ProgrammableObject {
                schema: rs.format_cell(r, 0).into_owned(),
                name: rs.format_cell(r, 1).into_owned(),
                kind,
                definition: rs.format_cell(r, 3).into_owned(),
                parameters: Vec::new(),
            });
        }
        Ok(objs)
    }

    fn get_definition(&self, schema: &str, name: &str) -> Result<ProgrammableObject, DbError> {
        let sch = escape_pg_literal(schema);
        let nm = escape_pg_literal(name);
        self.list_programmables()?
            .into_iter()
            .find(|p| p.schema.eq_ignore_ascii_case(&sch) && p.name.eq_ignore_ascii_case(&nm))
            .ok_or_else(|| DbError::Query(format!("programmable '{schema}.{name}' not found")))
    }

    fn get_dependencies(&self) -> Result<Vec<ObjectDependency>, DbError> {
        Ok(Vec::new())
    }

    fn build_deploy_sql(&self, _kind: ProgrammableKind, definition: &str) -> String {
        definition.to_string()
    }
}
