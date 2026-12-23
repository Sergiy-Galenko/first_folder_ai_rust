use super::*;
use crate::{catalog, preview};
use std::io::Write;
fn fixture() -> (tempfile::TempDir, Db, Operations) {
    let d = tempfile::Builder::new()
        .prefix("viter-test-")
        .tempdir()
        .unwrap();
    fs::write(d.path().join(".viter-test"), "owned").unwrap();
    let db = catalog::database(d.path()).unwrap();
    (d, Mutex::new(Some(db)), Operations::default())
}
fn s(p: &Path) -> String {
    string(p).unwrap()
}

#[test]
fn reversible_delete_and_rename_survive_database_reopen() -> Result<()> {
    let (root, db, ops) = fixture();
    let original = root.path().join("звіт.txt");
    let moved = root.path().join("податки.txt");
    fs::write(&original, "text")?;
    let plan = ops.plan("rename".into(), vec![entry(&original)?], vec![s(&moved)])?;
    assert!(ops.execute(&db, plan.id, vec![])?.steps[0].error.is_empty());
    let delete: Plan = serde_json::from_value(ops.process(
        Request::Plan("delete".into(), vec![entry(&moved)?], vec![]),
        &db,
    )?)?;
    let trash = path(&delete.steps[0].dest)?;
    assert!(moved.exists() && !trash.parent().unwrap().exists());
    assert!(
        ops.execute(&db, delete.id, vec![])?.steps[0]
            .error
            .is_empty()
    );
    assert!(!moved.exists());
    assert_eq!(fs::read(trash)?, b"text");
    assert_ne!(entry(trash.parent().unwrap())?.attr & 2, 0);
    drop(db);
    drop(ops);
    let db = Mutex::new(Some(catalog::database(root.path())?));
    let ops = Operations::default();
    for (src, dst) in [
        (trash, moved.as_path()),
        (moved.as_path(), original.as_path()),
    ] {
        let undo: Plan = serde_json::from_value(ops.process(Request::Undo, &db)?)?;
        assert_eq!(undo.steps[0].source.path, s(src));
        assert_eq!(undo.steps[0].dest, s(dst));
        assert!(ops.execute(&db, undo.id, vec![])?.steps[0].error.is_empty());
        assert_eq!(fs::read(dst)?, b"text");
        assert!(!src.exists());
    }
    assert!(!trash.parent().unwrap().exists());
    assert!(ops.process(Request::Undo, &db).is_err());
    Ok(())
}

#[test]
fn undo_from_another_window_invalidates_an_old_preview() -> Result<()> {
    let (root, db, ops) = fixture();
    let file = root.path().join("one");
    let other = root.path().join("two");
    fs::write(&file, "first")?;
    fs::write(&other, "second")?;
    let first = ops.plan("delete".into(), vec![entry(&file)?], vec![])?;
    ops.execute(&db, first.id, vec![])?;
    let previous = ops.undo_plan(&db)?;
    let second = Operations::default();
    let next = second.plan("delete".into(), vec![entry(&other)?], vec![])?;
    second.execute(&db, next.id, vec![])?;
    assert!(ops.execute(&db, previous.id, vec![]).is_err());
    assert!(!file.exists() && !other.exists());
    assert_eq!(ops.undo_plan(&db)?.steps[0].dest, s(&other));
    Ok(())
}

#[test]
fn repeated_copy_undo_keeps_both_archived_copies() -> Result<()> {
    let (root, db, ops) = fixture();
    let source = root.path().join("notes");
    let target = root.path().join("copy.txt");
    for text in ["first", "second"] {
        fs::write(&source, text)?;
        let plan = ops.plan("copy".into(), vec![entry(&source)?], vec![s(&target)])?;
        ops.execute(&db, plan.id, vec![])?;
        let undo = ops.undo_plan(&db)?;
        assert!(ops.execute(&db, undo.id, vec![])?.steps[0].error.is_empty());
        assert!(!target.exists());
    }
    assert_eq!(fs::read(root.path().join("Viter Undo/copy.txt"))?, b"first");
    assert_eq!(
        fs::read(root.path().join("Viter Undo/copy (2).txt"))?,
        b"second"
    );
    Ok(())
}

#[test]
fn deletion_preserves_blocked_or_skipped_items_for_later_restore() -> Result<()> {
    let (root, db, ops) = fixture();
    let dir = root.path().join("directory");
    let file = root.path().join("notes");
    fs::create_dir(&dir)?;
    fs::write(dir.join("nested"), "child")?;
    fs::write(&file, "old")?;
    let p = ops.plan("delete".into(), vec![entry(&dir)?, entry(&file)?], vec![])?;
    let result = ops.execute(&db, p.id, vec![])?;
    assert!(
        result.steps.iter().all(|step| step.error.is_empty()),
        "{result:?}"
    );
    fs::write(&file, "new")?;
    let undo = ops.undo_plan(&db)?;
    assert!(!undo.steps[1].error.is_empty());
    let cmp: Vec<(usize, Entry)> =
        serde_json::from_value(ops.process(Request::Conflicts(undo.id), &db)?)?;
    assert_eq!(cmp, vec![(1, entry(&file)?)]);
    ops.execute(&db, undo.id, vec![1])?;
    assert_eq!(fs::read(dir.join("nested"))?, b"child");
    assert_eq!(fs::read(&file)?, b"new");
    assert_eq!(fs::read(&p.steps[1].dest)?, b"old");
    fs::rename(&file, root.path().join("new"))?;
    let retry = ops.undo_plan(&db)?;
    assert_eq!(retry.steps.len(), 1);
    ops.execute(&db, retry.id, vec![])?;
    assert_eq!(fs::read(file)?, b"old");
    Ok(())
}

#[test]
fn managed_trash_is_not_a_freeform_destination() -> Result<()> {
    let (root, db, ops) = fixture();
    let file = root.path().join("notes");
    fs::write(&file, "first")?;
    assert!(
        ops.plan(
            "delete".into(),
            vec![entry(&file)?],
            vec![s(&root.path().join("unsafe"))]
        )
        .is_err()
    );
    let first = ops.plan("delete".into(), vec![entry(&file)?], vec![])?;
    ops.execute(&db, first.id, vec![])?;
    let archived = path(&first.steps[0].dest)?;
    for p in [archived, archived.parent().unwrap()] {
        assert!(ops.plan("delete".into(), vec![entry(p)?], vec![]).is_err());
    }
    fs::write(&file, "second")?;
    let second = ops.plan("delete".into(), vec![entry(&file)?], vec![])?;
    assert_ne!(first.steps[0].dest, second.steps[0].dest);
    ops.execute(&db, second.id, vec![])?;
    assert_eq!(fs::read(archived)?, b"first");
    assert_eq!(fs::read(&second.steps[0].dest)?, b"second");
    Ok(())
}

#[test]
fn trash_is_excluded_from_sync_and_foreign_folders_are_preserved() -> Result<()> {
    let (root, db, ops) = fixture();
    let source = root.path().join("source");
    let other = root.path().join("other");
    let trash = source.join(".Viter Trash");
    fs::create_dir_all(&trash)?;
    fs::create_dir_all(&other)?;
    let file = source.join("notes.txt");
    fs::write(&file, "still here")?;
    fs::write(trash.join("secret"), "unrelated")?;
    assert!(
        ops.plan("delete".into(), vec![entry(&file)?], vec![])
            .is_err()
    );
    assert_eq!(fs::read(trash.join("secret"))?, b"unrelated");
    assert_eq!(fs::read(&file)?, b"still here");
    let result = ops.process(
        Request::Flow(json!({"op":"sync","paths":[source],"dest":other})),
        &db,
    )?;
    let plan: Plan = serde_json::from_value(result["plan"].clone())?;
    assert_eq!(plan.steps.len(), 1);
    assert_eq!(plan.steps[0].source.path, s(&file));
    Ok(())
}

#[test]
fn undo_failure_rolls_back_filesystem_and_preserves_stack() -> Result<()> {
    let (root, db, ops) = fixture();
    let file = root.path().join("notes");
    fs::write(&file, "text")?;
    let deletion = ops.plan("delete".into(), vec![entry(&file)?], vec![])?;
    ops.execute(&db, deletion.id, vec![])?;
    let undo = ops.undo_plan(&db)?;
    db.lock().unwrap().as_ref().unwrap().execute_batch(
        "CREATE TRIGGER refuse_undo BEFORE DELETE ON undo_files BEGIN SELECT RAISE(ABORT,'test'); END;"
    )?;
    assert!(!ops.execute(&db, undo.id, vec![])?.steps[0].error.is_empty());
    assert!(!file.exists());
    assert_eq!(fs::read(&deletion.steps[0].dest)?, b"text");
    assert!(ops.undo_plan(&db).is_ok());
    Ok(())
}

#[test]
fn keep_both_compares_original_destination_and_protects_it() -> Result<()> {
    let (root, db, ops) = fixture();
    let file = root.path().join("notes");
    let occupied = root.path().join("other");
    fs::write(&file, "text")?;
    fs::write(&occupied, "existing")?;
    let plan = ops.plan("move".into(), vec![entry(&file)?], vec![s(&occupied)])?;
    assert!(plan.steps[0].conflict);
    let cmp: Vec<(usize, Entry)> =
        serde_json::from_value(ops.process(Request::Conflicts(plan.id), &db)?)?;
    assert_eq!(cmp, vec![(0, entry(&occupied)?)]);
    ops.execute(&db, plan.id, vec![])?;
    assert!(ops.process(Request::Conflicts(plan.id), &db).is_err());
    assert_eq!(fs::read(occupied)?, b"existing");
    assert_eq!(fs::read(&plan.steps[0].dest)?, b"text");
    Ok(())
}
#[test]
fn proposals_are_checked_before_writing() {
    let (d, db, o) = fixture();
    let src = d.path().join("notes.md");
    fs::write(&src, "hello").unwrap();
    let entry = entry(&src).unwrap();
    let call = |options| o.process(Request::Flow(options), &db);
    let tag = json!({"op":"labels","labels":[[entry,"Work"]]});
    call(tag.clone()).unwrap();
    assert_eq!(
        call(json!({"op":"entries","paths":[src]})).unwrap()[0]["tags"],
        "Work"
    );
    fs::write(&src, "changed").unwrap();
    assert!(call(tag).is_err());
    let dest = d.path().join("result.txt");
    let save = json!({"op":"export","dest":dest,"replacement":"Текст"});
    call(save.clone()).unwrap();
    assert!(call(save).is_err());
    assert_eq!(fs::read_to_string(dest).unwrap(), "Текст");
    assert!(
        call(json!({"op":"export","dest":d.path().join("script.cmd"),"replacement":"no"})).is_err()
    );
}
#[test]
fn windows_names() {
    for name in [
        "con.txt",
        "LPT9",
        "prn .txt",
        "COM¹.exe",
        "file:ads",
        "../a",
        "x?",
        "x.",
        "x ",
        "..",
        "",
    ] {
        assert!(valid_name(name).is_err(), "{name}")
    }
    for name in [
        "Їжак 02.txt",
        "🦔.rs",
        "літній звіт",
        "Звіт 2",
        ".gitignore",
    ] {
        valid_name(name).unwrap()
    }
}

#[test]
fn restartable_queue_and_undo() {
    let (d, db, o) = fixture();
    let src = d.path().join("big.bin");
    let dest = d.path().join("out.bin");
    fs::write(&src, vec![42u8; 4 << 20]).unwrap();
    let p = o
        .plan("copy".into(), vec![entry(&src).unwrap()], vec![s(&dest)])
        .unwrap();
    o.control(&db, "limit", 0, 1024).unwrap();
    std::thread::scope(|scope| {
        let task = scope.spawn(|| o.execute(&db, p.id, vec![]).unwrap());
        for _ in 0..300 {
            if o.control(&db, "queue", 0, 0).unwrap()["bytes"]
                .as_u64()
                .unwrap()
                > 0
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10))
        }
        o.control(&db, "pause", 0, 0).unwrap();
        let q = o.control(&db, "queue", 0, 0).unwrap();
        o.control(&db, "stop", 0, 0).unwrap();
        assert!(q["paused"].as_bool().unwrap() && q["bytes"].as_u64().unwrap() > 0);
        assert!(!task.join().unwrap().steps[0].error.is_empty());
    });
    assert!(!dest.exists());
    let fresh = Operations::default();
    let q = fresh.control(&db, "queue", 0, 0).unwrap();
    let id = q["jobs"][0][0].as_i64().unwrap();
    let result = fresh.control(&db, "retry", id, 0).unwrap();
    assert_eq!(result["steps"][0]["error"], "");
    assert_eq!(
        analysis::hash(&src).unwrap(),
        analysis::hash(&dest).unwrap()
    );
    let undo = fresh.process(Request::Undo, &db).unwrap();
    let done = fresh
        .execute(&db, undo["id"].as_u64().unwrap() as u32, vec![])
        .unwrap();
    assert!(done.steps[0].error.is_empty());
    assert!(!dest.exists() && src.exists() && d.path().join("Viter Undo/out.bin").exists());
}
#[test]
fn failed_transfer_does_not_clear_undo() -> Result<()> {
    let (d, db, ops) = fixture();
    let source = d.path().join("source");
    let moved = d.path().join("renamed");
    let copy = d.path().join("copy");
    fs::write(&source, "original")?;
    let p = ops.plan("move".into(), vec![entry(&source)?], vec![s(&moved)])?;
    ops.execute(&db, p.id, vec![])?;
    let p = ops.plan("copy".into(), vec![entry(&moved)?], vec![s(&copy)])?;
    fs::write(&copy, "occupied")?;
    assert!(!ops.execute(&db, p.id, vec![])?.steps[0].error.is_empty());
    let undo: Plan = serde_json::from_value(ops.process(Request::Undo, &db)?)?;
    ops.execute(&db, undo.id, vec![])?;
    assert_eq!(fs::read(source)?, b"original");
    assert_eq!(fs::read(copy)?, b"occupied");
    Ok(())
}
#[test]
fn split_join_links_regex() {
    let (d, db, o) = fixture();
    let src = d.path().join("тест-21.txt");
    fs::write(&src, b"abcdefg").unwrap();
    let e = entry(&src).unwrap();
    let call = |v| o.process(Request::Flow(v), &db);
    let rename=call(json!({"op":"rename","paths":[src],"pattern":"-(\\d+)","replacement":" $1","template":"{n:003} {name}.{ext}","start":2})).unwrap();
    assert!(
        rename["steps"][0]["dest"]
            .as_str()
            .unwrap()
            .ends_with("002 тест 21.txt")
    );
    let dst = d.path().join("part");
    assert_eq!(
        call(json!({"op":"split","paths":[src],"dest":dst,"size":3,"version":[e.version]}))
            .unwrap(),
        3
    );
    let parts: Vec<_> = (1..=3)
        .map(|i| entry(&d.path().join(format!("part.part{i:05}"))).unwrap())
        .collect();
    let out = d.path().join("joined");
    let join = json!({"op":"join","paths":parts.iter().map(|p|&p.path).collect::<Vec<_>>(),"version":parts.iter().map(|p|&p.version).collect::<Vec<_>>(),"dest":out});
    call(join.clone()).unwrap();
    assert!(call(join).is_err());
    assert_eq!(fs::read(out).unwrap(), b"abcdefg");
    let link = d.path().join("hard");
    call(json!({"op":"hard","paths":[src],"dest":link,"version":[e.version]})).unwrap();
    assert_eq!(identity(&src).unwrap(), identity(&link).unwrap());
}
#[test]
fn sync_and_rules() {
    let (d, db, o) = fixture();
    let a = d.path().join("left");
    let b = d.path().join("right");
    fs::create_dir_all(a.join("nested/sub")).unwrap();
    fs::create_dir(&b).unwrap();
    fs::write(a.join("nested/sub/only.txt"), "test").unwrap();
    fs::write(b.join("photo.JPG"), "image").unwrap();
    fs::write(a.join("same.txt"), "before").unwrap();
    fs::write(b.join("same.txt"), "after").unwrap();
    let r = o
        .process(
            Request::Flow(json!({"op":"sync","paths":[a],"dest":b,"both":true})),
            &db,
        )
        .unwrap();
    assert_eq!(r["conflicts"].as_array().unwrap().len(), 1);
    o.execute(&db, r["plan"]["id"].as_u64().unwrap() as u32, vec![])
        .unwrap();
    assert!(a.join("photo.JPG").exists() && b.join("nested/sub/only.txt").exists());
    assert_eq!(fs::read_to_string(b.join("same.txt")).unwrap(), "after");
    let r = o
        .process(
            Request::Flow(
                json!({"op":"rules","dest":b,"rule":[{"extensions":"jpg","folder":"Pictures"}]}),
            ),
            &db,
        )
        .unwrap();
    assert_eq!(r.as_array().unwrap().len(), 1);
    assert!(!b.join("Pictures").exists());
}
#[test]
fn sync_skips_subtrees_blocked_by_a_file() -> Result<()> {
    let (d, db, ops) = fixture();
    let left = d.path().join("left");
    let right = d.path().join("right");
    fs::create_dir_all(left.join("blocked/deeper"))?;
    fs::create_dir_all(right.join("reverse/deeper"))?;
    fs::write(left.join("blocked/deeper/document"), "important")?;
    fs::write(right.join("reverse/deeper/document"), "important")?;
    fs::write(right.join("blocked"), "existing")?;
    fs::write(left.join("reverse"), "existing")?;
    fs::write(left.join("safe"), "allowed")?;
    let result = ops.process(
        Request::Flow(json!({"op":"sync","paths":[left],"dest":right,"both":true})),
        &db,
    )?;
    assert_eq!(result["conflicts"].as_array().unwrap().len(), 2);
    let plan: Plan = serde_json::from_value(result["plan"].clone())?;
    assert_eq!(plan.steps.len(), 1);
    assert_eq!(plan.steps[0].source.name, "safe");
    Ok(())
}
#[test]
fn folder_rename_keeps_nested_tags_and_expires_only_its_index() -> Result<()> {
    let (d, db, ops) = fixture();
    let base = d.path().join("root");
    let old = base.join("ї_%");
    let new = base.join("renamed");
    let sibling = base.join("ї_%2");
    fs::create_dir_all(old.join("nested"))?;
    fs::create_dir(&sibling)?;
    let tagged = old.join("nested").join("note.txt");
    let other = sibling.join("note.txt");
    fs::write(&tagged, "one")?;
    fs::write(&other, "two")?;
    {
        let mut guard = db.lock().unwrap();
        let c = guard.as_mut().unwrap();
        catalog::tag(c, &entry(&tagged)?, "Important")?;
        catalog::tag(c, &entry(&other)?, "Separate")?;
        catalog::index(c, &s(&base))?;
    }
    let plan = ops.plan("rename".into(), vec![entry(&old)?], vec![s(&new)])?;
    assert!(ops.execute(&db, plan.id, vec![])?.steps[0].error.is_empty());
    let renamed = new.join("nested").join("note.txt");
    let result = ops.process(
        Request::Flow(json!({"op":"entries","paths":[renamed,other]})),
        &db,
    )?;
    assert_eq!(result[0]["tags"], "Important");
    assert_eq!(result[1]["tags"], "Separate");
    let guard = db.lock().unwrap();
    let db = guard.as_ref().unwrap();
    let count = |file: &Path| {
        db.query_row(
            "SELECT count(*) FROM catalog.files WHERE path=?",
            [s(file)],
            |r| r.get::<_, i64>(0),
        )
    };
    assert_eq!(count(&tagged)?, 0);
    assert_eq!(count(&other)?, 1);
    Ok(())
}
#[test]
fn organize_and_restore() {
    let (dir, db, ops) = fixture();
    let root = dir.path();
    let images = root.join("Зображення");
    fs::create_dir(&images).unwrap();
    let conflict = images.join("Полонина.png");
    fs::write(&conflict, b"original").unwrap();
    let mut items = vec![];
    let mut dests = vec![];
    let mut hashes = vec![];
    for (name, size, group) in [
        ("Полонина.png", 4800000, "Зображення"),
        ("Мотив.png", 1300000, "Зображення"),
        ("Карпати.jpg", 6400000, "Зображення"),
        ("Слайди.pdf", 2100000, "Документи"),
        ("Договір.pdf", 1800000, "Документи"),
        ("Шрифти.zip", 8400000, "Архіви"),
    ] {
        let src = root.join(name);
        fs::write(&src, vec![items.len() as u8; size]).unwrap();
        items.push(entry(&src).unwrap());
        dests.push(s(&root.join(group).join(name)));
        hashes.push(analysis::hash(&src).unwrap());
    }
    let p = ops
        .plan("move".into(), items.clone(), dests.clone())
        .unwrap();
    assert!(!root.join("Документи").exists());
    assert!(p.steps[0].dest.ends_with("Полонина (2).png"));
    let result = ops.execute(&db, p.id, vec![]).unwrap();
    assert!(ops.execute(&db, p.id, vec![]).is_err());
    for (i, step) in result.steps.iter().enumerate() {
        assert!(step.error.is_empty(), "{}", step.error);
        assert_eq!(analysis::hash(Path::new(&step.dest)).unwrap(), hashes[i]);
    }
    assert_eq!(fs::read(conflict).unwrap(), b"original");
    let undo: Plan = serde_json::from_value(ops.process(Request::Undo, &db).unwrap()).unwrap();
    let r = ops.execute(&db, undo.id, vec![]).unwrap();
    assert!(r.steps.iter().all(|s| s.error.is_empty()));
    for (i, e) in items.iter().enumerate() {
        assert_eq!(analysis::hash(Path::new(&e.path)).unwrap(), hashes[i])
    }
    let p = ops.plan("move".into(), items.clone(), dests).unwrap();
    fs::write(&items[0].path, "changed").unwrap();
    let r = ops.execute(&db, p.id, (1..6).collect()).unwrap();
    assert!(r.steps[0].error.contains("StalePlan"));
    assert!(Path::new(&items[0].path).exists());
}
#[test]
fn conflict_and_copy() {
    let (d, db, ops) = fixture();
    let a = d.path().join("A.txt");
    let b = d.path().join("B.txt");
    fs::write(&a, "A").unwrap();
    let prepare = || {
        ops.plan("copy".into(), vec![entry(&a).unwrap()], vec![s(&b)])
            .unwrap()
    };
    let p = prepare();
    fs::write(&b, "B").unwrap();
    let r = ops.execute(&db, p.id, vec![]).unwrap();
    assert!(!r.steps[0].error.is_empty());
    assert_eq!(fs::read(&b).unwrap(), b"B");
    let r = ops.execute(&db, prepare().id, vec![]).unwrap();
    assert!(r.steps[0].error.is_empty(), "{}", r.steps[0].error);
    assert_eq!(fs::read(&r.steps[0].dest).unwrap(), b"A");
    assert!(a.exists());
}
#[test]
fn rename_conflict_offers_comparison_and_a_free_name() -> Result<()> {
    let (dir, db, ops) = fixture();
    let src = dir.path().join("incoming.txt");
    let occupied = dir.path().join("report.txt");
    fs::write(&src, "new")?;
    fs::write(&occupied, "original")?;
    let plan = ops.plan("rename".into(), vec![entry(&src)?], vec![s(&occupied)])?;
    assert!(plan.steps[0].conflict && plan.steps[0].error.is_empty());
    assert_eq!(
        ops.process(Request::Conflicts(plan.id), &db)?,
        json!([[0, entry(&occupied)?]])
    );
    let result = ops.execute(&db, plan.id, vec![])?;
    assert!(result.steps[0].error.is_empty());
    assert_eq!(fs::read(dir.path().join("report (2).txt"))?, b"new");
    assert_eq!(fs::read(&occupied)?, b"original");
    let undo = ops.undo_plan(&db)?;
    assert!(ops.execute(&db, undo.id, vec![])?.steps[0].error.is_empty());
    assert_eq!(fs::read(&src)?, b"new");
    Ok(())
}
#[test]
fn rename_cycle() {
    let (d, db, o) = fixture();
    let a = d.path().join("A.txt");
    let b = d.path().join("B.txt");
    fs::write(&a, "A").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(25));
    fs::write(&b, "B").unwrap();
    let p = o
        .plan(
            "rename".into(),
            vec![entry(&a).unwrap(), entry(&b).unwrap()],
            vec![s(&b), s(&a)],
        )
        .unwrap();
    let result = o.execute(&db, p.id, vec![]).unwrap();
    assert!(
        result.steps.iter().all(|s| s.error.is_empty()),
        "{result:?}"
    );
    assert_eq!(fs::read(&a).unwrap(), b"B");
    assert_eq!(fs::read(&b).unwrap(), b"A");
    let undo: Plan = serde_json::from_value(o.process(Request::Undo, &db).unwrap()).unwrap();
    o.execute(&db, undo.id, vec![]).unwrap();
    assert_eq!(fs::read(&a).unwrap(), b"A");
    let p = o
        .plan(
            "rename".into(),
            vec![entry(&a).unwrap()],
            vec![s(&d.path().join("a.txt"))],
        )
        .unwrap();
    assert!(
        o.execute(&db, p.id, vec![]).unwrap().steps[0]
            .error
            .is_empty()
    );
}
#[test]
fn locked_cycle_restores_staged_files() -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let (d, db, ops) = fixture();
    let a = d.path().join("first");
    let b = d.path().join("second");
    fs::write(&a, "one")?;
    fs::write(&b, "two")?;
    let plan = ops.plan(
        "rename".into(),
        vec![entry(&a)?, entry(&b)?],
        vec![s(&b), s(&a)],
    )?;
    let _lock = fs::OpenOptions::new().read(true).share_mode(1).open(&b)?;
    let error = ops.execute(&db, plan.id, vec![]).unwrap_err();
    assert!(error.to_string().contains("Rolled back"), "{error:#}");
    assert_eq!(fs::read(&a)?, b"one");
    assert_eq!(fs::read(&b)?, b"two");
    assert_eq!(ops.process(Request::Recovery, &db)?, 0);
    Ok(())
}
#[test]
fn rename_cycle_restores_names_after_metadata_error() -> Result<()> {
    let (d, db, ops) = fixture();
    let a = d.path().join("first");
    let b = d.path().join("second");
    fs::write(&a, "one")?;
    fs::write(&b, "two")?;
    let plan = ops.plan(
        "rename".into(),
        vec![entry(&a)?, entry(&b)?],
        vec![s(&b), s(&a)],
    )?;
    {
        let guard = db.lock().unwrap();
        let c = guard.as_ref().unwrap();
        catalog::tag(c, &entry(&a)?, "First")?;
        c.execute_batch("CREATE TRIGGER test_fail BEFORE UPDATE ON tags BEGIN SELECT RAISE(ABORT, 'failed'); END;")?;
    }
    let error = ops.execute(&db, plan.id, vec![]).unwrap_err();
    assert!(error.to_string().contains("Rolled back"), "{error:#}");
    assert_eq!(fs::read(&a)?, b"one");
    assert_eq!(fs::read(&b)?, b"two");
    let result = ops.process(Request::Flow(json!({"op":"entries","paths":[a]})), &db)?;
    assert_eq!(result[0]["tags"], "First");
    let dest = d.path().join("other");
    let single = ops.plan("move".into(), vec![entry(&a)?], vec![s(&dest)])?;
    assert!(
        !ops.execute(&db, single.id, vec![])?.steps[0]
            .error
            .is_empty()
    );
    assert_eq!(fs::read(&a)?, b"one");
    assert!(!dest.exists());
    Ok(())
}
#[test]
fn undo_changed() {
    let (d, db, o) = fixture();
    let a = d.path().join("file");
    let b = d.path().join("moved");
    fs::write(&a, "1").unwrap();
    let p = o
        .plan("move".into(), vec![entry(&a).unwrap()], vec![s(&b)])
        .unwrap();
    o.execute(&db, p.id, vec![]).unwrap();
    fs::write(&b, "new contents").unwrap();
    assert!(o.process(Request::Undo, &db).is_err());
    assert!(!a.exists())
}
#[test]
fn duplicate_identity() {
    let (d, _, _) = fixture();
    let a = d.path().join("a");
    let b = d.path().join("b");
    let c = d.path().join("c");
    let h = d.path().join("h");
    fs::write(&a, "alpha").unwrap();
    fs::write(&b, "alpha").unwrap();
    fs::write(&c, "bravo").unwrap();
    fs::hard_link(&a, &h).unwrap();
    let result =
        analysis::duplicates([a, b, c, h].iter().map(|p| entry(p).unwrap()).collect()).unwrap();
    assert_eq!(result.matches(" = ").count(), 1);
    assert!(result.contains("Hard link"));
}
#[test]
fn zip_traversal_and_preview() {
    let (d, _, _) = fixture();
    let a = d.path().join("evil.zip");
    let mut z = zip::ZipWriter::new(fs::File::create_new(&a).unwrap());
    z.start_file("../escape", zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(b"danger").unwrap();
    z.finish().unwrap();
    assert!(archive::unpack(&a, &d.path().join("out"), &AtomicBool::new(false)).is_err());
    assert!(!d.path().join("escape").exists());
    let p = d.path().join("unsafe.html");
    fs::write(&p, b"<script>alert('bad')</script>").unwrap();
    let e = entry(&p).unwrap();
    let (src, text) = preview::preview(&e.path, &e.version, 500).unwrap();
    assert!(src.is_empty());
    assert!(text.starts_with("<script>"));
    let bad = d.path().join("bad.png");
    fs::write(&bad, "oops").unwrap();
    let e = entry(&bad).unwrap();
    assert!(preview::preview(&e.path, &e.version, 100).is_err())
}
#[test]
fn search_index_and_sort() {
    let (d, db, _) = fixture();
    let root = d.path().join("set");
    fs::create_dir(&root).unwrap();
    let mut guard = db.lock().unwrap();
    let c = guard.as_mut().unwrap();
    c.execute_batch("CREATE VIRTUAL TABLE temp.fts_test USING fts5(name,tokenize='trigram');")
        .unwrap();
    let query = |scope, text: &str| Query {
        path: s(&root),
        scope,
        text: text.into(),
        ..Default::default()
    };
    let latest = AtomicU32::new(0);
    assert!(
        catalog::list(c, query(0, ""), &latest)
            .unwrap()
            .items
            .is_empty()
    );
    for name in ["звіт 10.txt", "звіт 2.txt", "Їжак 🦔.txt"] {
        fs::write(root.join(name), "a").unwrap()
    }
    let l = catalog::list(c, query(0, "звіт"), &latest).unwrap();
    assert_eq!(l.items[0].name, "звіт 2.txt");
    catalog::tag(c, &l.items[0], "Україна").unwrap();
    assert_eq!(
        catalog::list(c, query(0, "tag:україна"), &latest)
            .unwrap()
            .total,
        1
    );
    assert_eq!(catalog::index(c, &s(&root)).unwrap(), 3);
    assert_eq!(catalog::list(c, query(2, "їж"), &latest).unwrap().total, 1);
    assert_eq!(
        catalog::list(c, query(2, "Їжак"), &latest).unwrap().total,
        1
    );
    assert_eq!(catalog::index(c, &s(&root)).unwrap(), 3);
    latest.store(1, Ordering::Relaxed);
    assert!(catalog::list(c, query(0, ""), &latest).is_err());
}

#[test]
fn archive_roundtrip() {
    let (d, _, _) = fixture();
    let f = d.path().join("Їжак.txt");
    fs::write(&f, b"abc").unwrap();
    let z = d.path().join("a.zip");
    let out = d.path().join("out");
    let stop = AtomicBool::new(false);
    archive::pack(&[entry(&f).unwrap()], &z, &stop).unwrap();
    archive::unpack(&z, &out, &stop).unwrap();
    assert_eq!(fs::read(out.join("Їжак.txt")).unwrap(), b"abc");
}
#[test]
fn permission_error_preserves_source() {
    use std::os::windows::fs::OpenOptionsExt;
    let (d, db, o) = fixture();
    let a = d.path().join("locked");
    let b = d.path().join("new");
    fs::write(&a, "keep").unwrap();
    let p = o
        .plan("move".into(), vec![entry(&a).unwrap()], vec![s(&b)])
        .unwrap();
    let _lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&a)
        .unwrap();
    let r = o.execute(&db, p.id, vec![]).unwrap();
    assert!(!r.steps[0].error.is_empty());
    assert_eq!(fs::read(a).unwrap(), b"keep");
    assert!(!b.exists());
}
#[test]
#[ignore = "Creates 10,000 isolated files"]
fn benchmark_directory() {
    let (d, db, _) = fixture();
    let root = d.path().join("benchmark");
    fs::create_dir(&root).unwrap();
    for n in 0..10000 {
        fs::File::create_new(root.join(format!("файл {n}.txt"))).unwrap();
    }
    let mut times = Vec::new();
    for _ in 0..21 {
        let t = std::time::Instant::now();
        let result = catalog::list(
            db.lock().unwrap().as_ref().unwrap(),
            Query {
                path: s(&root),
                ..Default::default()
            },
            &AtomicU32::new(0),
        )
        .unwrap();
        assert_eq!(result.total, 10000);
        times.push(t.elapsed().as_millis())
    }
    let first = times.remove(0);
    times.sort();
    println!(
        "10k native first={first}ms warm n=20 p50={}ms p95={}ms",
        times[9], times[18]
    );
}

#[test]
fn cpu_renders_local_pdf() {
    let (d, _, _) = fixture();
    let path = d.path().join("sample.pdf");
    let mut pdf = "%PDF-1.4\n".to_string();
    let mut offsets = Vec::new();
    for obj in [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << >> /Contents 4 0 R >>",
        "<< /Length 0 >>\nstream\n\nendstream",
    ] {
        offsets.push(pdf.len());
        pdf += &format!("{} 0 obj\n{obj}\nendobj\n", offsets.len());
    }
    let xref = pdf.len();
    pdf += "xref\n0 5\n0000000000 65535 f \n";
    for n in offsets {
        pdf += &format!("{n:010} 00000 n \n")
    }
    pdf += &format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n");
    fs::write(&path, pdf).unwrap();
    let e = entry(&path).unwrap();
    let (url, label) = preview::pdf(&e.path, &e.version, 0).unwrap();
    assert_eq!(label, "1 / 1");
    assert!(url.starts_with("data:image/png;base64,iVBOR"));
}
#[test]
fn notifications() {
    let (d, _, _) = fixture();
    let watch = Watch::new(&Query {
        path: s(d.path()),
        ..Default::default()
    })
    .unwrap();
    fs::write(d.path().join("watch.txt"), "test").unwrap();
    for _ in 0..50 {
        if watch.changed() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10))
    }
    panic!("Missing notification")
}

#[test]
#[ignore = "Builds a disposable 100k-row metadata index"]
fn benchmark_index() {
    let (_d, db, _) = fixture();
    let mut c = db.lock().unwrap();
    let c = c.as_mut().unwrap();
    let started = std::time::Instant::now();
    let tx = c.transaction().unwrap();
    {
        let mut file = tx
            .prepare("INSERT INTO catalog.files(path,data) VALUES(?,?)")
            .unwrap();
        let mut name = tx
            .prepare("INSERT INTO catalog.names(rowid,name) VALUES(?,?)")
            .unwrap();
        for i in 0..100000 {
            let filename = if i % 2000 == 0 {
                format!("смерека {i}.txt")
            } else {
                format!("файл {i}.txt")
            };
            let item = Entry {
                path: format!(r"C:\Synthetic\{filename}"),
                name: filename.clone(),
                ..Default::default()
            };
            file.execute(params![item.path, serde_json::to_string(&item).unwrap()])
                .unwrap();
            name.execute(params![tx.last_insert_rowid(), filename])
                .unwrap();
        }
    }
    tx.commit().unwrap();
    let build = started.elapsed().as_millis();
    let mut times = Vec::new();
    for _ in 0..21 {
        let t = std::time::Instant::now();
        let result = catalog::list(
            c,
            Query {
                text: "Смерека".into(),
                scope: 2,
                ..Default::default()
            },
            &AtomicU32::new(0),
        )
        .unwrap();
        assert_eq!(result.total, 50);
        times.push(t.elapsed().as_micros())
    }
    let first = times.remove(0);
    times.sort();
    println!(
        "100k synthetic build={build}ms first={first}us warm n=20 p50={}us p95={}us",
        times[9], times[18]
    );
}

#[test]
fn cross_folder_shelf_conflict() {
    let (root, db, ops) = fixture();
    let target = root.path().join("Target");
    fs::create_dir(&target).unwrap();
    let mut items = vec![];
    let mut dests = vec![];
    for (i, name) in ["talk.pptx", "mountains.jpg", "mountains.jpg", "data.xlsx"]
        .into_iter()
        .enumerate()
    {
        let dir = root.path().join(format!("source{i}"));
        fs::create_dir(&dir).unwrap();
        let file = dir.join(name);
        fs::write(&file, [i as u8]).unwrap();
        items.push(entry(&file).unwrap());
        dests.push(s(&target.join(name)));
    }
    let p = ops.plan("copy".into(), items, dests).unwrap();
    assert!(p.steps[2].dest.ends_with("mountains (2).jpg"));
    let r = ops.execute(&db, p.id, vec![]).unwrap();
    for s in r.steps {
        assert!(s.error.is_empty(), "{}", s.error);
        assert_eq!(fs::read(s.source.path).unwrap(), fs::read(s.dest).unwrap())
    }
}
#[test]
fn thumbnail_and_bom() {
    let (d, _, _) = fixture();
    let p = d.path().join("small.png");
    image::RgbImage::new(320, 200).save(&p).unwrap();
    let e = entry(&p).unwrap();
    let (url, dims) = preview::preview(&e.path, &e.version, 100).unwrap();
    assert_eq!(dims, "320 × 200");
    assert!(url.starts_with("data:image/jpeg;base64,"));
    let p = d.path().join("text.txt");
    let data: Vec<_> = "\u{feff}ҐЇЄ"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write(&p, data).unwrap();
    let e = entry(&p).unwrap();
    assert_eq!(preview::preview(&e.path, &e.version, 100).unwrap().1, "ҐЇЄ");
}

#[test]
#[ignore = "Creates 100,000 isolated files"]
fn stress_directory() {
    let (dir, db, _) = fixture();
    let root = dir.path().join("large");
    fs::create_dir(&root).unwrap();
    for i in 0..100000 {
        fs::File::create_new(root.join(format!("report {i}.txt"))).unwrap();
    }
    let start = std::time::Instant::now();
    let rows = catalog::list(
        db.lock().unwrap().as_ref().unwrap(),
        Query {
            path: s(&root),
            ..Default::default()
        },
        &AtomicU32::new(0),
    )
    .unwrap();
    println!("100k native list {:?}", start.elapsed());
    assert_eq!(rows.total, 100000);
    assert_eq!(rows.items[99999].name, "report 99999.txt");
    let mut pending = crate::Pages::new(rows);
    assert_eq!(pending.take(1024).items.len(), 1024);
    for _ in 1..97 {
        pending.take(1024);
    }
    assert_eq!(pending.take(1024).items.len(), 672);
}
