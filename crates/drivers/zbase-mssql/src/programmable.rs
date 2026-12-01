use crate::metadata::{SYS_DEPENDENCIES_SQL, SYS_PARAMETERS_SQL, SYS_PROGRAMMABLES_SQL};
use crate::session::MssqlSession;
use crate::sp_runner::{build_deploy_script, supports_create_or_alter};
use std::collections::HashMap;
use zbase_core::{
    DbError, ObjectDependency, ParameterDef, ParameterDirection, ProgrammableExt,
    ProgrammableKind, ProgrammableObject,
};

impl ProgrammableExt for MssqlSession {
    fn list_programmables(&self) -> Result<Vec<ProgrammableObject>, DbError> {
        let mut param_map: HashMap<String, Vec<ParameterDef>> = HashMap::new();
        if let Some((param_rs, _)) = self.run_raw_query(SYS_PARAMETERS_SQL, 0)?.first() {
            for r in 0..param_rs.row_count() {
                let schema = param_rs.format_cell(r, 0).into_owned();
                let obj_name = param_rs.format_cell(r, 1).into_owned();
                let p_name = param_rs.format_cell(r, 3).into_owned();
                let sql_type = param_rs.format_cell(r, 4).into_owned();
                let is_output = param_rs.format_cell(r, 5) == "true";
                let has_default = param_rs.format_cell(r, 6) == "true";
                param_map
                    .entry(format!("{schema}.{obj_name}"))
                    .or_default()
                    .push(ParameterDef {
                        name: p_name,
                        sql_type,
                        direction: if is_output {
                            ParameterDirection::InOut
                        } else {
                            ParameterDirection::In
                        },
                        has_default,
                        default_expr: None,
                    });
            }
        }

        let sets = self.run_raw_query(SYS_PROGRAMMABLES_SQL, 0)?;
        let Some((rs, _)) = sets.first() else {
            return Ok(Vec::new());
        };

        let mut out = Vec::with_capacity(rs.row_count());
        for r in 0..rs.row_count() {
            let schema = rs.format_cell(r, 0).into_owned();
            let name = rs.format_cell(r, 1).into_owned();
            let kind_raw = rs.format_cell(r, 2);
            let kind = ProgrammableKind::from_str_name(kind_raw.trim())
                .unwrap_or(ProgrammableKind::Procedure);
            let definition = rs.format_cell(r, 3).into_owned();
            let key = format!("{schema}.{name}");
            let parameters = param_map.remove(&key).unwrap_or_default();
            out.push(ProgrammableObject {
                schema,
                name,
                kind,
                definition,
                parameters,
            });
        }
        Ok(out)
    }

    fn get_definition(&self, schema: &str, name: &str) -> Result<ProgrammableObject, DbError> {
        self.list_programmables()?
            .into_iter()
            .find(|p| p.schema.eq_ignore_ascii_case(schema) && p.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| DbError::Query(format!("programmable '{schema}.{name}' not found")))
    }

    fn get_dependencies(&self) -> Result<Vec<ObjectDependency>, DbError> {
        let sets = self.run_raw_query(SYS_DEPENDENCIES_SQL, 0)?;
        let Some((rs, _)) = sets.first() else {
            return Ok(Vec::new());
        };
        let mut out = Vec::with_capacity(rs.row_count());
        for r in 0..rs.row_count() {
            out.push(ObjectDependency {
                caller_key: rs.format_cell(r, 0).into_owned(),
                callee_key: rs.format_cell(r, 1).into_owned(),
                relation: rs.format_cell(r, 2).into_owned(),
            });
        }
        Ok(out)
    }

    fn build_deploy_sql(&self, _kind: ProgrammableKind, definition: &str) -> String {
        build_deploy_script(definition, supports_create_or_alter(self.server_version()))
    }
}
