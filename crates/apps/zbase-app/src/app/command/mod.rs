mod codec;
mod codec_ext;
mod codec_ext2;
mod codec_v3;
mod codec_v4;
mod tags;
mod tags_ext;
mod tags_v3;
mod tags_v4;

use super::connect_state::ConnectEnvFilter;
use super::state::ExplorerKindFilter;
use crate::platform::config::Language;
use zbase_core::{DbKind, EnvTier, ErLayoutMode, ModelLang};
use zbase_plan::PlanMetricAxis;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerKind {
    SpInspector,
    TableSchema,
    DependencyGraph,
    GitDiff,
    DbaMonitor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectField {
    Name,
    Filter,
    Host,
    Port,
    Database,
    Username,
    Password,
    Instance,
    CaCert,
    SshHost,
    SshPort,
    SshUser,
    SshKeyPath,
    SshSecret,
}

/// Single bijective command enum mapping every UI interaction and hotkey (`A1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppCommand {
    RunQuery,
    NewTab,
    CloseTab(usize),
    SelectTab(usize),
    FocusEditor,
    SelectTreeNode(usize),
    ToggleTreeFolder(usize),
    ToggleRightDrawer(DrawerKind),
    ToggleQuickSearch,
    FocusSearchInput,
    SelectSearchHit(usize),
    OpenConnectModal,
    SubmitConnect,
    SelectConnectKind(DbKind),
    ToggleConnectKindPicker,
    ToggleConnectWindowsAuth,
    ToggleConnectTrustCert,
    ToggleConnectReadOnly,
    CycleConnectEnv,
    FocusConnectField(ConnectField),
    InsertSpExecToTab,
    SelectResultSet(usize),
    ShowMessagesTab,
    ExportActiveCsv,
    SelectSavedProfile(usize),
    GitPullToWorkspace,
    CloseOverlay,
    ToggleTheme,
    ToggleLanguage,
    ToggleDryRun,
    DismissNotice,
    SidebarSplit,
    DrawerSplit,
    WindowDrag,
    WindowMinimize,
    WindowMaximize,
    WindowClose,
    ResultScrollTrack,
    EditorSplit,
    FocusExplorerFilter,
    ClearExplorerFilter,
    ToggleDbPicker,
    ToggleConnectPasswordMask,
    QuickSearchPrev,
    QuickSearchNext,
    QuickSearchConfirm,
    ConnectNextField,
    ConnectPrevField,
    SelectDatabase(usize),
    OpenSpSourceToTab,
    FocusSpParam(usize),
    ToggleSpParamNull(usize),
    SelectDriftEntry(usize),
    ExportActiveJson,
    CopySelectedRow,
    SortResultCol(usize),
    SelectResultRow(usize),
    CopySchemaColumns,
    GenerateSelectFromSchema,
    ToggleHistoryModal,
    FocusHistoryInput,
    HistoryPrev,
    HistoryNext,
    HistoryConfirm,
    ClearHistory,
    TestConnect,
    SaveConnectProfile,
    SelectHistoryEntry(usize),
    DeleteSavedProfile(usize),
    ToggleSettingsModal,
    SelectLanguage(Language),
    SetTheme(bool),
    SetExplorerKindFilter(ExplorerKindFilter),
    ExpandAllFolders,
    CollapseAllFolders,
    ExplorerScrollTrack,
    ToggleQuickConnect,
    FocusQuickConnectInput,
    QuickConnectPrev,
    QuickConnectNext,
    QuickConnectConfirm,
    QuickConnectSelect(usize),
    FocusQuickConnectPassword,
    SubmitQuickConnectPassword,
    CancelQuickConnectPassword,
    NewConnectProfile,
    DuplicateConnectProfile,
    SetConnectEnv(EnvTier),
    SetConnectEnvFilter(ConnectEnvFilter),
    TogglePinProfile(usize),
    ArmDeleteProfile(usize),
    CancelDeleteProfile,
    ToggleSaveOnConnect,
    ConnectListScrollTrack,
    CopySelectedCell,
    CopySelectedRowWithHeaders,
    ResultHScrollTrack,
    ResultHScrollLeft,
    ResultHScrollRight,
    SelectResultCell(usize, usize),
    ResizeResultCol(usize),
    ToggleRememberPassword,
    ClearSavedPassword,
    ToggleQuickConnectRemember,
    RefreshExplorer,
    ExplorerQuickSelect,
    ExplorerQuickCount,
    ExplorerQuickCopyName,
    ExplorerQuickOpenSource,
    FocusGridFilter,
    ClearGridFilter,
    ToggleAutoReconnect,
    SaveWorkspaceNow,
    RunEstimatedPlan,
    RunActualPlan,
    ShowPlanTab,
    SetPlanMetricAxis(PlanMetricAxis),
    CopyMissingIndexDdl(usize),
    FormatActiveSql,
    ExportActiveMarkdown,
    ExportActiveSqlInsert,
    GenerateCreateTableDdl,
    GenerateInsertTemplate,
    GenerateUpdateTemplate,
    GenerateDeleteTemplate,
    CancelRunningQuery,
    CycleQueryTimeout,
    GitDeploySelectedToTab,
    GitSnapshotTables,
    ToggleSnippetsModal,
    FocusSnippetFilter,
    SaveCurrentTabAsSnippet,
    SelectSnippet(usize),
    DeleteSnippet(usize),
    TriggerAutocomplete,
    AcceptAutocomplete(usize),
    DismissAutocomplete,
    SaveActiveSqlFile,
    LoadActiveSqlFile,
    NavigateDepTarget(usize),
    NavigateDepCaller(usize),
    RefreshDbaMonitor,
    DismissContextMenu,
    InspectSelectedCell,
    CopyInspectorText(bool),
    FilterGridBySelectedCell,
    CopyRowAsSqlInsert,
    CopyRowAsMarkdown,
    CopyAllFilteredRows,
    SortResultDir(bool),
    ClearResultSort,
    CopyActiveColumnName,
    ToggleCommandPalette,
    FocusPaletteInput,
    PalettePrev,
    PaletteNext,
    PaletteConfirm,
    SelectPaletteCommand(usize),
    ToggleLineComment,
    OpenFindReplace(bool),
    CloseFindReplace,
    FocusFindInput,
    FocusReplaceInput,
    FindNextInTab,
    ReplaceOneInTab,
    ReplaceAllInTab,
    OpenRenameTabModal(usize),
    ConfirmRenameTab,
    DuplicateTab(usize),
    CloseOtherTabs(usize),
    OpenSqlFileModal(bool),
    SubmitSqlFileModal,
    SelectScriptFile(usize),
    ExportActiveXlsx,
    OpenImportDataModal,
    FocusImportPath,
    FocusImportTable,
    SubmitImportData,
    OpenSchemaDiffModal,
    SelectDiffTargetProfile(usize),
    RunSchemaDiff,
    OpenDiffMigrationTab,
    FocusSettingsGitDir,
    ApplySettingsGitDir,
    KillRemoteSession(usize),
    BindTabToCurrentDb(usize),
    ClearTabDbBinding(usize),
    OpenGridEditModal,
    FocusGridEditValue,
    ToggleGridEditNull,
    SubmitGridEditModal,
    StageDeleteSelectedRow,
    PreviewStagedDml,
    ClearStagedGridEdits,
    OpenColumnProfiler,
    SelectProfileColumn(usize),
    ShowProfilerTab,
    PinResultBaseline,
    CompareWithBaseline,
    ClearResultBaseline,
    ShowResultDiffTab,
    OpenErDiagramModal,
    CopyErMermaid,
    ErCanvasInteract,
    FocusErSearch,
    ToggleErHideSystem,
    ToggleErOnlyRelated,
    ToggleErSnapGrid,
    ToggleErExpandAll,
    ToggleErFullscreen,
    ErZoomIn,
    ErZoomOut,
    ErZoomReset,
    ErFitView,
    ErResetLayout,
    ExportErSvg,
    ExportErPng,
    ExportErPdf,
    SetErLayoutMode(ErLayoutMode),
    JumpToFkRow,
    ToggleReadOnlyLock,
    EstimateSafetyImpact,
    ConfirmSafeRun,
    ToggleSqlVarsBar,
    FocusSqlVar(usize),
    RunBenchmark(usize),
    OpenCodegenModal(bool),
    SelectCodegenLang(ModelLang),
    CopyGeneratedModel,
    ToggleGoToRow,
    FocusGoToRowInput,
    BrowseTableVirtual,
    StopStreamingQuery,
    ToggleToolsMenu,
    CycleConnectSslMode,
    ToggleSshSection,
    ToggleSshEnabled,
    CycleSshAuthKind,
    ToggleSshSaveSecret,
    ToggleSshSecretMask,
    PreviewImportFile,
    ToggleImportColumn(usize),
    SubmitBulkImportDirect,
    CancelBulkImport,
    ToggleTxMode,
    TxBegin,
    TxCommit,
    TxRollback,
    RunStatementAtCursor,
    EditorUndo,
    EditorRedo,
    JumpToEditorLine(usize),
    BrowseSqlFile,
    BrowseImportFile,
    BrowseGitRepoDir,
    BrowseSslCaCert,
    BrowseSshKey,
}

impl AppCommand {
    pub const fn is_v2_command(self) -> bool {
        codec_ext2::to_id_ext2(self).is_some()
    }

    pub const fn is_v3_command(self) -> bool {
        codec_v3::to_id_v3(self).is_some()
    }

    pub const fn is_v4_command(self) -> bool {
        codec_v4::to_id_v4(self).is_some()
    }

    pub const fn is_advanced_command(self) -> bool {
        matches!(
            self,
            Self::FormatActiveSql
                | Self::ExportActiveMarkdown
                | Self::ExportActiveSqlInsert
                | Self::GenerateCreateTableDdl
                | Self::GenerateInsertTemplate
                | Self::GenerateUpdateTemplate
                | Self::GenerateDeleteTemplate
                | Self::CancelRunningQuery
                | Self::CycleQueryTimeout
                | Self::GitDeploySelectedToTab
                | Self::GitSnapshotTables
                | Self::ToggleSnippetsModal
                | Self::FocusSnippetFilter
                | Self::SaveCurrentTabAsSnippet
                | Self::SelectSnippet(_)
                | Self::DeleteSnippet(_)
                | Self::TriggerAutocomplete
                | Self::AcceptAutocomplete(_)
                | Self::DismissAutocomplete
                | Self::SaveActiveSqlFile
                | Self::LoadActiveSqlFile
                | Self::NavigateDepTarget(_)
                | Self::NavigateDepCaller(_)
                | Self::RefreshDbaMonitor
        )
    }
}
