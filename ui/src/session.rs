use super::*;

// Only persist navigation. Selection sets can contain hundreds of thousands of files.
#[derive(Serialize, Deserialize)]
struct Session {
    panes: [Vec<Tab>; 2],
    indices: [usize; 2],
    active: usize,
    split: bool,
}

fn clean(l: &Location) -> Location {
    Location {
        path: l.path.clone(),
        text: l.text.clone(),
        scope: l.scope,
        mode: l.mode,
        sort: l.sort,
        rev: l.rev,
        scroll: l.scroll,
        ..Default::default()
    }
}

impl Session {
    fn capture(a: &App) -> Self {
        let history = |v: &[Location]| v[v.len().saturating_sub(16)..].iter().map(clean).collect();
        Self {
            panes: std::array::from_fn(|i| {
                a.panes[i]
                    .tabs
                    .iter()
                    .map(|t| Tab {
                        loc: clean(&t.loc),
                        back: history(&t.back),
                        next: history(&t.next),
                        pinned: t.pinned,
                    })
                    .collect()
            }),
            indices: std::array::from_fn(|i| a.panes[i].index),
            active: a.active,
            split: a.prefs.split,
        }
    }
}

#[derive(Default)]
struct Writer {
    ready: bool,
    writing: bool,
    pending: Option<String>,
    last: String,
    timer: Option<Timeout>,
}
thread_local! { static WRITER: RefCell<Writer>=RefCell::default(); }

pub fn restore(a: &mut App, raw: Option<&String>) {
    WRITER.with_borrow_mut(|w| w.ready = true);
    if a.private_session || a.prefs.private || !a.prefs.session {
        return;
    }
    let Some(s) = raw.and_then(|raw| serde_json::from_str::<Session>(raw).ok()) else {
        return;
    };
    if s.panes.iter().flatten().any(|t| {
        t.back
            .iter()
            .chain(&t.next)
            .chain([&t.loc])
            .any(|l| l.path.is_empty() || l.mode > 3 || l.sort > 6 || l.scope > 2 || l.scroll < 0)
    }) {
        return;
    }
    Workspace {
        panes: s.panes,
        indices: s.indices,
        active: s.active,
        prefs: Prefs {
            split: s.split,
            ..a.prefs.clone()
        },
    }
    .restore(a)
}

pub fn schedule() {
    WRITER.with_borrow_mut(|w| w.timer = Some(Timeout::new(400, save_now)))
}

pub fn save_now() {
    let Some(value) = read(|a| {
        if a.version.is_empty() || a.private_session {
            return None;
        }
        if a.prefs.private || !a.prefs.session {
            return Some(String::new());
        }
        serde_json::to_string(&Session::capture(a)).ok()
    }) else {
        return;
    };
    let start = WRITER.with_borrow_mut(|w| {
        if !w.ready || w.last == value {
            return false;
        }
        w.last = value.clone();
        w.pending = Some(value);
        !std::mem::replace(&mut w.writing, true)
    });
    if start {
        spawn_local(async {
            while let Some(v) = WRITER.with_borrow_mut(|w| w.pending.take()) {
                if let Err(e) = call::<serde_json::Value>(Request::Save("@session".into(), v)).await
                {
                    WRITER.with_borrow_mut(|w| w.last.clear());
                    error(e)
                }
            }
            WRITER.with_borrow_mut(|w| w.writing = false);
        })
    }
}
