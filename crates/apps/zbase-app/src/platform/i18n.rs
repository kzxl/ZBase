use super::config::Language;

pub struct Strings {
    pub app_title: &'static str,
    pub explorer: &'static str,
    pub connect: &'static str,
    pub run_query: &'static str,
    pub quick_search: &'static str,
    pub history: &'static str,
    pub sp_inspector: &'static str,
    pub schema_inspector: &'static str,
    pub dep_graph: &'static str,
    pub git_diff: &'static str,
    pub no_results: &'static str,
    pub new_tab: &'static str,
    pub export_csv: &'static str,
    pub export_json: &'static str,
    pub copy_row: &'static str,
    pub filter_explorer: &'static str,
    pub messages: &'static str,
    pub ready_to_query: &'static str,
}

static EN: Strings = Strings {
    app_title: "ZBase — Multi-DB Workbench",
    explorer: "Object Explorer",
    connect: "Connect",
    run_query: "Run (F5)",
    quick_search: "Search SP (Ctrl+P)",
    history: "History (Ctrl+H)",
    sp_inspector: "SP Runner",
    schema_inspector: "Schema",
    dep_graph: "Dependencies",
    git_diff: "Git Drift",
    no_results: "Execute a SQL query (F5) to inspect rows.",
    new_tab: "+ Tab",
    export_csv: "Export CSV",
    export_json: "Export JSON",
    copy_row: "Copy Row",
    filter_explorer: "Filter tables, views, SPs...",
    messages: "Messages",
    ready_to_query: "Ready to Query",
};

static VI: Strings = Strings {
    app_title: "ZBase — Quan tri Da he DB",
    explorer: "Cay Doi Tuong",
    connect: "Ket Noi",
    run_query: "Chay (F5)",
    quick_search: "Tim SP (Ctrl+P)",
    history: "Lich Su (Ctrl+H)",
    sp_inspector: "Chay Thu SP",
    schema_inspector: "Cau Truc",
    dep_graph: "Phu Thuoc",
    git_diff: "Lech Git",
    no_results: "Nhan F5 de thuc thi truy van va xem du lieu.",
    new_tab: "+ Tab",
    export_csv: "Xuat CSV",
    export_json: "Xuat JSON",
    copy_row: "Chep Dong",
    filter_explorer: "Loc bang, view, SP...",
    messages: "Thong Bao",
    ready_to_query: "San sang truy van",
};

pub fn strings(lang: Language) -> &'static Strings {
    match lang {
        Language::En => &EN,
        Language::Vi => &VI,
    }
}
