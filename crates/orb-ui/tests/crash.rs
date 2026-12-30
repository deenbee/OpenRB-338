//! The crash hook end to end (task-157): `OpenRB-338 --debug-panic` panics on purpose before any
//! window, with the box off (`ORB_UI_NO_CRASH_DIALOG`) and the log folder a temp folder
//! (`ORB_UI_LOG_DIR`, so the user's real log folder is never written). The process exits with
//! 101, stderr has the panic text, and one `crash-*.log` appears with the fields. A panic on a
//! thread that loads a module leaves a log and does not end the process (task-251).

#[path = "../../../tests/common/command.rs"]
mod command;
use command::test_command;
use orb_player::modules::LOAD_THREAD;

/// Not a test of its own: [`a_module_load_that_panics_ends_nothing`] runs it in a process of its
/// own, because the hook is the process's.
#[test]
#[ignore = "run by a_module_load_that_panics_ends_nothing"]
fn child_with_the_hook() {
    // (`--ignored` by hand, without the folders of the test, does nothing)
    if std::env::var_os("ORB_UI_LOG_DIR").is_none() {
        return;
    }
    orb_ui::crash::install("1.2.3");
    // twice, one after the other: the first does not leave the hook as if it still worked
    for n in 1..=2 {
        let load = std::thread::Builder::new().name(LOAD_THREAD.into());
        let load = load.spawn(move || panic!("load {n} broke")).unwrap();
        assert!(load.join().is_err());
    }
    println!("still here");
    // any other thread ends the process
    let other = std::thread::spawn(|| panic!("another thread broke"));
    let _ = other.join();
    println!("never here");
}

#[test]
fn a_module_load_that_panics_ends_nothing() {
    let t = tempfile::tempdir().unwrap();
    let logs = t.path().join("logs");
    let o = test_command(std::env::current_exe().unwrap())
        .args(["--exact", "child_with_the_hook", "--ignored", "--nocapture"])
        .env("ORB_UI_LOG_DIR", &logs)
        .env("ORB_UI_NO_CRASH_DIALOG", "1")
        .env("ORB_UI_CONFIG", t.path().join("ui.toml"))
        .env("HOME", t.path())
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("still here"), "{o:?}");
    assert!(!out.contains("never here"), "{o:?}");
    assert_eq!(o.status.code(), Some(101), "{o:?}");
    let mut found: Vec<_> = std::fs::read_dir(&logs)
        .unwrap()
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .map(|log| {
            let line = |k: &str| log.lines().find_map(|l| l.strip_prefix(k)).unwrap();
            format!("{}: {}", line("thread:   "), line("message:  "))
        })
        .collect();
    found.sort();
    let want = [
        "<unnamed>: another thread broke".to_string(),
        format!("{LOAD_THREAD}: load 1 broke"),
        format!("{LOAD_THREAD}: load 2 broke"),
    ];
    assert_eq!(found, want);
}

fn run(log_dir: &std::path::Path, home: &std::path::Path) -> std::process::Output {
    test_command(env!("CARGO_BIN_EXE_OpenRB-F38"))
        .arg("--debug-panic")
        .env("ORB_UI_LOG_DIR", log_dir)
        .env("ORB_UI_NO_CRASH_DIALOG", "1")
        // nothing of the user's: a settings file and a home that are temp
        .env("ORB_UI_CONFIG", home.join("ui.toml"))
        .env("HOME", home)
        .output()
        .unwrap()
}

#[test]
fn a_deliberate_panic_exits_101_and_writes_the_log() {
    let t = tempfile::tempdir().unwrap();
    let logs = t.path().join("logs");
    let o = run(&logs, t.path());
    assert_eq!(o.status.code(), Some(101), "{o:?}");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("--debug-panic: a deliberate panic"), "{err}");
    assert!(err.contains("crash log saved to"), "{err}");

    let files: Vec<_> = std::fs::read_dir(&logs)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1, "{files:?}");
    let name = files[0].file_name().unwrap().to_str().unwrap();
    assert!(
        name.starts_with("crash-") && name.ends_with(".log"),
        "{name}"
    );
    let log = std::fs::read_to_string(&files[0]).unwrap();
    for want in [
        "OpenRB-338 crash log",
        "UTC",
        "version:  ",
        "thread:   main",
        "message:  --debug-panic: a deliberate panic",
        "main.rs:",
        "backtrace:",
        std::env::consts::OS,
        std::env::consts::ARCH,
    ] {
        assert!(log.contains(want), "{want}\n{log}");
    }
    // a backtrace with a frame of the hook, though RUST_BACKTRACE is not set
    let bt = log.split_once("\nbacktrace:\n").unwrap().1;
    assert!(bt.contains("orb_ui::crash"), "{log}");
}

#[test]
fn a_second_crash_adds_a_second_log() {
    let t = tempfile::tempdir().unwrap();
    let logs = t.path().join("logs");
    for _ in 0..2 {
        assert_eq!(run(&logs, t.path()).status.code(), Some(101));
    }
    assert_eq!(std::fs::read_dir(&logs).unwrap().count(), 2);
}
