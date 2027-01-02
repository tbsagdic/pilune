use super::*;

#[test]
fn quota_017_skip_desktop_on_path() {
    let root = empty_dir().unwrap();
    let home = root.join("Users/Claude");
    let local = home.join("AppData/Local");
    let roaming = home.join("AppData/Roaming");
    let desktop = [
        local.join("AnthropicClaude/app-1"),
        local.join("Programs/Claude"),
        local.join("Microsoft/WindowsApps"),
        local.join("Programs/ANTIGRAVITY/bin"),
    ];
    let process = root.join("process");
    let user = root.join("user");
    let machine = root.join("machine");
    let mut path = desktop.to_vec();
    path.push(process.clone());
    let search = CliSearch::new(
        [Some(env::join_paths(path).unwrap()), Some(user.clone().into()), Some(machine.clone().into())],
        Some(home.clone()), Some(local.clone()), Some(roaming.clone()),
    );
    for dir in desktop {
        fs::create_dir_all(&dir).unwrap();
        for name in ["claude.exe", "agy.cmd"] {
            fs::write(dir.join(name), b"not a CLI").unwrap();
        }
    }
    assert!(search.candidates("claude").next().is_none());
    assert!(search.candidates("agy").next().is_none());
    let dirs = [process, user, machine, roaming.join("npm"), local.join("Microsoft/WinGet/Links"), home.join(".local/bin")];
    for dir in &dirs {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("claude.cmd"), "@echo fake").unwrap();
    }
    assert_eq!(search.candidates("claude").collect::<Vec<_>>(), dirs.map(|d| d.join("claude.cmd")));
    let agy = local.join("agy/bin/agy.cmd");
    let t3 = home.join(".t3/bin/t3.cmd");
    for path in [&agy, &t3] {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
    }
    fs::write(&t3, "@echo connect ECONNREFUSED").unwrap();
    fs::write(&agy, concat!("@echo off\r\necho private diagnostic 1>&2\r\necho ",
        r#"{"status":"SUCCESS","command":{"data":{"groups":[{"name":"Gemini Models","buckets":[{"id":"gemini-weekly","window":"weekly","remaining_fraction":0.6}]}]}}}"#,
        "\r\n")).unwrap();
    assert_eq!(search.candidates("t3").next(), Some(t3));
    let path = search.candidates("agy").next().unwrap();
    assert_eq!(path, agy);
    assert!(!invoke(&path, &["usage", "--json"], "").unwrap().contains("private diagnostic"));
    let rows = native(Tool::Antigravity, Some(&path), &[], now());
    assert_eq!(rows[0].windows[0].used, 40);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn quota_017_desktop_folders_do_not_include_the_claude_code_installer() {
    for (path, desktop) in [
        (r"C:\Users\Claude\.local\share\claude\versions\2.1.0", false),
        (r"\\?\C:\Users\Claude\.local\bin\claude.exe", false),
        (r"D:\tools\claude\claude.exe", false),
        (r"C:\Users\Claude\AppData\Local\AnthropicClaude\claude.exe", true),
        (r"\\?\C:\Program Files\Claude\claude.exe", true),
        (r"C:\Users\a\AppData\Local\Programs\Antigravity\bin\agy.cmd", true),
        (r"C:\Program Files\WindowsApps\Claude_1\claude.exe", true),
    ] {
        assert_eq!(desktop_path(Path::new(path)), desktop, "{path}");
    }
}

#[test]
fn quota_017_a_saved_answer_is_reused_for_five_minutes() {
    let mut saved = quota::codex_session(r#"{"rate_limits":{"primary":{"used_percent":34}}}"#, now() - 200).unwrap().remove(0);
    saved.source = QuotaSource::T3Code;
    let quotas = Quotas::start(&Worker::start(), true, vec![], vec![saved], Arc::new(|_| {}));
    let mut state = quotas.state.lock().unwrap();
    state.refresh_tools_with(Why::Idle, || panic!("the saved answer is fresh"), |_, _, _| vec![]);
    let (at, rows) = state.t3_last.as_ref().unwrap();
    assert!(at.elapsed().as_secs() < 300 && rows.len() == 1);
}

#[test]
fn quota_017_limits_t3_no_longer_reports_are_marked_old() {
    let quotas = Quotas::start(&Worker::start(), true, vec![], vec![], Arc::new(|_| {}));
    let mut state = quotas.state.lock().unwrap();
    let full = r#"{"accounts":[{"driver":"agy","id":"agy:a","limits":{"windows":[{"kind":"weekly","usedPercent":34}]}}]}"#;
    state.refresh_tools_with(Why::Idle, || Some(full.into()), |_, _, _| vec![]);
    let agy = |s: &State| s.known.iter().find(|q| q.tool == Tool::Antigravity).unwrap().state;
    assert_eq!(agy(&state), QuotaState::Ok);
    let Some(long_ago) = Instant::now().checked_sub(Duration::from_secs(301)) else { return };
    state.t3_last.as_mut().unwrap().0 = long_ago;
    state.refresh_tools_with(Why::Idle, || Some(r#"{"accounts":[]}"#.into()), |tool, _, _| {
        assert_ne!(tool, Tool::Antigravity, "agy runs only when its card opens");
        vec![]
    });
    assert_eq!(agy(&state), QuotaState::Stale);
}

#[test]
fn quota_017_t3_coverage_is_per_tool() {
    let partial = r#"{"accounts":[{"driver":"codex","limits":{"windows":[{"kind":"weekly","usedPercent":12}]}},{"driver":"claudeAgent","error":"not signed in"}]}"#;
    for (output, expected) in [
        (partial, vec![Tool::Claude, Tool::Antigravity]),
        ("invalid response", TOOLS.to_vec()),
        ("connect ECONNREFUSED", TOOLS.to_vec()),
    ] {
        let quotas = Quotas::start(&Worker::start(), true, vec![], vec![], Arc::new(|_| {}));
        let mut state = quotas.state.lock().unwrap();
        let mut calls = vec![];
        let mut native = |tool, _: &str, _: &[Quota]| {
            calls.push(tool);
            let mut rows = quota::codex_session(r#"{"rate_limits":{"primary":{"used_percent":34}}}"#, now()).unwrap();
            rows[0].tool = tool;
            rows
        };
        state.refresh_tools_with(Why::Idle, || Some(output.into()), &mut native);
        assert!(!state.known.iter().any(|q| q.tool == Tool::Antigravity));
        for _ in 0..2 {
            state.refresh_tools_with(Why::CardOpened, || panic!("T3 cooldown"), &mut native);
        }
        assert_eq!(calls, expected);
        assert_eq!(state.known.len(), 3);
        assert!(state.known.iter().all(|q| q.state == QuotaState::Ok && !q.windows.is_empty()));
    }
}

#[test]
fn native_antigravity_after_t3_is_unavailable() {
    for output in [None, Some(""), Some("connect ECONNREFUSED")] {
        for first in [Why::Idle, Why::CardOpened] {
            let quotas = Quotas::start(&Worker::start(), true, vec![], vec![], Arc::new(|_| {}));
            let mut state = quotas.state.lock().unwrap();
            let mut reads = Vec::new();
            let mut record = |tool, _: &str, _: &[Quota]| {
                reads.push(tool);
                vec![]
            };
            state.refresh_tools_with(first, || output.map(String::from), &mut record);
            state.refresh_tools_with(Why::CardOpened, || panic!("T3 cooldown"), &mut record);
            assert_eq!(reads, TOOLS);
        }
    }
}


#[test]
fn t3_accounts_and_cooldown() {
    assert!(t3_offline("connect ECONNREFUSED"));
    assert!(!t3_offline("invalid response"));
    let (tx, rx) = mpsc::channel();
    let old = quota::codex_session(r#"{"rate_limits":{"primary":{"used_percent":34}}}"#, 1)
        .unwrap()
        .remove(0);
    let a = Quota {
        tool: Tool::Antigravity,
        account: "a".into(),
        source: QuotaSource::T3Code,
        ..old
    };
    let b = Quota {
        account: "b".into(),
        read_at: 2,
        ..a.clone()
    };
    let quotas = Quotas::start(
        &Worker::start(),
        true,
        vec![],
        vec![a.clone(), b.clone()],
        Arc::new(move |ev| tx.send(ev).unwrap()),
    );
    let mut state = quotas.state.lock().unwrap();
    let response = r#"{"accounts":[
        {"driver":"agy","id":"agy:b","error":"not signed in"},
        {"driver":"agy","id":"agy:a","limits":{"windows":[{"kind":"weekly","usedPercent":34}]}}
    ]}"#;
    state.refresh_tools_with(Why::CardOpened, || Some(response.into()), |_, _, _| vec![]);
    state.refresh_tools_with(Why::CardOpened, || panic!("T3 cooldown"), |_, _, _| panic!("CLI cooldown"));
    let events: Vec<_> = rx.try_iter().collect();
    assert_eq!(events.len(), 3);
    let Event::Quota(Tool::Antigravity, rows) = &events[2] else {
        panic!()
    };
    assert_eq!(
        rows[0],
        Quota {
            state: QuotaState::NotSignedIn,
            ..b
        }
    );
    assert_eq!(rows[1].state, QuotaState::Ok);
    let stale = failed(
        Tool::Antigravity,
        rows,
        QuotaState::Stale,
        QuotaSource::T3Code,
    );
    assert_eq!(stale.len(), 2);
    assert!(
        stale
            .iter()
            .all(|q| q.state == QuotaState::Stale && q.windows[0].used == 34)
    );
}

#[test]
fn online_tools_that_are_off_lose_their_rows_and_ask_again_when_turned_on() {
    let (tx, rx) = mpsc::channel();
    let row = |tool| Quota {
        tool,
        account: String::new(),
        plan: None,
        windows: vec![],
        source: QuotaSource::Tool,
        state: QuotaState::Ok,
        read_at: now(),
    };
    let quotas = Quotas::start(
        &Worker::start(),
        false,
        vec![Tool::CommandCode],
        vec![row(Tool::Cursor), row(Tool::CommandCode)],
        Arc::new(move |ev| tx.send(ev).unwrap()),
    );
    let mut state = quotas.state.lock().unwrap();
    state.last.insert(Tool::Cursor, Instant::now());
    state.forget_disallowed();
    let gone: Vec<_> = rx.try_iter().collect();
    assert!(matches!(gone.as_slice(), [Event::Quota(Tool::Cursor, rows)] if rows.is_empty()));
    assert!(state.known.iter().all(|q| q.tool == Tool::CommandCode));
    assert!(!state.allowed(Tool::Cursor) && state.allowed(Tool::CommandCode));
    assert!(state.due(Tool::Cursor, Why::CardOpened));
    assert!(!state.due(Tool::CommandCode, Why::CardOpened));
}

#[test]
fn a_signed_out_tool_is_asked_hourly_unless_the_card_opens() {
    let quotas = Quotas::start(&Worker::start(), false, vec![], failed(Tool::Claude, &[], QuotaState::NotSignedIn, QuotaSource::Tool), Arc::new(|_| {}));
    let mut state = quotas.state.lock().unwrap();
    let ago = |secs| Instant::now().checked_sub(Duration::from_secs(secs)).unwrap();
    state.last.insert(Tool::Claude, ago(900));
    assert!(!state.due(Tool::Claude, Why::Idle));
    assert!(state.due(Tool::Claude, Why::CardOpened));
    assert!(state.due(Tool::Claude, Why::AgentFinished));
    state.last.insert(Tool::Claude, ago(3_700));
    assert!(state.due(Tool::Claude, Why::Idle));
}

#[test]
fn tools_inside_the_apps_are_found_after_installed_ones() {
    let root = empty_dir().unwrap();
    let (home, local, roaming) = (root.join("home"), root.join("local"), root.join("roaming"));
    let search = CliSearch::new([None, None, None], Some(home.clone()), Some(local.clone()), Some(roaming.clone()));
    assert!(search.find("claude").is_none() && search.find("agy").is_none());
    let add = |path: PathBuf| {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"fake").unwrap();
        path
    };
    add(roaming.join("Claude/claude-code/2.1.9/claude.exe"));
    add(local.join("Claude-Data/claude_x/claude-code/2.2.0/0a1b/half.part"));
    let newest = add(local.join("Claude-Data/claude_x/claude-code/2.1.10/0a1b/claude.exe"));
    add(local.join("Packages/Claude_pzs8sxrjxfjjc/LocalCache/Roaming/Claude/claude-code/2.1.2/claude.exe"));
    assert_eq!(search.find("claude"), Some(newest));
    let agy = add(home.join(".gemini/bin/agy.exe"));
    assert_eq!(search.find("agy"), Some(agy));
    let own = add(home.join(".local/bin/claude.exe"));
    assert_eq!(search.find("claude"), Some(own));
    fs::remove_dir_all(root).unwrap();
}

/// Asks the tools inside the apps on this PC. Run by hand only.
#[test]
#[ignore]
fn tools_inside_the_apps_answer() {
    let search = CliSearch::system();
    for (tool, name) in [(Tool::Claude, "claude"), (Tool::Codex, "codex")] {
        let rows = native(tool, search.inside_app(name).as_deref(), &[], now());
        println!("{tool:?} {:?}", rows.iter().map(|q| (q.state, q.windows.len())).collect::<Vec<_>>());
        assert!(!rows.is_empty(), "{tool:?}");
    }
    println!("Antigravity app {:?}", antigravity_app::read(now()).map(|rows| rows.len()));
}

#[test]
fn codex_server() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake.cmd");
    let output = invoke(&path, &["server"], CODEX).unwrap();
    assert_eq!(quota::codex(&output, now()).unwrap()[0].windows[0].used, 17);
}

fn fake(mode: &str, cwd: &Path) -> Option<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake.cmd");
    run(&path, &[mode], "", cwd)
}

#[test]
fn caps_output() {
    assert_eq!(LIMIT, 1024 * 1024);
    assert!(fake("flood", &env::temp_dir()).is_none());
    assert_eq!(fake("invalid", &env::temp_dir()).unwrap().trim(), "bad");
}

#[test]
fn kills_descendants() {
    let dir = empty_dir().unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake.cmd");
    let alive = dir.join("alive");
    let mut ready = None;
    let clock = child_clock(&alive, &mut ready);
    assert!(run_for(&path, &["hang"], "", &dir, Duration::from_secs(3), clock).is_none());
    assert!((3..8).contains(&ready.unwrap().elapsed().as_secs()));
    assert!(released(&alive), "tiến trình con phải đã bị dừng");
    fs::remove_dir(dir).unwrap();
}

#[test]
fn cooldowns() {
    assert!(!due(Tool::Claude, Why::Idle, 299));
    assert!(due(Tool::Codex, Why::AgentFinished, 300));
    assert!(!due(Tool::Cursor, Why::Idle, 299));
    assert!(due(Tool::CommandCode, Why::CardOpened, 300));
    assert!(!due(Tool::Antigravity, Why::ResetPassed, 901));
    assert!(!due(Tool::Antigravity, Why::CardOpened, 600));
    assert!(due(Tool::Antigravity, Why::CardOpened, 601));
}

#[test]
fn missing_and_errors() {
    let old =
        quota::codex_session(r#"{"rate_limits":{"primary":{"used_percent":34}}}"#, 1).unwrap();
    assert!(native(Tool::Codex, None, &old, 500).is_empty());
    let rows = failed(Tool::Codex, &old, QuotaState::Unreadable, QuotaSource::Tool);
    assert_eq!(rows[0].windows, old[0].windows);
    assert_eq!(rows[0].read_at, 1);
    assert_eq!(rows[0].state, QuotaState::Unreadable);
}

/// Asks the real services with the sign-ins on this PC. Run by hand only.
#[test]
#[ignore]
fn online_tools_answer() {
    for tool in ONLINE {
        let rows = online(tool, now()).expect("the service answered");
        for q in &rows {
            println!("{tool:?} {:?}", q.windows);
        }
    }
}
