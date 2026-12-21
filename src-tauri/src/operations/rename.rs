use super::*;

fn record(db: &Connection, from: &str, to: &str, object: &str, dir: bool) -> Result<()> {
    db.execute(
        "UPDATE OR REPLACE tags SET path=? WHERE path=? AND object=?",
        params![to, from, object],
    )?;
    db.execute("DELETE FROM catalog.files WHERE path=?", [from])?;
    if dir {
        // BINARY collation: ']' immediately follows '\'. The indexed range matches
        // descendants only, even if the directory name contains '%' or '_'.
        let start = format!("{from}\\");
        let end = format!("{from}]");
        db.execute(
            "UPDATE OR REPLACE tags SET path=?3||substr(path,length(?1)+1)
             WHERE path>=?1 AND path<?2",
            params![start, end, format!("{to}\\")],
        )?;
        db.execute(
            "DELETE FROM catalog.files WHERE path>=?1 AND path<?2",
            params![start, end],
        )?;
    }
    Ok(())
}

pub(super) fn finish_move(db: &Db, step: &Step, object: &str) -> Result<Entry> {
    let to = path(&step.dest)?;
    let item = Relocation {
        from: &step.source.path,
        to: &step.dest,
        object,
        dir: step.source.dir,
    };
    let result = (|| -> Result<Entry> {
        let moved = entry(to)?;
        ensure!(identity(to)? == object, "Check destination");
        let mut guard = db.lock().unwrap();
        let tx = guard.as_mut().unwrap().transaction()?;
        record(&tx, item.from, item.to, item.object, item.dir)?;
        tx.commit()?;
        Ok(moved)
    })();
    if let Err(error) = &result {
        item.relocate(true).with_context(|| {
            format!("Не вдалося відновити ім’я, перевірте журнал • Check journal: {error:#}")
        })?;
    }
    result
}

struct Relocation<'a> {
    from: &'a str,
    to: &'a str,
    object: &'a str,
    dir: bool,
}

impl Relocation<'_> {
    fn relocate(&self, reverse: bool) -> Result<()> {
        let (src, dst) = if reverse {
            (self.to, self.from)
        } else {
            (self.from, self.to)
        };
        let src = guarded(path(src)?)?;
        let dst = check_dest(dst)?;
        ensure!(identity(&src)? == self.object, "StalePlan");
        // MoveFileExW without REPLACE_EXISTING protects new occupants during rollback.
        move_new(&src, &dst)
    }
}

impl Operations {
    pub(super) fn rename_batch(
        &self,
        db: &Db,
        pending: &Pending,
        skipped: &HashSet<usize>,
    ) -> Result<Plan> {
        let plan = &pending.plan;
        let result = Plan {
            id: plan.id,
            action: plan.action.clone(),
            steps: plan
                .steps
                .iter()
                .enumerate()
                .filter(|(i, _)| !skipped.contains(i))
                .map(|(_, step)| step.clone())
                .collect(),
        };
        let selected: Vec<_> = result.steps.iter().filter(|s| s.error.is_empty()).collect();
        let sources: HashSet<_> = selected.iter().map(|s| s.source.path.as_str()).collect();
        let mut staging = Vec::with_capacity(selected.len());
        for step in &selected {
            validate(&step.source, &pending.ids)?;
            ensure!(
                !exists(path(&step.dest)?)?
                    || sources.contains(step.dest.as_str())
                    || (step.dest.to_lowercase() == step.source.path.to_lowercase()
                        && identity(path(&step.dest)?)? == pending.ids[&step.source.path]),
                "Excluded or occupied destination"
            );
            staging.push(string(&temp_path(path(&step.source.path)?))?);
        }
        let mut moves = Vec::with_capacity(selected.len() * 2);
        for first in [true, false] {
            for (step, temp) in selected.iter().zip(&staging) {
                moves.push(Relocation {
                    from: if first { &step.source.path } else { temp },
                    to: if first { temp } else { &step.dest },
                    object: &pending.ids[&step.source.path],
                    dir: step.source.dir,
                });
            }
        }
        // Persist the entire recovery map before touching the first name. Don't
        // hold SQLite or the UI state lock across filesystem calls.
        let mut journal_ids = Vec::with_capacity(moves.len());
        {
            let mut guard = db.lock().unwrap();
            let tx = guard.as_mut().unwrap().transaction()?;
            for (i, item) in moves.iter().enumerate() {
                let kind = if i < selected.len() {
                    "rename-stage"
                } else {
                    &plan.action
                };
                tx.execute(
                    "INSERT INTO journal(action,source,dest,state) VALUES(?,?,?,'Перевірте вручну • Pending')",
                    params![kind, item.from, item.to],
                )?;
                journal_ids.push(tx.last_insert_rowid());
            }
            tx.commit()?;
        }
        let mut done = 0;
        let mut undo = Vec::with_capacity(selected.len());
        let outcome = (|| -> Result<()> {
            for (i, item) in moves.iter().enumerate() {
                ensure!(!self.stop.load(Ordering::Relaxed), "Зупинено • Cancelled");
                let step = selected[i % selected.len()];
                *self.progress.lock().unwrap() =
                    format!("{}/{} · {}", i + 1, moves.len(), step.source.name);
                ensure!(
                    entry(path(item.from)?)?.version == step.source.version,
                    "StalePlan"
                );
                item.relocate(false)?;
                done += 1;
                if i >= selected.len() {
                    let dest = path(item.to)?;
                    ensure!(identity(dest)? == item.object, "StalePlan");
                    undo.push((
                        Step {
                            source: entry(dest)?,
                            dest: step.source.path.clone(),
                            ..Default::default()
                        },
                        item.object.to_string(),
                    ));
                }
            }
            let mut guard = db.lock().unwrap();
            let tx = guard.as_mut().unwrap().transaction()?;
            for (item, id) in moves.iter().zip(&journal_ids) {
                record(&tx, item.from, item.to, item.object, item.dir)?;
                tx.execute("UPDATE journal SET state='OK' WHERE id=?", [id])?;
            }
            tx.commit()?;
            Ok(())
        })();
        if let Err(error) = outcome {
            let mut restored = true;
            for item in moves[..done].iter().rev() {
                if item.relocate(true).is_err() {
                    restored = false;
                }
            }
            ensure!(
                restored,
                "Неповне відновлення, перевірте журнал • Check journal: {error:#}"
            );
            let mut guard = db.lock().unwrap();
            let tx = guard.as_mut().unwrap().transaction()?;
            for id in journal_ids {
                tx.execute(
                    "UPDATE journal SET state='Скасовано • Rolled back' WHERE id=?",
                    [id],
                )?;
            }
            tx.commit()?;
            return Err(error.context("Перейменування скасовано • Rolled back"));
        }
        *self.undo.lock().unwrap() = if plan.action == "undo" { vec![] } else { undo };
        Ok(result)
    }
}
