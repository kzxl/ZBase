/// Reads the SQL Server product version string (safe across SQL Server 2008–2022+).
pub const SYS_SERVER_VERSION_SQL: &str = "\
SELECT CAST(SERVERPROPERTY('ProductVersion') AS NVARCHAR(64)) AS product_version;";

/// Lists online databases accessible on the SQL Server instance.
pub const SYS_DATABASES_SQL: &str = "\
SELECT name FROM sys.databases WHERE state = 0 ORDER BY name;";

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
       p.name AS param_name,
       CASE
           WHEN TYPE_NAME(p.user_type_id) IN ('nvarchar', 'nchar') THEN
               TYPE_NAME(p.user_type_id) + CASE WHEN p.max_length = -1 THEN '(MAX)' ELSE '(' + CAST(p.max_length / 2 AS VARCHAR(12)) + ')' END
           WHEN TYPE_NAME(p.user_type_id) IN ('varchar', 'char', 'varbinary', 'binary') THEN
               TYPE_NAME(p.user_type_id) + CASE WHEN p.max_length = -1 THEN '(MAX)' ELSE '(' + CAST(p.max_length AS VARCHAR(12)) + ')' END
           WHEN TYPE_NAME(p.user_type_id) IN ('decimal', 'numeric') THEN
               TYPE_NAME(p.user_type_id) + '(' + CAST(p.precision AS VARCHAR(12)) + ',' + CAST(p.scale AS VARCHAR(12)) + ')'
           ELSE TYPE_NAME(p.user_type_id)
       END AS sql_type,
       p.is_output, p.has_default_value
FROM sys.parameters p
INNER JOIN sys.objects o ON p.object_id = o.object_id
INNER JOIN sys.schemas s ON o.schema_id = s.schema_id
WHERE o.is_ms_shipped = 0 AND p.parameter_id > 0
ORDER BY s.name, o.name, p.parameter_id;";

/// Extracts cross-object dependency edges (`Uses` / `Used By`) from SQL Server expression metadata.
pub const SYS_DEPENDENCIES_SQL: &str = "\
SELECT DISTINCT
       cs.name + '.' + co.name AS caller_key,
       COALESCE(d.referenced_schema_name, 'dbo') + '.' + d.referenced_entity_name AS callee_key,
       CASE
           WHEN ro.type IN ('P', 'FN', 'IF', 'TF') THEN 'EXEC'
           WHEN ro.type IN ('U', 'V') THEN 'TABLE'
           WHEN d.is_caller_dependent = 1 THEN 'DYNAMIC'
           ELSE 'REF'
       END AS relation
FROM sys.sql_expression_dependencies d
INNER JOIN sys.objects co ON d.referencing_id = co.object_id
INNER JOIN sys.schemas cs ON co.schema_id = cs.schema_id
LEFT JOIN sys.objects ro ON d.referenced_id = ro.object_id
WHERE co.is_ms_shipped = 0
  AND d.referenced_entity_name IS NOT NULL;";
