use super::config::Language;

pub struct Strings {
    pub app_title: &'static str,
    pub explorer: &'static str,
    pub run_query: &'static str,
    pub quick_search: &'static str,
    pub sp_inspector: &'static str,
    pub dep_graph: &'static str,
    pub git_diff: &'static str,
    pub no_results: &'static str,
}

static EN: Strings = Strings {
    app_title: "ZBase — Multi-DB Workbench",
    explorer: "Object Explorer",
    run_query: "Run (F5)",
    quick_search: "Search SP (Ctrl+P)",
    sp_inspector: "SP Runner",
    dep_graph: "Dependencies",
    git_diff: "Git Drift",
    no_results: "Execute a SQL query (F5) to inspect rows.",
};

static VI: Strings = Strings {
    app_title: "ZBase — Quan tri Da he DB",
    explorer: "Cay Doi Tuong",
    run_query: "Chay (F5)",
    quick_search: "Tim SP (Ctrl+P)",
    sp_inspector: "Chay Thu SP",
    dep_graph: "Phu Thuoc",
    git_diff: "Lech Git",
    no_results: "Nhan F5 de thuc thi truy van va xem du lieu.",
};

pub fn strings(lang: Language) -> &'static Strings {
    match lang {
        Language::En => &EN,
        Language::Vi => &VI,
    }
}
