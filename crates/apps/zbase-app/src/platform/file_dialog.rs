use std::path::PathBuf;

pub fn pick_sql_file(save_mode: bool, default_name: Option<&str>) -> Option<String> {
    let dialog = rfd::FileDialog::new()
        .add_filter("SQL & Script Files", &["sql", "js", "txt"])
        .add_filter("All Files", &["*"]);
    let path: Option<PathBuf> = if save_mode {
        let d = match default_name {
            Some(name) if !name.trim().is_empty() => dialog.set_file_name(name),
            _ => dialog,
        };
        d.save_file()
    } else {
        dialog.pick_file()
    };
    path.map(|p| p.display().to_string())
}

pub fn pick_import_file() -> Option<String> {
    rfd::FileDialog::new()
        .add_filter("Data Files (CSV / JSON / JSONL)", &["csv", "json", "jsonl", "ndjson"])
        .add_filter("All Files", &["*"])
        .pick_file()
        .map(|p| p.display().to_string())
}

pub fn pick_pem_or_key_file(title: &str, exts: &[&str]) -> Option<String> {
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter(title, exts)
        .add_filter("All Files", &["*"])
        .pick_file()
        .map(|p| p.display().to_string())
}

pub fn pick_directory(title: &str) -> Option<String> {
    rfd::FileDialog::new()
        .set_title(title)
        .pick_folder()
        .map(|p| p.display().to_string())
}
