//! By hand only, online: `cargo test --test live -- --ignored --nocapture`. The extension installs the real pinned
//! agent-browser and its Chrome into a scratch state folder, then opens example.com, snapshots, and takes a still.

use pointman_extension::testing::StandIn;
use serde_json::{json, Value};

#[test]
#[ignore]
fn drives_a_real_page() {
    let node = StandIn::new(env!("CARGO_MANIFEST_DIR"))
        .binary(env!("CARGO_BIN_EXE_browser"))
        .settings(json!({}))
        .machine("live")
        .start()
        .unwrap();
    let run = |args: serde_json::Value| node.run("browser.run", json!({"args": args, "agent": "live-test"})).unwrap();
    let open = run(json!(["open", "https://example.com"]));
    println!("{}", open.result["text"]);
    assert_eq!(open.result["ok"], true, "{}", open.result);
    let snap = run(json!(["snapshot", "-i", "-c"]));
    println!("{}", snap.result["text"]);
    assert_eq!(snap.result["ok"], true, "{}", snap.result);
    let shot = run(json!(["screenshot"]));
    println!("{}", shot.result["text"]);
    assert_eq!(shot.outputs.len(), 1);
    run(json!(["close"]));
}

/// A checklist run on a real page; the report is written to $REPORT_OUT (default /tmp/browser-report.html).
#[test]
#[ignore]
fn reports_a_real_run() {
    let node = StandIn::new(env!("CARGO_MANIFEST_DIR"))
        .binary(env!("CARGO_BIN_EXE_browser"))
        .settings(json!({}))
        .machine("live")
        .start()
        .unwrap();
    let run = |args: serde_json::Value| node.run("browser.run", json!({"args": args, "agent": "live-test"})).unwrap();
    let start = node
        .run(
            "browser.test_start",
            json!({"name": "example.com", "agent": "live-test",
            "checklist": "- Open the page\n  expect: the title is Example Domain\n- Find the Learn more link\n  expect: a link named Learn more\n- Find a Sign in button\n  expect: a Sign in button"}),
        )
        .unwrap();
    let id = start.result["run"].as_str().unwrap().to_string();
    run(json!(["open", "https://example.com"]));
    node.run("browser.test_step", json!({"run": id, "step": 1, "ok": true, "note": "Title: Example Domain"})).unwrap();
    let snap = run(json!(["snapshot", "-i", "-c"]));
    let has_link = snap.result["data"]["snapshot"].as_str().unwrap_or("").contains("Learn more");
    node.run(
        "browser.test_step",
        json!({"run": id, "step": 2, "ok": has_link, "note": "link Learn more in the snapshot"}),
    )
    .unwrap();
    node.run("browser.test_step", json!({"run": id, "step": 3, "ok": false, "note": "The page has no Sign in button"}))
        .unwrap();
    let done = node.run("browser.test_finish", json!({"run": id})).unwrap();
    println!("{}", done.result["text"]);
    let report = done.outputs.iter().find(|o| o.kind == "document").unwrap();
    let to = std::env::var("REPORT_OUT").unwrap_or_else(|_| "/tmp/browser-report.html".into());
    std::fs::copy(&report.path, &to).unwrap();
    println!("report: {to}");
    run(json!(["close"]));
    assert_eq!(done.result["failed"], 1);
}

/// Sign in yourself on a real page, by hand: `cargo test --test live signs_in -- --ignored --nocapture`, on nixos
/// (never on mac-m4). The pane's frames come from agent-browser's real stream; Tab then Enter through Control follow
/// example.com's link; Save keeps that origin; then a cookie set in the pane's session reaches an agent's run through
/// STATE, and a hidden value is typed on stdin on its own site only.
#[test]
#[ignore]
fn signs_in_from_the_pane_and_a_run_uses_it() {
    use std::time::Duration;
    let chrome = std::env::var("LIVE_CHROME").unwrap_or_default();
    let settings = if chrome.is_empty() { json!({}) } else { json!({"chrome": chrome}) };
    let state = tempfile::tempdir().unwrap();
    let start = |secrets: Vec<(String, String)>| {
        StandIn::new(env!("CARGO_MANIFEST_DIR"))
            .binary(env!("CARGO_BIN_EXE_browser"))
            .settings(settings.clone())
            .state_dir(state.path())
            .machine("live")
            .secrets(secrets)
            .start()
            .unwrap()
    };
    let node = start(vec![]);
    let ask = |id: &str, url: &str| {
        node.call(
            "credentials.sign_in",
            json!({"form": "login", "label": "live", "person": {"name": "james"}, "session": {"id": id}, "start": url}),
        )
        .unwrap()
    };

    // 1. frames from the real stream, and keys through Control
    let answer = ask("live_1", "https://example.com/");
    println!("sign_in: {answer}");
    let pane = node.open_pane("signin", json!({"session": "live_1"})).unwrap();
    pane.viewers(1).unwrap();
    pane.wait(Duration::from_secs(30), |p| p.frame_count() > 0).unwrap();
    let f = &pane.video_frames()[0];
    println!("first frame: {}x{}, {} bytes", f.width, f.height, f.jpeg.len());
    assert!(f.width >= 320 && f.height >= 180 && f.jpeg.starts_with(&[0xFF, 0xD8]));
    let until = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + 600;
    pane.control(Some(until), "james", "live").unwrap();
    pane.control_input(json!({"kind": "pointer", "x": 0.5, "y": 0.9, "phase": "move"})).unwrap();
    pane.control_input(json!({"kind": "key", "code": 48})).unwrap(); // Tab: to the page's one link
    pane.control_input(json!({"kind": "key", "code": 36})).unwrap(); // Return: follow it
    std::thread::sleep(Duration::from_secs(5));
    // the link goes to iana.org, another site than the sign-in's start: Save refuses it, naming where the page is
    let e = node
        .call("credentials.code", json!({"form": "login", "session": {"id": "live_1"}, "code": "save"}))
        .unwrap_err();
    println!("save on another site: {e}");
    assert!(e.to_string().contains("iana.org"), "Tab and Return followed the link: {e}");
    pane.close("done").unwrap();

    // 2. a cookie set in a pane's session reaches an agent's run through STATE
    ask("live_2", "https://httpbin.org/cookies/set?pb_live=yes-1234567");
    std::thread::sleep(Duration::from_secs(5));
    let saved =
        node.call("credentials.code", json!({"form": "login", "session": {"id": "live_2"}, "code": "save"})).unwrap();
    let record = saved["value"].as_str().unwrap().to_string();
    assert!(record.contains("pb_live"), "the session's cookie is in the state");
    drop(node);
    let hidden =
        json!({"kind": "env", "vars": {"URL": "https://httpbin.org/forms/post", "PASSWORD": "live-hidden-123"},
                        "plain": ["URL"]})
        .to_string();
    let node = start(vec![("browser.live".into(), record), ("browser.form".into(), hidden)]);
    let run = |args: serde_json::Value, login: &str| {
        node.run("browser.run", json!({"args": args, "agent": "live-test", "login": login})).unwrap().result
    };
    // later runs without the login read what the signed-in session shows (each run with it signs in again, which
    // reopens the login's URL)
    let bare =
        |args: serde_json::Value| node.run("browser.run", json!({"args": args, "agent": "live-test"})).unwrap().result;
    // Save kept the origin as URL, so the sign-in lands on httpbin's home page, which never lists cookies: the run
    // goes on to /cookies, which does
    let opened = run(json!(["open", "https://httpbin.org/cookies"]), "live");
    println!("signed_in: {}, opened: {}", opened["signed_in"], opened["data"]["url"]);
    assert_eq!(opened["signed_in"], "state");
    assert_eq!(opened["ok"], true, "{opened}");
    let got = bare(json!(["get", "text", "body"]));
    println!("cookies page: {}", got["data"]);
    assert!(got.to_string().contains("pb_live"), "httpbin shows the cookie the pane set: {got}");

    // 3. a hidden value, on stdin, on its own site; scrubbed from what echoes it
    let filled = run(json!(["fill", "input[name=custname]", "{{PASSWORD}}"]), "form");
    println!("fill: {filled}");
    assert_eq!(filled["ok"], true, "{filled}");
    // read back without the login: the session has had the value, so it's scrubbed all the same
    let echo = bare(json!(["get", "value", "input[name=custname]"]));
    println!("get value: {echo}");
    assert!(!echo.to_string().contains("live-hidden-123") && echo.to_string().contains("***"));
    let len = bare(json!(["eval", "document.querySelector('input[name=custname]').value.length"]));
    println!("length: {}", len["data"]);
    assert!(len.to_string().contains("15"), "the value went in whole: {len}");
    run(json!(["close"]), "form");
}

/// EXT-232 on nixos (never mac-m4): a password sign-in on a public test login (the-internet.herokuapp.com's published
/// tomsmith account, no one's real login). Save refuses the sign-in page while its password box shows, seals the
/// session once signed in through the pane's Control, and a later run with the login is in the secure area.
#[test]
#[ignore]
fn saves_a_password_sign_in_and_a_run_is_signed_in_with_it() {
    use std::time::Duration;
    let chrome = std::env::var("LIVE_CHROME").unwrap_or_default();
    let settings = if chrome.is_empty() { json!({}) } else { json!({"chrome": chrome}) };
    let state = tempfile::tempdir().unwrap();
    let start = |secrets: Vec<(String, String)>| {
        StandIn::new(env!("CARGO_MANIFEST_DIR"))
            .binary(env!("CARGO_BIN_EXE_browser"))
            .settings(settings.clone())
            .state_dir(state.path())
            .machine("live")
            .secrets(secrets)
            .start()
            .unwrap()
    };
    let node = start(vec![]);
    let site = "https://the-internet.herokuapp.com";
    let ask = json!({"form": "login", "label": "live", "person": {"name": "james"}, "session": {"id": "live_pw"},
                     "start": format!("{site}/login")});
    node.call("credentials.sign_in", ask).unwrap();
    let pane = node.open_pane("signin", json!({"session": "live_pw"})).unwrap();
    pane.viewers(1).unwrap();
    pane.wait(Duration::from_secs(30), |p| p.frame_count() > 0).unwrap();
    let save = || node.call("credentials.code", json!({"form": "login", "session": {"id": "live_pw"}, "code": "save"}));

    // 1. still on the sign-in page: refused, and the sign-in stays open
    let e = save().unwrap_err();
    println!("save while signed out: {e}");
    assert!(e.to_string().contains("asks for a password"), "{e}");

    // 2. signed in through Control, as a person would: Tab to the username, type, Tab, type, Return. The page's focus
    // order is its skip link, its home link, the GitHub ribbon, then the username box: 4 Tabs (one too few lands on
    // the home link, and Return opens `/` signed out, which Save can't tell from a signed-in page)
    let until = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + 600;
    pane.control(Some(until), "james", "live").unwrap();
    pane.control_input(json!({"kind": "pointer", "x": 0.5, "y": 0.9, "phase": "move"})).unwrap();
    for _ in 0..4 {
        pane.control_input(json!({"kind": "key", "code": 48})).unwrap();
    }
    pane.control_input(json!({"kind": "text", "text": "tomsmith"})).unwrap();
    pane.control_input(json!({"kind": "key", "code": 48})).unwrap();
    pane.control_input(json!({"kind": "text", "text": "SuperSecretPassword!"})).unwrap();
    pane.control_input(json!({"kind": "key", "code": 36})).unwrap();
    std::thread::sleep(Duration::from_secs(5));
    let saved = save().unwrap();
    let record = saved["value"].as_str().unwrap().to_string();
    let v: Value = serde_json::from_str(&record).unwrap();
    println!("saved URL: {}, note: {}", v["vars"]["URL"], saved["note"]);
    assert_eq!(v["vars"]["URL"], site);
    let st: Value = serde_json::from_str(v["vars"]["STATE"].as_str().unwrap()).unwrap();
    let names: Vec<&str> = st["cookies"].as_array().unwrap().iter().filter_map(|c| c["name"].as_str()).collect();
    println!("cookies saved: {names:?}");
    // rack.session is there signed out too: the restore below, landing in the secure area, is what shows the sign-in
    assert!(names.contains(&"rack.session"), "the site's session cookie: {names:?}");
    pane.wait(Duration::from_secs(5), |p| p.closed().is_some()).unwrap();
    drop(node);

    // 3. restore: a run with the login opens the secure area signed in
    let node = start(vec![("browser.livepw".into(), record)]);
    let run = |args: Value, login: Option<&str>| {
        let mut p = json!({"args": args, "agent": "live-test"});
        if let Some(l) = login {
            p["login"] = json!(l);
        }
        node.run("browser.run", p).unwrap().result
    };
    let opened = run(json!(["open", format!("{site}/secure")]), Some("livepw"));
    println!("signed_in: {}, url: {}", opened["signed_in"], opened["data"]["url"]);
    assert_eq!(opened["signed_in"], "state", "{opened}");
    let got = run(json!(["get", "text", "body"]), None);
    println!("secure page: {}", got["data"]);
    assert!(got.to_string().contains("Secure Area"), "signed in from the saved state: {got}");
    run(json!(["close"]), None);
}

// ------------------------------------------------------------------ EXT-232: Save and restore on a local HTTPS site

/// The fixture's server, stopped when the test ends, and the events it has printed.
struct Site {
    server: std::process::Child,
    origin: String,
    events: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl Site {
    fn count(&self, event: &str) -> usize {
        self.events.lock().unwrap().iter().filter(|e| *e == event).count()
    }

    /// Waits until the server has seen `event` `times` times.
    fn saw(&self, event: &str, times: usize) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while self.count(event) < times {
            assert!(std::time::Instant::now() < until, "no `{event}` x{times}: {:?}", self.events.lock().unwrap());
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

fn sh(program: &str, args: &[&str], dir: &std::path::Path) {
    let out = std::process::Command::new(program).args(args).current_dir(dir).output().expect(program);
    assert!(out.status.success(), "{program}: {}", String::from_utf8_lossy(&out.stderr));
}

/// `tests/fixtures/https_signin.py` with a `localhost` certificate from a throwaway CA that only `home` trusts: its
/// NSS database, which is where the Chrome the extension starts with that HOME looks. All of it is in temp folders.
fn https_site(dir: &std::path::Path, home: &std::path::Path) -> Site {
    use std::io::BufRead;
    sh(
        "openssl",
        &[
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-keyout",
            "ca.key",
            "-out",
            "ca.crt",
            "-days",
            "1",
            "-subj",
            "/CN=pointman-browser test CA",
            "-addext",
            "keyUsage=critical,keyCertSign,cRLSign",
        ],
        dir,
    );
    sh(
        "openssl",
        &["req", "-newkey", "rsa:2048", "-nodes", "-keyout", "site.key", "-out", "site.csr", "-subj", "/CN=localhost"],
        dir,
    );
    let ext = "subjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\nbasicConstraints=CA:FALSE\n";
    std::fs::write(dir.join("site.ext"), ext).unwrap();
    sh(
        "openssl",
        &[
            "x509",
            "-req",
            "-in",
            "site.csr",
            "-CA",
            "ca.crt",
            "-CAkey",
            "ca.key",
            "-CAcreateserial",
            "-days",
            "1",
            "-extfile",
            "site.ext",
            "-out",
            "site.crt",
        ],
        dir,
    );
    let db = home.join(".pki/nssdb");
    std::fs::create_dir_all(&db).unwrap();
    let db = format!("sql:{}", db.display());
    sh("certutil", &["-d", &db, "-N", "--empty-password"], dir);
    sh("certutil", &["-d", &db, "-A", "-t", "C,,", "-n", "pointman-browser-test", "-i", "ca.crt"], dir);
    let mut server = std::process::Command::new("python3")
        .arg("-I")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/https_signin.py"))
        .args([dir.join("site.crt"), dir.join("site.key")])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("python3");
    let mut lines = std::io::BufReader::new(server.stdout.take().unwrap()).lines();
    let port = lines.next().expect("the server's port").unwrap();
    let events = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let into = events.clone();
    std::thread::spawn(move || lines.map_while(Result::ok).for_each(|l| into.lock().unwrap().push(l)));
    Site { server, origin: format!("https://localhost:{port}"), events }
}

/// What the sign-in's page shows now: its path, readiness, password box and the fixture's signed-in marker. Read with
/// agent-browser in the sign-in's own session, as the grid's rows do.
fn look(state: &std::path::Path, chrome: &str, id: &str) -> Value {
    use sha2::{Digest, Sha256};
    let st = state.join("extensions").join("browser");
    let bin = browser::install::installed(&st).expect("agent-browser installed by the sign-in");
    let sock = format!("/tmp/pbr-{}", &format!("{:x}", Sha256::digest(st.to_string_lossy().as_bytes()))[..8]);
    let js = "JSON.stringify({path: location.pathname, ready: document.readyState, \
              password: !!document.querySelector('input[type=password]'), \
              marker: !!document.querySelector('#signed-in')})";
    let mut cmd = std::process::Command::new(bin);
    cmd.args(["--session", &format!("signin-{id}"), "--json", "eval", js])
        .env("HOME", st.join("home"))
        .env("AGENT_BROWSER_SOCKET_DIR", sock)
        .env("AGENT_BROWSER_NO_VERSION_CHECK", "1");
    if !chrome.is_empty() {
        cmd.env("AGENT_BROWSER_EXECUTABLE_PATH", chrome);
    }
    let got: Value = serde_json::from_slice(&cmd.output().unwrap().stdout).unwrap();
    serde_json::from_str(got["data"]["result"].as_str().expect("the page's look")).unwrap()
}

/// The twin of `saves_a_password_sign_in_…` on a site of our own, so the sign-in is checked and not assumed: focus is
/// on the username box before typing, the site has served the signed-in page before Save, and a fresh restore is served
/// it again.
///
/// A saved state alone doesn't prove a sign-in: Save can't tell a signed-out page with no password box from a signed-in
/// one, so a sign-in that only reached `/` is saved too, and restores to `/login`.
///
/// Needs `openssl`, `certutil` (nssTools) and `python3` on the PATH; Linux, where Chrome reads NSS.
#[test]
#[ignore]
fn saves_a_sign_in_on_a_local_https_site_and_restores_it() {
    use std::time::Duration;
    let chrome = std::env::var("LIVE_CHROME").unwrap_or_default();
    let settings = if chrome.is_empty() { json!({}) } else { json!({"chrome": chrome}) };
    let state = tempfile::tempdir().unwrap();
    let certs = tempfile::tempdir().unwrap();
    let site = https_site(certs.path(), &state.path().join("extensions/browser/home"));
    let origin = site.origin.clone();
    let start = |secrets: Vec<(String, String)>| {
        StandIn::new(env!("CARGO_MANIFEST_DIR"))
            .binary(env!("CARGO_BIN_EXE_browser"))
            .settings(settings.clone())
            .state_dir(state.path())
            .machine("live")
            .secrets(secrets)
            .start()
            .unwrap()
    };
    let node = start(vec![]);
    // a sign-in at /login, watched and controlled, once its page has loaded
    let sign_in = |id: &str| {
        let ask = json!({"form": "login", "label": "fixture", "person": {"name": "james"}, "session": {"id": id},
                         "start": format!("{origin}/login")});
        node.call("credentials.sign_in", ask).unwrap();
        let pane = node.open_pane("signin", json!({"session": id})).unwrap();
        pane.viewers(1).unwrap();
        pane.wait(Duration::from_secs(30), |p| p.frame_count() > 0).unwrap();
        std::thread::sleep(Duration::from_secs(2));
        let until = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + 600;
        pane.control(Some(until), "james", "live").unwrap();
        pane.control_input(json!({"kind": "pointer", "x": 0.5, "y": 0.9, "phase": "move"})).unwrap();
        pane
    };
    let save =
        |id: &str| node.call("credentials.code", json!({"form": "login", "session": {"id": id}, "code": "save"}));
    let seen = |id: &str, what: &str| {
        let page = look(state.path(), &chrome, id);
        println!("at Save ({what}): path {}, ready {}, password {}", page["path"], page["ready"], page["password"]);
        page
    };
    let tab = json!({"kind": "key", "code": 48});
    let enter = json!({"kind": "key", "code": 36});

    // 1. still on /login: refused
    let pane = sign_in("fx_in");
    seen("fx_in", "before signing in");
    let e = save("fx_in").unwrap_err();
    println!("save refused: {e}");
    assert!(e.to_string().contains("asks for a password"), "{e}");

    // 2. signed in through Control: Tab to the username box, each stop confirmed by the page before the next key
    for stop in ["skip", "home", "about", "username"] {
        pane.control_input(tab.clone()).unwrap();
        site.saw(&format!("focus {stop}"), 1);
    }
    println!("focus before typing: username");
    pane.control_input(json!({"kind": "text", "text": "fixture-user"})).unwrap();
    pane.control_input(tab.clone()).unwrap();
    site.saw("focus password", 1);
    pane.control_input(json!({"kind": "text", "text": "fixture-password"})).unwrap();
    pane.control_input(enter.clone()).unwrap();
    site.saw("secure 1", 1);
    std::thread::sleep(Duration::from_secs(1));
    let page = seen("fx_in", "signed in");
    assert_eq!(page["path"], "/secure", "{page}");
    assert_eq!(page["marker"], true, "{page}");
    println!("before Save: signed-in page served and its marker shows");
    let signed_in = save("fx_in").unwrap()["value"].as_str().unwrap().to_string();
    println!("save accepted");

    // 3. the negative: a sign-in that only reaches `/` (the home link) is saved too
    let pane = sign_in("fx_home");
    for (times, stop) in [(2, "skip"), (2, "home")] {
        pane.control_input(tab.clone()).unwrap();
        site.saw(&format!("focus {stop}"), times);
    }
    pane.control_input(enter).unwrap();
    std::thread::sleep(Duration::from_secs(3));
    let page = seen("fx_home", "only reached the home page");
    assert_eq!(page["path"], "/", "{page}");
    assert_eq!(page["marker"], false, "{page}");
    let signed_out = save("fx_home").unwrap()["value"].as_str().unwrap().to_string();
    println!("save accepted");
    drop(node);

    // 4. fresh restores, opening /secure: only the real sign-in is served the signed-in page again
    for (label, record, path, marker) in [("fxin", signed_in, "/secure", true), ("fxhome", signed_out, "/login", false)]
    {
        let before = site.count("secure 1");
        let node = start(vec![(format!("browser.{label}"), record)]);
        let run = |args: Value, login: Option<&str>| {
            let mut p = json!({"args": args, "agent": "live-test"});
            if let Some(l) = login {
                p["login"] = json!(l);
            }
            node.run("browser.run", p).unwrap().result
        };
        let opened = run(json!(["open", format!("{origin}/secure")]), Some(label));
        let body = run(json!(["get", "text", "body"]), None).to_string();
        run(json!(["close"]), None);
        let shows = body.contains("Signed in to the fixture");
        println!("restore {label}: landed on {}, marker {shows}", opened["data"]["url"]);
        assert_eq!(opened["signed_in"], "state", "{opened}");
        assert_eq!(opened["data"]["url"], format!("{origin}{path}"), "{opened}");
        assert_eq!(shows, marker, "{body}");
        if marker {
            site.saw("secure 1", before + 1);
        } else {
            assert_eq!(site.count("secure 1"), before);
        }
    }
}

// ------------------------------------------------------------------ EXT-219's grid on a real Chrome
//
// `scripts/signin-grid.sh --live` on nixos (never mac-m4): the grid's rows that a real page can show, each a
// `grid_live_rNN_…` test. Input goes in as the node passes it (pane.control, pane.input) and is checked in the page
// itself, with agent-browser's own `eval` in the sign-in's session. Stills of the pane go to $GRID_OUT. The state
// folder is $GRID_STATE (one throwaway folder for every row, so agent-browser installs once): delete it after.

mod grid_live {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use pointman_extension::testing::{PaneView, StandIn};
    use serde_json::{json, Value};

    fn state() -> PathBuf {
        let p = std::env::var("GRID_STATE")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir().join("pb-grid-live"));
        std::fs::create_dir_all(&p).unwrap();
        p.canonicalize().unwrap()
    }

    fn chrome() -> String {
        std::env::var("LIVE_CHROME").unwrap_or_default()
    }

    fn node() -> StandIn {
        let settings = if chrome().is_empty() { json!({}) } else { json!({"chrome": chrome()}) };
        StandIn::new(env!("CARGO_MANIFEST_DIR"))
            .binary(env!("CARGO_BIN_EXE_browser"))
            .settings(settings)
            .state_dir(state())
            .machine("live")
            .start()
            .unwrap()
    }

    fn unix() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
    }

    pub fn evidence(row: &str, line: impl AsRef<str>) {
        println!("EVIDENCE LIVE {row}: {}", line.as_ref());
    }

    /// agent-browser itself, in the extension's own home and sockets, on the sign-in's session.
    fn ab(id: &str, args: &[&str]) -> Value {
        use sha2::{Digest, Sha256};
        // The stand-in keeps the extension's state in `<state_dir>/extensions/<id>`: the install and the socket hash are there.
        let st = state().join("extensions").join("browser");
        let bin = browser::install::installed(&st).expect("agent-browser installed by the sign-in");
        let sock = format!("/tmp/pbr-{}", &format!("{:x}", Sha256::digest(st.to_string_lossy().as_bytes()))[..8]);
        let mut cmd = std::process::Command::new(bin);
        cmd.args(["--session", &format!("signin-{id}"), "--json"]).args(args);
        cmd.env("HOME", st.join("home"))
            .env("AGENT_BROWSER_SOCKET_DIR", sock)
            .env("AGENT_BROWSER_NO_VERSION_CHECK", "1");
        if !chrome().is_empty() {
            cmd.env("AGENT_BROWSER_EXECUTABLE_PATH", chrome());
        }
        let out = cmd.output().unwrap();
        serde_json::from_slice(&out.stdout).unwrap_or_else(|_| json!({"raw": String::from_utf8_lossy(&out.stdout)}))
    }

    /// One frame's metadata straight from the sign-in's stream: the size the extension scales clicks by.
    fn stream_meta(id: &str) -> Value {
        let port = ab(id, &["stream", "status"])["data"]["port"].as_u64().unwrap_or(0) as u16;
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let Ok(tcp) = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(3)) else {
            return json!({"error": format!("no stream on port {port}")});
        };
        tcp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let Ok((mut ws, _)) = tungstenite::client::client(format!("ws://127.0.0.1:{port}/?maxFps=10"), tcp) else {
            return json!({"error": "no handshake"});
        };
        for _ in 0..50 {
            let Ok(tungstenite::Message::Text(t)) = ws.read() else { continue };
            let v: Value = serde_json::from_str(t.as_str()).unwrap_or_default();
            if v["type"] == "frame" {
                return v["metadata"].clone();
            }
        }
        json!({"error": "no frame"})
    }

    /// Close `signin-<id>` if an earlier run left it open. A row that panics never reaches `end()`, and every run
    /// uses the same ids, so the next run's first command met the old session's daemon and got no answer ("EOF while
    /// parsing"). People's sign-ins get a new id each time. Nothing to close before agent-browser is installed.
    fn leftover(id: &str) {
        let st = state().join("extensions").join("browser");
        if browser::install::installed(&st).is_some() {
            let closed = ab(id, &["close"]);
            evidence("setup", format!("signin-{id} closed before the row: {closed}"));
        }
    }

    /// A page expression's value, written by the page as JSON.
    fn js(id: &str, expr: &str) -> Value {
        let got = ab(id, &["eval", &format!("JSON.stringify({expr})")]);
        let r = &got["data"]["result"];
        r.as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_else(|| r.clone())
    }

    /// The sign-in started at `url`, its pane watched (a real frame in) and controlled.
    fn start(node: &StandIn, id: &str, url: &str) -> PaneView {
        leftover(id);
        node.call(
            "credentials.sign_in",
            json!({"form": "login", "label": "grid", "person": {"name": "james"}, "session": {"id": id}, "start": url}),
        )
        .unwrap();
        let pane = node.open_pane("signin", json!({"session": id})).unwrap();
        pane.viewers(1).unwrap();
        pane.wait(Duration::from_secs(30), |p| p.frame_count() > 0).unwrap();
        pane.control(Some(unix() + 600), "james", "grid").unwrap();
        std::thread::sleep(Duration::from_millis(500));
        pane
    }

    /// The pane's latest frame as a still in $GRID_OUT.
    fn still(pane: &PaneView, name: &str) -> String {
        let dir =
            std::env::var("GRID_OUT").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir().join("pb-grid-out"));
        std::fs::create_dir_all(&dir).unwrap();
        std::thread::sleep(Duration::from_millis(600));
        let Some(f) = pane.video_frames().last().cloned() else { return "no frame".into() };
        let p: PathBuf = Path::new(&dir).join(format!("{name}.jpg"));
        std::fs::write(&p, &f.jpeg).unwrap();
        p.display().to_string()
    }

    /// A click at the centre of `selector`'s box, as the apps send it: 0-1 of the picture.
    fn click(pane: &PaneView, id: &str, selector: &str) {
        let r = js(id, &format!("(()=>{{const b=document.querySelector({selector:?}).getBoundingClientRect();return {{x:(b.left+b.width/2)/innerWidth,y:(b.top+b.height/2)/innerHeight}}}})()"));
        let (x, y) = (r["x"].as_f64().unwrap(), r["y"].as_f64().unwrap());
        for phase in ["move", "down", "up"] {
            let mut e = json!({"kind": "pointer", "x": x, "y": y, "phase": phase});
            if phase != "move" {
                e["button"] = json!("left");
                e["clicks"] = json!(1);
            }
            pane.control_input(e).unwrap();
        }
        std::thread::sleep(Duration::from_millis(300));
    }

    fn key(pane: &PaneView, code: u64, chars: &str, mods: Value) {
        pane.control_input(json!({"kind": "key", "code": code, "chars": chars, "mods": mods.clone(), "phase": "down"}))
            .unwrap();
        pane.control_input(json!({"kind": "key", "code": code, "chars": "", "mods": mods, "phase": "up"})).unwrap();
    }

    fn end(_node: &StandIn, pane: PaneView) {
        let _ = pane.close("done");
        std::thread::sleep(Duration::from_millis(500));
    }

    /// Rows 1, 2 and 5 live: click a field, type letters, a paste and Backspace; Tab to the next field and type a code
    /// key by key; Return submits the form.
    #[test]
    #[ignore]
    fn grid_live_r01_click_a_field_type_tab_a_code_and_return() {
        let node = node();
        let pane = start(&node, "gl1", "https://httpbin.org/forms/post");
        click(&pane, "gl1", "input[name=custname]");
        let focused = js("gl1", "document.activeElement.name");
        key(&pane, 0, "a", json!([]));
        key(&pane, 11, "B", json!(["shift"]));
        pane.control_input(json!({"kind": "text", "text": "cd"})).unwrap();
        key(&pane, 51, "", json!([]));
        std::thread::sleep(Duration::from_millis(300));
        let name = js("gl1", "document.querySelector('input[name=custname]').value");
        let s1 = still(&pane, "r01-typed");
        key(&pane, 48, "", json!([]));
        std::thread::sleep(Duration::from_millis(200));
        let tabbed = js("gl1", "document.activeElement.name");
        for (code, d) in [(18, "1"), (19, "2"), (20, "3"), (21, "4"), (23, "5"), (22, "6")] {
            key(&pane, code, d, json!([]));
        }
        std::thread::sleep(Duration::from_millis(300));
        let tel = js("gl1", "document.activeElement.value");
        key(&pane, 36, "", json!([]));
        std::thread::sleep(Duration::from_secs(3));
        let url = js("gl1", "location.href");
        let s2 = still(&pane, "r01-after-return");
        evidence(
            "r01",
            format!("focused {focused}, custname {name}, Tab to {tabbed}, typed {tel}, after Return {url}; stills {s1} {s2}"),
        );
        assert_eq!(focused, "custname", "the click focused the field");
        assert_eq!(name, "aBc", "a, B, cd pasted, Backspace");
        assert_eq!(tabbed, "custtel");
        assert_eq!(tel, "123456");
        assert!(url.as_str().unwrap_or_default().ends_with("/post"), "Return submitted the form: {url}");
        end(&node, pane);
    }

    /// Row 4 live: fields pinned to the page's corners, edges and middle; a click at each one's centre focuses it.
    #[test]
    #[ignore]
    fn grid_live_r04_clicks_land_at_the_edges_and_the_middle() {
        let node = node();
        let pane = start(&node, "gl4", "https://example.com/");
        let spots = [
            ("tl", "top:0;left:0"),
            ("tr", "top:0;right:0"),
            ("bl", "bottom:0;left:0"),
            ("br", "bottom:0;right:0"),
            ("mid", "top:calc(50% - 15px);left:calc(50% - 30px)"),
            ("top", "top:0;left:calc(50% - 30px)"),
            ("right", "top:calc(50% - 15px);right:0"),
        ];
        let html: String = spots
            .iter()
            .map(|(id, at)| format!("<input id={id} style='position:fixed;{at};width:60px;height:30px;z-index:9'>"))
            .collect();
        js("gl4", &format!("(document.body.insertAdjacentHTML('beforeend', {html:?}), 1)"));
        let size = js("gl4", "[innerWidth, innerHeight, devicePixelRatio]");
        let mut landed = Vec::new();
        for (id, _) in spots {
            click(&pane, "gl4", &format!("#{id}"));
            landed.push((id, js("gl4", "document.activeElement.id")));
        }
        let shot = still(&pane, "r04-corners");
        // The picture the apps click on: a page shorter than its frame metadata says shows here.
        let frame = pane.video_frames().last().map(|f| format!("{}x{}", f.width, f.height)).unwrap_or_default();
        let meta = stream_meta("gl4");
        evidence("r04", format!("page {size}, frame {frame}, metadata {meta}: {landed:?}; still {shot}"));
        for (id, got) in &landed {
            assert_eq!(got, id, "a click on #{id} focused {got}");
        }
        end(&node, pane);
    }

    /// Row 6 live: a scroll down moves the page down, a scroll up brings it back.
    #[test]
    #[ignore]
    fn grid_live_r06_scroll_down_and_up() {
        let node = node();
        let pane = start(&node, "gl6", "https://www.rfc-editor.org/rfc/rfc9110.html");
        let y0 = js("gl6", "scrollY").as_f64().unwrap_or(-1.0);
        pane.control_input(json!({"kind": "scroll", "dx": 0, "dy": -800, "x": 0.5, "y": 0.5})).unwrap();
        std::thread::sleep(Duration::from_secs(1));
        let y1 = js("gl6", "scrollY").as_f64().unwrap_or(-1.0);
        let shot = still(&pane, "r06-scrolled");
        pane.control_input(json!({"kind": "scroll", "dx": 0, "dy": 500, "x": 0.5, "y": 0.5})).unwrap();
        std::thread::sleep(Duration::from_secs(1));
        let y2 = js("gl6", "scrollY").as_f64().unwrap_or(-1.0);
        evidence("r06", format!("scrollY {y0} → down {y1} → up {y2}; still {shot}"));
        assert!(y1 > y0, "scrolled down");
        assert!(y2 < y1, "scrolled back up");
        end(&node, pane);
    }

    /// Row 7 live: Save seals the real session (a cookie the page set), and a later run with that login is signed in
    /// and the site sees the cookie. Cancel (closing the pane) seals nothing.
    #[test]
    #[ignore]
    fn grid_live_r07_save_then_a_run_is_signed_in_and_cancel_seals_nothing() {
        let node = node();
        let pane = start(&node, "gl7", "https://httpbin.org/cookies/set?pb_grid=yes-7654321");
        std::thread::sleep(Duration::from_secs(2));
        let saved =
            node.call("credentials.code", json!({"form": "login", "session": {"id": "gl7"}, "code": "save"})).unwrap();
        let record = saved["value"].as_str().unwrap().to_string();
        pane.wait(Duration::from_secs(5), |p| p.closed().is_some()).unwrap();
        // Cancel: another sign-in, its pane closed
        let other = start(&node, "gl7c", "https://httpbin.org/cookies/set?pb_cancel=no");
        other.close("cancelled").unwrap();
        std::thread::sleep(Duration::from_secs(1));
        let after = node
            .call("credentials.code", json!({"form": "login", "session": {"id": "gl7c"}, "code": "save"}))
            .err()
            .map(|e| format!("{e:#}"))
            .unwrap_or_else(|| "sealed!".into());
        drop(node);
        let settings = if chrome().is_empty() { json!({}) } else { json!({"chrome": chrome()}) };
        let later = StandIn::new(env!("CARGO_MANIFEST_DIR"))
            .binary(env!("CARGO_BIN_EXE_browser"))
            .settings(settings)
            .state_dir(state())
            .machine("live")
            .secrets([("browser.grid".to_string(), record.clone())])
            .start()
            .unwrap();
        let close = || later.run("browser.run", json!({"args": ["close"], "agent": "gridbot"})).ok();
        // an earlier run that failed here left gridbot's session open: start without it
        close();
        let run = later
            .run(
                "browser.run",
                json!({"args": ["open", "https://httpbin.org/cookies"], "agent": "gridbot", "login": "grid"}),
            )
            .unwrap()
            .result;
        let body =
            later.run("browser.run", json!({"args": ["get", "text", "body"], "agent": "gridbot"})).unwrap().result;
        close();
        evidence(
            "r07",
            format!(
                "record has the cookie: {}; run signed_in={}; site sees it: {}; Save after Cancel: {after:?}",
                record.contains("pb_grid"),
                run["signed_in"],
                body.to_string().contains("pb_grid")
            ),
        );
        assert!(record.contains("pb_grid"));
        assert_eq!(run["signed_in"], "state");
        assert!(body.to_string().contains("yes-7654321"), "{body}");
        assert!(after.contains("has ended"), "{after}");
    }
}
