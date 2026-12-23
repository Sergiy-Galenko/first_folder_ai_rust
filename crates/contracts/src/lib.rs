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
#[derive(Serialize, Deserialize)]
pub struct Startup {
    pub revisions: [u32; 2],
    pub version: String,
    pub tuning: Tuning,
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
}
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
pub struct Listing {
    pub items: Vec<Entry>,
    pub total: usize,
    pub omitted: usize,
    pub filters: Vec<String>,
    pub siblings: Vec<String>,
    pub id: u32,
}
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
pub struct Query {
    pub path: String,
    pub text: String,
    pub scope: u8,
    pub columns: bool,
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
    Flow(serde_json::Value),
    Tool(Tool),
    Pdf(String, String, u32),
    Startup,
    CheckUpdate,
    DownloadUpdate { version: String, sha256: String },
    UpdateProgress,
    CancelUpdate,
    DriveSpace,
    Changed(u8),
    List(Query),
    Page(u8, u32, usize),
    Preview(String, String, u32),
    CodeAvailable,
    Open(String),
    OpenWith { path: String, browse: bool },
    Properties(String),
    RecycleBin,
    Window,
    Load(String),
    Save(String, String),
    Tags(Vec<Entry>, String),
    Index(String),
    ClearIndex,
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
