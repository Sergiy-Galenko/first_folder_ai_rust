use super::*;
#[test]
fn edit_with_conflict_and_binary_guard() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("Їжак.md");
    std::fs::write(&p, "рядок").unwrap();
    let before = text(&p).unwrap();
    let key = before["digest"].as_str().unwrap();
    write(&p, key, "новий").unwrap();
    assert!(write(&p, key, "stale").is_err());
    assert_eq!(text(&p).unwrap()["text"], "новий");
    std::fs::write(&p, [0u8, 3]).unwrap();
    assert!(text(&p).is_err());
}
#[test]
fn sqlite_read_only_and_identifier() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("test.db");
    Connection::open(&p)
        .unwrap()
        .execute_batch("CREATE TABLE \"my table\"(n,t); INSERT INTO \"my table\" VALUES(123,'abc')")
        .unwrap();
    assert_eq!(sqlite(&p, "my table", 0).unwrap()["data"][0][1], "abc");
    assert!(sqlite(&p, "my table; DROP TABLE", 0).is_err());
    assert_eq!(sqlite(&p, "", 0).unwrap(), json!(["my table"]));
}
#[test]
fn nested_sizes_and_duplicates() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    std::fs::create_dir_all(root.join("sub/empty")).unwrap();
    for name in ["a.txt", "sub/b.txt", "sub/c.txt"] {
        std::fs::write(
            root.join(name),
            if name.ends_with("c.txt") {
                "xyz"
            } else {
                "abc"
            },
        )
        .unwrap()
    }
    let report = disk::Scanner::default().run(root, true, 90).unwrap();
    assert_eq!(report["total"], 9);
    assert_eq!(report["emptyCount"], 1);
    assert_eq!(report["copies"], 1);
    assert_eq!(report["folders"][0][0], 6);
    assert_eq!(report["categories"]["Documents"], 9);
    std::fs::write(root.join("sub/empty/zero.bin"), []).unwrap();
    let next = disk::Scanner::default().run(root, false, 180).unwrap();
    assert_eq!(next["emptyCount"], 0);
    assert_eq!(next["copies"], 0);
}
#[test]
fn git_worktree() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    if git(p, &["init", "-q"]).is_err() {
        return;
    }
    std::fs::write(p.join("abc.txt"), "abc").unwrap();
    assert_eq!(git_status(p).unwrap()["files"][0][0], "??");
    git(p, &["add", "abc.txt"]).unwrap();
    assert!(
        git(p, &["diff", "--cached", "--", "abc.txt"])
            .unwrap()
            .contains("+abc")
    );
}
#[test]
fn private_history() {
    let db = Mutex::new(Some(Connection::open_in_memory().unwrap()));
    disk::history(&db, true).unwrap();
    assert!(
        !db.lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .table_exists(None, "space")
            .unwrap()
    );
    disk::history(&db, false).unwrap();
    assert!(
        db.lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .table_exists(None, "space")
            .unwrap()
    );
}
#[test]
#[ignore = "hardware integration"]
fn storage_health() {
    let report = disk::smart().unwrap();
    assert!(report["drives"].is_array());
    for d in report["drives"].as_array().unwrap() {
        println!(
            "{} drives counters: temp={} wear={} hours={}",
            d["bus"],
            d["temp"].is_number(),
            d["wear"].is_number(),
            !d["hours"].is_null()
        );
    }
}
