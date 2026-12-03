use super::*;

#[test]
fn formats_select_join_where_order_by_and_is_idempotent() {
    let raw = "select o.id, coalesce(o.note, 'n/a') as note, count(*) as total from dbo.orders o inner join dbo.customers c on c.id = o.customer_id where o.status = 'select from where' and o.total >= 100 group by o.id, o.note order by o.id desc;";
    let opts = FormatOptions::default();
    let formatted = format_sql(raw, SqlDialectKind::TSql, &opts);
    let expected = "\
SELECT
    o.id,
    COALESCE(o.note, 'n/a') AS note,
    COUNT(*) AS total
FROM dbo.orders o
INNER JOIN dbo.customers c ON c.id = o.customer_id
WHERE o.status = 'select from where'
    AND o.total >= 100
GROUP BY o.id, o.note
ORDER BY o.id DESC;";
    assert_eq!(formatted, expected);
    assert_eq!(format_sql(&formatted, SqlDialectKind::TSql, &opts), formatted);
}

#[test]
fn preserves_comments_brackets_strings_and_tsql_blocks() {
    let raw = "begin tran\nselect top 10 [select], \"from\", @UserId from [dbo].[Users] -- select comment\nwhere id in (1, 2)\ngo\nbegin\nupdate dbo.Logs set msg = 'it''s ok /* not comment */' where id = -1;\nend";
    let opts = FormatOptions::default();
    let formatted = format_sql(raw, SqlDialectKind::TSql, &opts);
    assert!(formatted.contains("BEGIN TRAN"));
    assert!(formatted.contains("SELECT TOP 10\n    [select],\n    \"from\",\n    @UserId"));
    assert!(formatted.contains("-- select comment"));
    assert!(formatted.contains("\nGO\n"));
    assert!(formatted.contains("BEGIN\n    UPDATE dbo.Logs"));
    assert!(formatted.contains("'it''s ok /* not comment */'"));
    assert!(formatted.contains("= -1;"));
    assert_eq!(format_sql(&formatted, SqlDialectKind::TSql, &opts), formatted);
}

#[test]
fn supports_case_end_inline_and_custom_options() {
    let raw = "select id, case when active = 1 then 'yes' else 'no' end as flag from users limit 5";
    let opts = FormatOptions {
        indent_spaces: 2,
        uppercase_keywords: false,
    };
    let formatted = format_sql(raw, SqlDialectKind::Sqlite, &opts);
    assert_eq!(
        formatted,
        "select\n  id,\n  case when active = 1 then 'yes' else 'no' end as flag\nfrom users\nlimit 5"
    );
    assert_eq!(format_sql(&formatted, SqlDialectKind::Sqlite, &opts), formatted);
    assert_eq!(format_sql("   \n\t ", SqlDialectKind::Sqlite, &opts), "");
}

#[test]
fn formats_vietnamese_quoted_and_unquoted_text_without_panicking() {
    let opts = FormatOptions::default();
    let quoted = format_sql("select 'Tiếng Việt có dấu' as ghi_chu from hoa_don", SqlDialectKind::TSql, &opts);
    assert!(quoted.contains("'Tiếng Việt có dấu'"));

    let unquoted = format_sql("select tiếng_việt from bảng", SqlDialectKind::TSql, &opts);
    assert!(unquoted.contains("SELECT"));
    assert!(unquoted.contains("ế"));
    assert!(unquoted.contains("ả"));
}
