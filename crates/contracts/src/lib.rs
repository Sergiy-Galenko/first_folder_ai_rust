use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Serialize, Deserialize, Debug, Default, PartialEq, Eq)]
pub enum PowerMode {
    Economy,
    #[default]
    Balanced,
    Fast,
}

/// Session-only settings. Never saved in the user's appearance or workspace profile.
#[derive(Clone, Copy, Serialize, Deserialize, Debug, Default)]
pub struct Tuning {
    pub mode: PowerMode,
    pub threads: usize,
    pub memory_mib: Option<u64>,
    pub free_mib: Option<u64>,
    pub on_battery: bool,
    pub saver: bool,
    pub scale_percent: u32,
    pub preview_px: u32,
    pub thumbnail_px: u32,
    pub workers: usize,
    pub cache_mib: usize,
    pub cache_entries: usize,
    pub page_size: usize,
    pub search_ms: u32,
    pub preview_ms: u32,
    pub watch_ms: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub version: String,
    pub newer: bool,
    pub files: Vec<UpdateFile>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpdateFile {
    pub installer: bool,
    pub size: u64,
    pub sha256: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ExifInfo {
    pub camera: String,
    pub taken: String,
    pub exposure: String,
    pub f_number: Option<f64>,
    pub iso: Option<u32>,
    pub focal_mm: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub orientation: Option<u16>,
    pub gps: Option<(f64, f64)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct IndexedRoot {
    pub path: String,
    pub content: bool,
    pub files: usize,
    pub contents: usize,
    pub updated_at: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct IndexStatus {
    pub roots: Vec<IndexedRoot>,
    pub running: bool,
    pub paused: bool,
    pub total_files: usize,
    pub total_contents: usize,
    pub total_exif: usize,
    pub last_sync: String,
    pub last_error: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct TagInfo {
    pub name: String,
    pub color: String,
    pub count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind")]
pub enum AddressAction {
    Navigate { path: String },
    Opened { path: String },
    Executed { command: String, dir: String },
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct IntegrationStatus {
    pub default_explorer: bool,
    pub win_e: bool,
    pub prev_handler: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ClipboardStatus {
    pub has_files: bool,
    pub count: usize,
    pub cut: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct RemoteProfile {
    pub id: String,
    pub name: String,
    pub protocol: String, // "sftp" | "ftp" | "ftps" | "webdav"
    pub url: String,
    pub user: String,
    pub key_path: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct RemoteEntry {
    pub name: String,
    pub path: String,
    pub dir: bool,
    pub size: Option<u64>,
    pub modified: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct OcrStatus {
    pub tesseract: bool,
    pub windows_ocr: bool,
    pub engine: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct OcrResult {
    pub path: String,
    pub engine: String,
    pub text: String,
    pub indexed: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SemanticHit {
    pub entry: Entry,
    pub score: f32,
    pub snippet: String,
    pub mode: String, // "hybrid" | "semantic" | "lexical"
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct AssistantAction {
    pub label: String,
    pub kind: String, // "move" | "copy"
    pub entries: Vec<Entry>,
    pub dests: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct AssistantReply {
    pub answer: String,
    pub matches: Vec<Entry>,
    pub total_size: u64,
    pub actions: Vec<AssistantAction>,
    pub used_model: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MtpDevice {
    pub name: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct CacheStats {
    pub entries: usize,
    pub bytes: u64,
    pub limit_mib: u32,
    pub hits: u64,
    pub misses: u64,
}

#[derive(Serialize, Deserialize)]
pub struct Startup {
    pub revisions: [u32; 2],
    pub version: String,
    pub tuning: Tuning,
    pub private_session: bool,
    pub places: Vec<(String, String)>,
    pub saved: std::collections::BTreeMap<String, String>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(tag = "kind")]
pub enum Tool {
    Git {
        path: String,
    },
    Diff {
        path: String,
        staged: bool,
    },
    Code {
        path: String,
    },
    Text {
        path: String,
    },
    Write {
        path: String,
        digest: String,
        text: String,
    },
    Hex {
        path: String,
        offset: u64,
    },
    Sqlite {
        path: String,
        table: String,
        offset: u32,
    },
    ConsoleStart {
        path: String,
    },
    ConsoleInput {
        line: String,
    },
    ConsolePoll,
    ConsoleStop,
    Scan {
        path: String,
        duplicates: bool,
        days: u32,
    },
    ScanProgress,
    ScanStop,
    History {
        private: bool,
    },
    Smart,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Entry {
    pub path: String,
    pub name: String,
    pub ext: String,
    pub dir: bool,
    pub size: Option<u64>,
    pub modified: String,
    pub created: String,
    pub version: String,
    pub attr: u32,
    pub tags: String,
}
impl Entry {
    pub fn kind(&self) -> &'static str {
        if self.dir {
            return "folder";
        }
        match self.ext.as_str() {
            "jpg" | "png" | "jpeg" | "bmp" | "gif" | "webp" | "heic" | "tiff" | "svg" => "image",
            "zip" | "rar" | "7z" | "tar" | "gz" => "archive",
            "mp3" | "wav" | "flac" | "ogg" | "m4a" => "music",
            "mp4" | "mov" | "webm" | "avi" | "mkv" => "video",
            "docx" | "txt" | "doc" | "pdf" | "md" | "rtf" | "ppt" | "pptx" | "xlsx" | "xls"
            | "odt" | "odp" | "ods" | "csv" => "file-text",
            "toml" | "html" | "rs" | "js" | "json" | "py" | "css" | "ts" | "xml" => "file-code",
            _ => "file",
        }
    }
    pub fn local(&self) -> bool {
        self.attr & (0x400 | 0x1000 | 0x40000 | 0x400000) == 0
    }
    /// Returns cloud sync state inferred from Windows NTFS/Cloud Files attributes
    /// (OneDrive, Google Drive, Dropbox, iCloud).
    pub fn cloud_state(&self) -> &'static str {
        const OFFLINE: u32 = 0x0000_1000;
        const RECALL_ON_OPEN: u32 = 0x0004_0000;
        const PINNED: u32 = 0x0008_0000;
        const UNPINNED: u32 = 0x0010_0000;
        const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
        if self.attr & (OFFLINE | RECALL_ON_DATA_ACCESS) != 0 {
            "online-only"
        } else if self.attr & RECALL_ON_OPEN != 0 {
            "cloud"
        } else if self.attr & PINNED != 0 {
            "pinned"
        } else if self.attr & UNPINNED != 0 {
            "unpinned"
        } else {
            ""
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
pub struct Listing {
    pub items: Vec<Entry>,
    pub total: usize,
    pub omitted: usize,
    pub filters: Vec<String>,
    pub id: u32,
}
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
pub struct Query {
    pub path: String,
    pub text: String,
    pub scope: u8,
    pub sort: u8,
    pub reverse: bool,
    pub hidden: bool,
    pub system: bool,
    pub folders: bool,
    pub id: u32,
    pub pane: u8,
}
#[derive(Clone, Serialize, Deserialize, Debug, Default)]
pub struct Step {
    pub source: Entry,
    pub dest: String,
    pub conflict: bool,
    pub error: String,
}
#[derive(Clone, Serialize, Deserialize, Debug, Default)]
pub struct Plan {
    pub id: u32,
    pub action: String,
    pub steps: Vec<Step>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub enum Request {
    /// Local icon sources or synthetic extensions (e.g. ".txt") in display order.
    FileIcons(Vec<String>),
    Flow(serde_json::Value),
    Tool(Tool),
    Pdf(String, String, u32),
    Startup,
    CheckUpdate,
    DownloadUpdate {
        version: String,
        sha256: String,
    },
    UpdateProgress,
    CancelUpdate,
    InstallUpdate {
        version: String,
        sha256: String,
    },
    IntegrationStatus,
    SetDefaultExplorer(bool),
    SetWinEHotkey(bool),
    ShellRecycle(Vec<Entry>),
    ShellTransfer {
        sources: Vec<Entry>,
        dest: String,
        is_move: bool,
        backup: bool,
    },
    ShellContextMenu {
        paths: Vec<String>,
        x: i32,
        y: i32,
    },
    MtpDevices,
    OpenMtp(String),
    ClipboardStatus,
    DriveSpace,
    Changed(u8),
    List(Query),
    Column(Query),
    ColumnsChanged(u8, u32, Vec<String>),
    Page(u8, u32, usize),
    Preview(String, String, u32),
    CodeAvailable,
    Open(String),
    OpenWith {
        path: String,
        browse: bool,
    },
    SuggestDirs(String),
    AddressSubmit {
        dir: String,
        input: String,
    },
    Properties(String),
    RecycleBin,
    Window,
    PrivateWindow,
    Load(String),
    Save(String, String),
    Tags(Vec<Entry>, String),
    TagColors,
    SetTagColor {
        name: String,
        color: String,
    },
    MergeTags {
        sources: Vec<String>,
        target: String,
        color: Option<String>,
    },
    Exif(String, String),
    Index(String),
    IndexConfig {
        path: String,
        content: bool,
    },
    IndexRemove(String),
    IndexStatus,
    IndexSyncNow,
    ClearIndex,
    CacheStats,
    ClearCache,
    SetCacheLimit(u32),
    Compare(String, String),
    Duplicates(Vec<Entry>),
    Clipboard(Vec<Entry>, bool),
    Paste,
    Plan(String, Vec<Entry>, Vec<String>),
    Conflicts(u32),
    Run(u32, Vec<usize>),
    Undo,
    Journal,
    Stop,
    Progress,
    Recovery,
    RemoteProfiles,
    SaveRemoteProfile(RemoteProfile),
    DeleteRemoteProfile(String),
    RemoteList {
        profile: RemoteProfile,
        path: String,
        password: String,
    },
    RemoteDownload {
        profile: RemoteProfile,
        remote_path: String,
        local_dir: String,
        password: String,
    },
    RemoteUpload {
        profile: RemoteProfile,
        local_path: String,
        remote_dir: String,
        password: String,
    },
    RemoteMkdir {
        profile: RemoteProfile,
        remote_dir: String,
        password: String,
    },
    OcrStatus,
    RunOcr {
        path: String,
        index: bool,
    },
    SemanticIndex {
        path: String,
        model: String,
    },
    SemanticSearch {
        query: String,
        model: String,
        limit: usize,
    },
    FolderChat {
        path: String,
        question: String,
        model: String,
    },
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let e = Entry {
            name: "Їжак 🦔".into(),
            size: Some(u64::MAX),
            ..Default::default()
        };
        assert_eq!(
            e,
            serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap()
        );
    }
}
