//! Presentation only. Preview, search and file operations keep using Entry::kind.
use super::*;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FileIcons {
    #[default]
    Auto,
    Windows,
    Pack,
}
impl FileIcons {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Windows, Self::Pack];
    pub fn title(self) -> &'static str {
        match self {
            Self::Auto => "Власні, потім за форматом|Original, then by format",
            Self::Windows => "Спочатку Windows|Windows first",
            Self::Pack => "Лише вибраний набір|Selected pack only",
        }
    }
}

fn glyph(name: &str, ext: &str) -> Option<(&'static str, u8)> {
    let name = name.to_ascii_lowercase();
    match name.as_str() {
        "dockerfile"
        | "containerfile"
        | ".dockerignore"
        | "compose.yaml"
        | "compose.yml"
        | "docker-compose.yaml"
        | "docker-compose.yml" => return Some(("web", 8)),
        ".gitignore" | ".gitconfig" | ".gitmodules" | ".gitattributes" | ".gitkeep" => {
            return Some(("web", 9));
        }
        "cargo.lock" | "cargo.toml" => return Some(("languages", 3)),
        "gemfile" | "rakefile" => return Some(("languages", 10)),
        "go.mod" | "go.sum" | "go.work" => return Some(("languages", 8)),
        ".bashrc" | ".zshrc" | ".profile" => return Some(("web", 7)),
        _ if name.starts_with("dockerfile.") => return Some(("web", 8)),
        _ => {}
    }
    Some(match ext {
        "py" | "pyw" | "pyi" | "ipynb" | "pyx" => ("languages", 0),
        "js" | "mjs" | "cjs" | "jsx" => ("languages", 1),
        "ts" | "tsx" | "mts" | "cts" => ("languages", 2),
        "rs" => ("languages", 3),
        "c" | "h" => ("languages", 4),
        "cc" | "cpp" | "cxx" | "c++" | "hh" | "hpp" | "hxx" | "inl" | "ixx" => ("languages", 5),
        "cs" | "csx" | "csproj" => ("languages", 6),
        "java" | "class" | "jar" | "war" => ("languages", 7),
        "go" => ("languages", 8),
        "php" | "phtml" | "php5" | "phps" => ("languages", 9),
        "rb" | "rbw" | "gemspec" | "erb" => ("languages", 10),
        "swift" | "swiftinterface" => ("languages", 11),
        "htm" | "html" | "xhtml" | "shtml" => ("web", 0),
        "css" | "scss" | "sass" | "less" => ("web", 1),
        "json" | "json5" | "jsonc" | "jsonl" | "ndjson" | "geojson" | "webmanifest" => ("web", 2),
        "sql" | "sqlite" | "sqlite3" | "db" | "db3" => ("web", 3),
        "xml" | "xaml" | "xsl" | "xslt" | "xsd" | "rss" => ("web", 4),
        "yaml" | "yml" => ("web", 5),
        "md" | "markdown" | "mdx" | "mdown" => ("web", 6),
        "sh" | "fish" | "bash" | "zsh" | "cmd" | "bat" | "ps1" | "psm1" | "psd1" => ("web", 7),
        "dockerfile" => ("web", 8),
        "git" | "gitignore" | "gitpatch" => ("web", 9),
        "kt" | "kts" => ("web", 10),
        "vue" => ("web", 11),
        "doc" | "docx" | "docm" | "dotx" | "dotm" => ("formats", 0),
        "xls" | "xlsx" | "xlsb" | "xlsm" | "xltx" => ("formats", 1),
        "ppt" | "pptx" | "pptm" | "pps" | "ppsx" => ("formats", 2),
        "pdf" => ("formats", 3),
        "txt" | "text" | "log" => ("formats", 4),
        "csv" => ("formats", 5),
        "zip" | "zipx" => ("formats", 6),
        "rar" => ("formats", 7),
        "7z" => ("formats", 8),
        "psd" | "psb" => ("formats", 9),
        "svg" | "svgz" => ("formats", 10),
        "ttf" | "woff" | "woff2" | "otf" | "ttc" | "eot" => ("formats", 11),
        _ => return None,
    })
}

fn native_key(mode: FileIcons, e: &Entry, mapped: bool) -> Option<String> {
    if mode == FileIcons::Pack || e.dir || e.ext.is_empty() {
        return None;
    }
    if matches!(
        e.ext.as_str(),
        "exe" | "dll" | "scr" | "cpl" | "icl" | "ico" | "lnk"
    ) {
        return (!e.path.is_empty()).then(|| e.path.clone());
    }
    (mode == FileIcons::Windows || (!mapped && e.kind() == "file")).then(|| format!(".{}", e.ext))
}

pub fn entry_icon(a: &App, e: &Entry) -> AnyView {
    let mode = a.prefs.file_icons;
    let sprite = if mode == FileIcons::Pack {
        None
    } else {
        glyph(&e.name, &e.ext)
    };
    let fallback = if let Some((sheet, tile)) = sprite {
        view! {<span aria-hidden="true" class=format!("viter-sprite filetype ft-{sheet} slot-{tile}")></span>}.into_any()
    } else {
        appearance::file_icon(a.prefs.icon_set, &e.ext, e.kind())
    };
    let Some(key) = native_key(mode, e, sprite.is_some()) else {
        return fallback;
    };
    let version = if key.starts_with('.') {
        String::new()
    } else {
        e.version.clone()
    };
    view! {
        <viter-icon aria-hidden="true" class:shortcut=e.ext=="lnk" data-native-icon=key data-icon-version=version>{fallback}</viter-icon>
    }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_tiles_are_reachable() {
        for (sheet, extensions) in [
            ("languages", "py js ts rs c cpp cs java go php rb swift"),
            (
                "web",
                "html css json sql xml yml md ps1 dockerfile git kt vue",
            ),
            (
                "formats",
                "docx xlsx pptx pdf txt csv zip rar 7z psd svg ttf",
            ),
        ] {
            for (i, ext) in extensions.split_whitespace().enumerate() {
                assert_eq!(glyph("", ext), Some((sheet, i as u8)));
            }
        }
        assert_eq!(glyph("Dockerfile.dev", "dev"), Some(("web", 8)));
        assert_eq!(glyph(".GITIGNORE", ""), Some(("web", 9)));
        assert_eq!(glyph("Cargo.toml", "toml"), Some(("languages", 3)));
        assert_eq!(glyph("Other.toml", "toml"), None);
    }
    #[test]
    fn embedded_icons_precede_associations() {
        let mut e = Entry {
            ext: "exe".into(),
            path: r"C:\A.exe".into(),
            ..Default::default()
        };
        for mode in [FileIcons::Auto, FileIcons::Windows] {
            assert_eq!(native_key(mode, &e, false).as_ref(), Some(&e.path));
        }
        assert!(native_key(FileIcons::Pack, &e, false).is_none());
        e.ext = "rs".into();
        assert!(native_key(FileIcons::Auto, &e, true).is_none());
        assert_eq!(
            native_key(FileIcons::Windows, &e, true).as_deref(),
            Some(".rs")
        );
        e.dir = true;
        assert!(native_key(FileIcons::Windows, &e, false).is_none());
    }
}
