pub(crate) fn is_mongo_uri(host: &str) -> bool {
    let lower = host.trim().to_ascii_lowercase();
    lower.starts_with("mongodb://") || lower.starts_with("mongodb+srv://")
}

fn transform_uri_auth(uri: &str, mask: bool) -> String {
    let trimmed = uri.trim();
    let Some(scheme_end) = trimmed.find("://") else {
        return trimmed.to_string();
    };
    let rest = &trimmed[scheme_end + 3..];
    let auth_end = rest.find(['/', '?']).unwrap_or(rest.len());
    let Some(at_pos) = rest[..auth_end].rfind('@') else {
        return trimmed.to_string();
    };
    if mask {
        let user = rest[..at_pos].split(':').next().unwrap_or("user");
        format!("{}{}:***@{}", &trimmed[..scheme_end + 3], user, &rest[at_pos + 1..])
    } else {
        format!("{}{}", &trimmed[..scheme_end + 3], &rest[at_pos + 1..])
    }
}

pub(crate) fn strip_uri_credentials(uri: &str) -> String {
    transform_uri_auth(uri, false)
}

pub(crate) fn mask_uri_credentials(uri: &str) -> String {
    transform_uri_auth(uri, true)
}
