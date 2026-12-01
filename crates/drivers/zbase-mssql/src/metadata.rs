/// Lists user tables ordered by schema and table name.
pub const SYS_TABLES_SQL: &str = "\
SELECT s.name AS schema_name, t.name AS table_name
FROM sys.tables t
INNER JOIN sys.schemas s ON t.schema_id = s.schema_id
WHERE t.is_ms_shipped = 0
ORDER BY s.name, t.name;";

/// Lists Stored Procedures, Views, Functions, and Triggers with full T-SQL definition.
pub const SYS_PROGRAMMABLES_SQL: &str = "\
SELECT s.name AS schema_name, o.name AS object_name, o.type AS object_type,
       COALESCE(m.definition, '') AS definition
FROM sys.objects o
INNER JOIN sys.schemas s ON o.schema_id = s.schema_id
LEFT JOIN sys.sql_modules m ON o.object_id = m.object_id
WHERE o.is_ms_shipped = 0
  AND o.type IN ('P', 'V', 'FN', 'IF', 'TF', 'TR')
ORDER BY o.type, s.name, o.name;";

/// Lists typed parameters and direction metadata for Stored Procedures and Functions.
pub const SYS_PARAMETERS_SQL: &str = "\
SELECT s.name AS schema_name, o.name AS object_name, p.parameter_id,
       p.name AS param_name, TYPE_NAME(p.user_type_id) AS sql_type,
       p.is_output, p.has_default_value
FROM sys.parameters p
INNER JOIN sys.objects o ON p.object_id = o.object_id
INNER JOIN sys.schemas s ON o.schema_id = s.schema_id
WHERE o.is_ms_shipped = 0 AND p.parameter_id > 0
ORDER BY s.name, o.name, p.parameter_id;";

/// Extracts cross-object dependency edges (`Uses` / `Used By`) from SQL Server expression metadata.
pub const SYS_DEPENDENCIES_SQL: &str = "\
SELECT CONCAT(cs.name, '.', co.name) AS caller_key,
       CONCAT(COALESCE(d.referenced_schema_name, 'dbo'), '.', d.referenced_entity_name) AS callee_key,
       CASE WHEN d.is_updated = 1 THEN 'WRITE' ELSE 'READ' END AS relation
FROM sys.sql_expression_dependencies d
INNER JOIN sys.objects co ON d.referencing_id = co.object_id
INNER JOIN sys.schemas cs ON co.schema_id = cs.schema_id
WHERE co.is_ms_shipped = 0
  AND d.referenced_entity_name IS NOT NULL;";
