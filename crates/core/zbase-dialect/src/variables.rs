use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BenchmarkStats {
    pub runs: usize,
    pub samples_ms: Vec<f32>,
    pub min_ms: f64,
    pub avg_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
}

/// Computes latency percentiles (`min`, `avg`, `p50`, `p95`, `max`) for benchmark runs.
pub fn compute_benchmark_stats(samples_ms: &[f64]) -> BenchmarkStats {
    if samples_ms.is_empty() {
        return BenchmarkStats::default();
    }
    let mut sorted = samples_ms.to_vec();
    sorted.sort_by(f64::total_cmp);
    let len = sorted.len();
    let sum: f64 = sorted.iter().sum();
    let p50_idx = (((len - 1) as f64) * 0.50).round() as usize;
    let p95_idx = (((len - 1) as f64) * 0.95).round() as usize;
    BenchmarkStats {
        runs: len,
        samples_ms: samples_ms.iter().map(|&v| v as f32).collect(),
        min_ms: sorted[0],
        avg_ms: sum / len as f64,
        p50_ms: sorted[p50_idx.min(len - 1)],
        p95_ms: sorted[p95_idx.min(len - 1)],
        max_ms: sorted[len - 1],
    }
}

/// Extracts unique SQL parameters (`@var`, `:var`, `{{var}}`) outside strings and comments.
pub fn extract_sql_variables(sql: &str) -> Vec<String> {
    let mut vars = Vec::new();
    for (_, _, token) in find_var_spans(sql) {
        if !vars.contains(&token) {
            vars.push(token);
        }
    }
    vars
}

/// Substitutes named variables outside strings and comments with SQL-safe literals.
pub fn substitute_sql_variables(
    sql: &str,
    bindings: &[(String, String)],
    dialect_mssql: bool,
) -> String {
    let map: HashMap<&str, &str> = bindings
        .iter()
        .filter(|(_, v)| !v.trim().is_empty())
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    if map.is_empty() {
        return sql.to_string();
    }
    let spans = find_var_spans(sql);
    if spans.is_empty() {
        return sql.to_string();
    }
    let mut out = String::with_capacity(sql.len() + 32);
    let mut last = 0usize;
    for (s, e, tok) in spans {
        out.push_str(&sql[last..s]);
        if let Some(val) = map.get(tok.as_str()) {
            out.push_str(&format_var_literal(val, dialect_mssql));
        } else {
            out.push_str(&sql[s..e]);
        }
        last = e;
    }
    out.push_str(&sql[last..]);
    out
}

fn format_var_literal(raw: &str, dialect_mssql: bool) -> String {
    let t = raw.trim();
    if t.eq_ignore_ascii_case("NULL")
        || t.parse::<i64>().is_ok()
        || t.parse::<f64>().is_ok_and(f64::is_finite)
    {
        return t.to_string();
    }
    let prefix = if dialect_mssql { "N" } else { "" };
    format!("{prefix}'{}'", t.replace('\'', "''"))
}

fn find_var_spans(sql: &str) -> Vec<(usize, usize, String)> {
    let b = sql.as_bytes();
    let n = b.len();
    let mut i = 0usize;
    let mut spans = Vec::new();

    while i < n {
        if b[i] == b'-' && i + 1 < n && b[i + 1] == b'-' {
            i += 2;
            while i < n && b[i] != b'\n' {
                i += 1;
            }
        } else if b[i] == b'/' && i + 1 < n && b[i + 1] == b'*' {
            i += 2;
            while i + 1 < n && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(n);
        } else if b[i] == b'\'' {
            i += 1;
            while i < n {
                if b[i] == b'\'' {
                    i += 1;
                    if i < n && b[i] == b'\'' {
                        i += 1;
                    } else {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if b[i] == b'{' && i + 1 < n && b[i + 1] == b'{' {
            if let Some(rel_end) = sql[i + 2..].find("}}") {
                let name = sql[i + 2..i + 2 + rel_end].trim();
                if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    let end = i + 4 + rel_end;
                    spans.push((i, end, format!("{{{{{name}}}}}")));
                    i = end;
                    continue;
                }
            }
            i += 2;
        } else if (b[i] == b'@' || b[i] == b':')
            && !(i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_' || b[i - 1] == b':'))
        {
            if b[i] == b'@' && i + 1 < n && b[i + 1] == b'@' {
                i += 2;
                while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                continue;
            }
            if i + 1 < n && (b[i + 1].is_ascii_alphabetic() || b[i + 1] == b'_') {
                let mut end = i + 2;
                while end < n && (b[end].is_ascii_alphanumeric() || b[end] == b'_') {
                    end += 1;
                }
                spans.push((i, end, sql[i..end].to_string()));
                i = end;
                continue;
            }
            i += 1;
        } else {
            i += 1;
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_substitutes_sql_variables_and_computes_benchmark_stats() {
        let sql = "-- @ignored\nSELECT * FROM Invoices WHERE Branch = @Branch AND Id >= :MinId AND Code = '{{raw}}' AND @@ROWCOUNT > 0;";
        let vars = extract_sql_variables(sql);
        assert_eq!(vars, vec!["@Branch", ":MinId"]);

        let applied = substitute_sql_variables(
            sql,
            &[("@Branch".into(), "HCM-01".into()), (":MinId".into(), "5".into())],
            true,
        );
        assert!(applied.contains("Branch = N'HCM-01'"));
        assert!(applied.contains("Id >= 5"));
        assert!(applied.contains("'{{raw}}'"));

        let stats = compute_benchmark_stats(&[12.0, 8.0, 20.0, 10.0, 50.0]);
        assert_eq!(stats.runs, 5);
        assert_eq!(stats.min_ms, 8.0);
        assert_eq!(stats.p50_ms, 12.0);
        assert_eq!(stats.max_ms, 50.0);
    }
}
