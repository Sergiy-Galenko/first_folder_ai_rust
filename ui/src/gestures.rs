use super::*;

#[derive(Deserialize)]
struct Marquee {
    pane: usize,
    revision: u32,
    first: usize,
    last: usize,
    left: usize,
    right: usize,
    columns: usize,
    toggle: bool,
    additive: bool,
}
#[wasm_bindgen(
    inline_js = "export async function dragOut(paths) {return window.__TAURI__.core.invoke('drag_out',{paths:JSON.parse(paths)})}"
)]
extern "C" {
    #[wasm_bindgen(catch, js_name = dragOut)]
    async fn drag_out(paths: String) -> Result<JsValue, JsValue>;
}

pub fn receive() {
    let data = input("file-gesture").value();
    match data.as_str() {
        "begin" => edit(|a| {
            a.sweeping = true;
            a.drag = None;
        }),
        "cancel" => edit(|a| {
            a.sweeping = false;
            a.drag = None;
        }),
        "out" => outgoing(),
        _ => {
            edit(|a| {
                a.sweeping = false;
                a.dragged = true;
                a.drag = None;
            });
            if let Ok(rect) = serde_json::from_str(&data) {
                select_rect(rect)
            }
        }
    }
}

fn select_rect(rect: Marquee) {
    let i = rect.pane;
    if i > 1 || rect.columns == 0 || rect.left > rect.right || rect.right >= rect.columns {
        return;
    }
    let applied = edit(|a| {
        let p = &mut a.panes[i];
        if p.busy
            || p.id != rect.revision
            || !a.modal.is_empty()
            || p.rows.is_empty()
            || (i == 1 && !a.prefs.split)
        {
            return false;
        }
        let rows = Rc::clone(&p.rows);
        let l = p.loc_mut();
        if !rect.toggle && !rect.additive {
            l.selected.clear();
        }
        let mut cursor = None;
        let mut anchor = None;
        for y in rect.first..=rect.last.min((rows.len() - 1) / rect.columns) {
            let base = y * rect.columns;
            for x in rect.left..=rect.right.min(rows.len() - base - 1) {
                let idx = base + x;
                let path = &rows[idx].path;
                if rect.toggle && l.selected.remove(path) {
                    continue;
                }
                l.selected.insert(path.clone());
                anchor.get_or_insert(idx);
                cursor = Some(idx);
            }
        }
        let n = cursor.or_else(|| rows.iter().position(|e| l.selected.contains(&e.path)));
        l.anchor = anchor.or(n).unwrap_or_default();
        l.cursor = n.map(|n| rows[n].path.clone()).unwrap_or_default();
        p.cursor_index = n;
        p.summarize();
        a.active = i;
        a.last_click = Default::default();
        true
    });
    if applied {
        read(|a| input("search").set_value(&a.loc().text));
        draw();
        focus(&format!("list{i}"));
        inspect();
        session::schedule();
    }
}

fn outgoing() {
    let paths = edit(|a| {
        let (i, n, id) = a.drag.take()?;
        let p = &a.panes[i];
        if p.id != id || p.busy || a.outgoing || a.running || !a.modal.is_empty() {
            return None;
        }
        let entry = p.rows.get(n)?;
        let paths = if p.loc().selected.contains(&entry.path) {
            p.rows
                .iter()
                .filter(|e| p.loc().selected.contains(&e.path))
                .map(|e| &e.path)
                .collect()
        } else {
            vec![&entry.path]
        };
        let data = serde_json::to_string(&paths).ok()?;
        a.outgoing = true;
        a.dragged = true;
        Some(data)
    });
    if let Some(data) = paths {
        spawn_local(async move {
            let outcome = drag_out(data).await;
            edit(|a| {
                a.outgoing = false;
                a.dragged = false;
            });
            if let Err(e) = outcome {
                error(
                    e.as_string().unwrap_or_else(|| {
                        "Не вдалося передати файли|Could not transfer files".into()
                    }),
                )
            }
        });
    }
}
