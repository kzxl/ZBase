use crate::schema::escape_mysql_literal;
use crate::session::MysqlSession;
use zbase_core::{
    DbError, ObjectDependency, ProgrammableExt, ProgrammableKind, ProgrammableObject,
};

impl ProgrammableExt for MysqlSession {
    fn list_programmables(&self) -> Result<Vec<ProgrammableObject>, DbError> {
        let sql = "SELECT TABLE_SCHEMA, TABLE_NAME, 'VIEW' AS kind,
                          CONCAT('CREATE OR REPLACE VIEW `', TABLE_SCHEMA, '`.`', TABLE_NAME, '` AS\n', COALESCE(VIEW_DEFINITION, '')) AS def
                   FROM information_schema.views
                   WHERE TABLE_SCHEMA NOT IN ('mysql', 'information_schema', 'performance_schema', 'sys')
                   UNION ALL
                   SELECT ROUTINE_SCHEMA, ROUTINE_NAME, ROUTINE_TYPE AS kind,
                          COALESCE(ROUTINE_DEFINITION, '') AS def
                   FROM information_schema.routines
                   WHERE ROUTINE_SCHEMA NOT IN ('mysql', 'information_schema', 'performance_schema', 'sys')
                   ORDER BY 1, 2;";
        let sets = self.run_raw_query(sql, 0)?;
        let Some((rs, _)) = sets.first() else {
            return Ok(Vec::new());
        };
        let mut objs = Vec::with_capacity(rs.row_count());
        for r in 0..rs.row_count() {
            let kind_str = rs.format_cell(r, 2);
            let kind = match kind_str.as_ref() {
                "VIEW" => ProgrammableKind::View,
                "PROCEDURE" => ProgrammableKind::Procedure,
                _ => ProgrammableKind::Function,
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
        let sch = escape_mysql_literal(schema);
        let nm = escape_mysql_literal(name);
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
