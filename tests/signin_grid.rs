//! EXT-219's scenario grid for Sign in yourself: one test per row, `rNN_…`, so `scripts/signin-grid.sh` can print
//! the grid with a pass or fail and the line that shows it. Each runs the extension under the stand-in node with the
//! fake agent-browser and fake streams (tests/common): what the pane's person does arrives as the node passes it
//! (`pane.control`, then `pane.input`), and what reaches the page is what the stream was sent. The same rows on a real
//! Chrome are tests/live.rs `grid_live_…`, run on nixos.

mod common;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::*;
use pointman_extension::testing::{PaneView, StandIn};
use serde_json::{json, Value};

const START: &str = "https://stage.example.dev/login";

fn unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

fn sign_in_as(node: &StandIn, id: &str, person: &str) -> Value {
    node.call(
        "credentials.sign_in",
        json!({"form": "login", "label": "stagesheep", "person": {"name": person}, "session": {"id": id}, "start": START}),
    )
    .unwrap_or_else(|e| panic!("sign_in {id}: {e:#}"))
}

fn sign_in(node: &StandIn, id: &str) -> Value {
    sign_in_as(node, id, "james")
}

fn save(node: &StandIn, id: &str) -> Result<Value, String> {
    node.call("credentials.code", json!({"form": "login", "session": {"id": id}, "code": "save"}))
        .map_err(|e| format!("{e:#}"))
}

/// The pane opened, watched, and controlled for 10 minutes, with a frame in, so the page's size is known.
fn controlled_pane(node: &StandIn, id: &str) -> PaneView {
    let pane = node.open_pane("signin", json!({"session": id})).unwrap();
    pane.viewers(1).unwrap();
    pane.wait(Duration::from_secs(5), |p| p.frame_count() > 0).expect("a frame while watched");
    pane.control(Some(unix() + 600), "james", "MacBook Pro").unwrap();
    pane
}

fn refusal(r: Result<(), impl std::fmt::Display>) -> String {
    match r {
        Ok(()) => "taken".into(),
        Err(e) => format!("{e:#}"),
    }
}

/// One line of evidence for the grid: `EVIDENCE r01: …`, printed with --nocapture.
fn evidence(row: &str, line: impl AsRef<str>) {
    println!("EVIDENCE {row}: {}", line.as_ref());
}

/// What was typed into the page, as the browser would put it in a field: each keyDown's or char's text.
fn typed(got: &[Value]) -> String {
    got.iter()
        .filter(|m| m["type"] == "input_keyboard" && matches!(m["eventType"].as_str(), Some("keyDown" | "char")))
        .filter_map(|m| m["text"].as_str())
        .collect()
}

// ------------------------------------------------------------------ 1-2: input from the apps reaches the page

/// Row 1: the Mac app (Next) to another machine's browser. Next's events, exactly as its `RemoteEvent::event()`
/// writes them (macos-next next-board pane_control.rs): a click on a field, keys that type, a paste.
#[test]
fn r01_mac_app_click_a_field_type_and_the_text_reaches_the_page() {
    let fake = Fake::new();
    let stream = FakeStream::start(&fake);
    let node = node(&fake, json!({}));
    sign_in(&node, "r01");
    let pane = controlled_pane(&node, "r01");
    // Next: a move, then down and up, x and y to 4 places, button and clicks only on down/up
    for e in [
        json!({"kind": "pointer", "x": 0.5, "y": 0.4, "phase": "move"}),
        json!({"kind": "pointer", "x": 0.5, "y": 0.4, "phase": "down", "button": "left", "clicks": 1}),
        json!({"kind": "pointer", "x": 0.5, "y": 0.4, "phase": "up", "button": "left", "clicks": 1}),
        // Next's keys: code, chars, mods (an empty list), phase down then up
        json!({"kind": "key", "code": 4, "chars": "h", "mods": [], "phase": "down"}),
        json!({"kind": "key", "code": 4, "chars": "", "mods": [], "phase": "up"}),
        json!({"kind": "key", "code": 34, "chars": "i", "mods": [], "phase": "down"}),
        json!({"kind": "key", "code": 34, "chars": "", "mods": [], "phase": "up"}),
        json!({"kind": "text", "text": "@example.dev"}),
    ] {
        pane.control_input(e.clone()).unwrap_or_else(|err| panic!("{e} refused: {err:#}"));
    }
    // 3 pointer, 4 key and 12 char messages
    let got = stream.wait_inputs(19);
    assert_eq!(got.len(), 19, "{got:?}");
    let press = got.iter().find(|m| m["eventType"] == "mousePressed").expect("a mousePressed reached the page");
    assert_eq!((press["x"].as_f64(), press["y"].as_f64()), (Some(640.0), Some(288.0)));
    assert_eq!(typed(&got), "hi@example.dev");
    evidence(
        "r01",
        format!("click at ({}, {}), typed {:?}, {} messages", press["x"], press["y"], typed(&got), got.len()),
    );
}

/// Row 2: the same from the iPhone app (ios PaneControl.swift `event` and PaneControlView's tap): a tap is a move, a
/// down and an up; numbers are JSON doubles; its keyboard sends text and editing keys by code with empty chars.
#[test]
fn r02_iphone_tap_a_field_type_and_the_text_reaches_the_page() {
    let fake = Fake::new();
    let stream = FakeStream::start(&fake);
    let node = node(&fake, json!({}));
    sign_in(&node, "r02");
    let pane = node.open_pane("signin", json!({"session": "r02"})).unwrap();
    pane.viewers(1).unwrap();
    pane.wait(Duration::from_secs(5), |p| p.frame_count() > 0).unwrap();
    pane.control(Some(unix() + 600), "james", "iPhone").unwrap();
    for e in [
        json!({"kind": "pointer", "x": 0.25, "y": 0.6, "phase": "move"}),
        json!({"kind": "pointer", "x": 0.25, "y": 0.6, "phase": "down", "button": "left", "clicks": 1.0}),
        json!({"kind": "pointer", "x": 0.25, "y": 0.6, "phase": "up", "button": "left", "clicks": 1.0}),
        json!({"kind": "text", "text": "bob"}),
        json!({"kind": "key", "code": 51.0, "chars": "", "mods": [], "phase": "down"}),
        json!({"kind": "key", "code": 51.0, "chars": "", "mods": [], "phase": "up"}),
    ] {
        pane.control_input(e.clone()).unwrap_or_else(|err| panic!("{e} refused: {err:#}"));
    }
    let got = stream.wait_inputs(8);
    let press = got.iter().find(|m| m["eventType"] == "mousePressed").expect("a mousePressed reached the page");
    assert_eq!(
        (press["x"].as_f64(), press["y"].as_f64(), press["clickCount"].as_i64()),
        (Some(320.0), Some(432.0), Some(1))
    );
    assert_eq!(typed(&got), "bob");
    let back = got.iter().find(|m| m["key"] == "Backspace").expect("Backspace reached the page");
    assert_eq!(back["eventType"], "rawKeyDown");
    evidence("r02", format!("tap at ({}, {}), typed {:?}, then Backspace", press["x"], press["y"], typed(&got)));
}

// ------------------------------------------------------------------ 3: without control

/// Row 3: no grant is refused with "control is off"; a grant that ran out, and one that runs out while held, are
/// refused too; nothing reaches the page.
#[test]
fn r03_control_off_or_run_out_is_refused_and_nothing_reaches_the_page() {
    let fake = Fake::new();
    let stream = FakeStream::start(&fake);
    let node = node(&fake, json!({}));
    sign_in(&node, "r03");
    let pane = node.open_pane("signin", json!({"session": "r03"})).unwrap();
    pane.viewers(1).unwrap();
    pane.wait(Duration::from_secs(5), |p| p.frame_count() > 0).unwrap();
    let click = json!({"kind": "pointer", "x": 0.5, "y": 0.5, "phase": "down", "button": "left", "clicks": 1});
    let off = refusal(pane.control_input(click.clone()));
    assert!(off.contains("control is off"), "{off}");
    pane.control(Some(unix() - 1), "james", "MacBook Pro").unwrap();
    let past = refusal(pane.control_input(click.clone()));
    assert!(past.contains("ran out"), "a grant already over: {past}");
    pane.control(Some(unix() + 2), "james", "MacBook Pro").unwrap();
    std::thread::sleep(Duration::from_millis(2100));
    let lapsed = refusal(pane.control_input(json!({"kind": "text", "text": "x"})));
    assert!(lapsed.contains("ran out"), "a grant that ran out while held: {lapsed}");
    std::thread::sleep(Duration::from_millis(300));
    assert!(stream.inputs().is_empty(), "nothing reached the page: {:?}", stream.inputs());
    evidence("r03", format!("off: {off:?}; past: {past:?}; lapsed: {lapsed:?}; page got 0"));
}

// ------------------------------------------------------------------ 4: where a click lands

/// Row 4: x and y are 0-1 of the picture the app shows (the app takes off the letterbox: Next's control::point). The
/// extension puts them on the page's own size, from the frames' metadata, whatever the picture's pixels: a 390x844
/// phone-shaped page sent as a 64x138 JPEG. Corners, edges and the middle.
#[test]
fn r04_a_click_lands_on_the_page_at_the_edges_and_the_middle() {
    let fake = Fake::new();
    let stream = FakeStream::start_with(&fake, None, (390, 844));
    let node = node(&fake, json!({}));
    sign_in(&node, "r04");
    let pane = controlled_pane(&node, "r04");
    // the size comes with the frames: wait until the extension has read one
    std::thread::sleep(Duration::from_millis(200));
    let spots =
        [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0), (0.5, 0.5), (0.5, 0.0), (0.0, 0.5), (1.0, 0.5), (0.5, 1.0)];
    for (x, y) in spots {
        pane.control_input(json!({"kind": "pointer", "x": x, "y": y, "phase": "move"})).unwrap();
    }
    let got = stream.wait_inputs(spots.len());
    let landed: Vec<(f64, f64)> = got.iter().map(|m| (m["x"].as_f64().unwrap(), m["y"].as_f64().unwrap())).collect();
    let want: Vec<(f64, f64)> = spots.iter().map(|(x, y)| (x * 390.0, y * 844.0)).collect();
    assert_eq!(landed, want);
    evidence("r04", format!("390x844 page: {landed:?}"));
}

/// Row 4b: full Chromium (nixos): the metadata says the 1280x720 window, the picture is its 1280x633 page. A click
/// lands on the page the picture shows, not 14% lower (EXT-219's live r04: the bottom and middle missed).
#[test]
fn r04b_a_page_shorter_than_its_window() {
    let fake = Fake::new();
    let stream = FakeStream::start_picture(&fake, None, (1280, 720), (1280, 633));
    let node = node(&fake, json!({}));
    sign_in(&node, "r04b");
    let pane = controlled_pane(&node, "r04b");
    std::thread::sleep(Duration::from_millis(200));
    let spots = [(0.0, 0.0), (0.5, 0.5), (1.0, 1.0)];
    for (x, y) in spots {
        pane.control_input(json!({"kind": "pointer", "x": x, "y": y, "phase": "move"})).unwrap();
    }
    let got = stream.wait_inputs(spots.len());
    let landed: Vec<(f64, f64)> = got.iter().map(|m| (m["x"].as_f64().unwrap(), m["y"].as_f64().unwrap())).collect();
    assert_eq!(landed, vec![(0.0, 0.0), (640.0, 316.5), (1280.0, 633.0)]);
    evidence("r04b", format!("metadata 1280x720, picture 1280x633: {landed:?}"));
}

// ------------------------------------------------------------------ 5: keys

/// Row 5: letters (shifted too), Tab, Return, Backspace, cmd+V, a paste (how Next and the iPhone send ⌘V: as text),
/// and a 6-digit code typed key by key and pasted.
#[test]
fn r05_keys_letters_tab_return_backspace_paste_and_a_code() {
    let fake = Fake::new();
    let stream = FakeStream::start(&fake);
    let node = node(&fake, json!({}));
    sign_in(&node, "r05");
    let pane = controlled_pane(&node, "r05");
    let key = |code: u64, chars: &str, mods: Value| {
        pane.control_input(json!({"kind": "key", "code": code, "chars": chars, "mods": mods.clone(), "phase": "down"}))
            .unwrap();
        pane.control_input(json!({"kind": "key", "code": code, "chars": "", "mods": mods, "phase": "up"})).unwrap();
    };
    key(0, "A", json!(["shift"])); // A
    key(0, "b", json!([])); // b
    key(48, "", json!([])); // Tab
    key(51, "", json!([])); // Backspace
    key(36, "", json!([])); // Return
    key(9, "v", json!(["cmd"])); // ⌘V as a key
    pane.control_input(json!({"kind": "text", "text": "pasted"})).unwrap(); // ⌘V as the apps send it
    for (code, digit) in [(18, "1"), (19, "2"), (20, "3"), (21, "4"), (23, "5"), (22, "6")] {
        key(code, digit, json!([]));
    }
    pane.control_input(json!({"kind": "text", "text": "654321"})).unwrap();
    let got = stream.wait_inputs(36);
    let down: Vec<&Value> =
        got.iter().filter(|m| matches!(m["eventType"].as_str(), Some("keyDown" | "rawKeyDown"))).collect();
    let by_key = |k: &str| down.iter().find(|m| m["key"] == k).copied().unwrap_or_else(|| panic!("no {k} in {got:?}"));
    assert_eq!((by_key("A")["text"].as_str(), by_key("A")["modifiers"].as_i64()), (Some("A"), Some(8)));
    assert_eq!(
        (by_key("Tab")["eventType"].as_str(), by_key("Tab")["windowsVirtualKeyCode"].as_i64()),
        (Some("rawKeyDown"), Some(9))
    );
    assert_eq!(
        (by_key("Backspace")["eventType"].as_str(), by_key("Backspace")["windowsVirtualKeyCode"].as_i64()),
        (Some("rawKeyDown"), Some(8))
    );
    assert_eq!(by_key("Enter")["text"], "\r");
    let v = by_key("v");
    let cmd = if cfg!(target_os = "macos") { 4 } else { 2 };
    assert_eq!((v["modifiers"].as_i64(), v.get("text")), (Some(cmd), None), "⌘V is a shortcut, never types v");
    assert_eq!(typed(&got), "Ab\rpasted123456654321");
    evidence("r05", format!("typed {:?}; Tab/Backspace raw; ⌘V modifiers {cmd}", typed(&got)));
}

// ------------------------------------------------------------------ 6: scroll

/// Row 6: a scroll goes to the page as a wheel at its place, the app's dy > 0 (up) as Chrome's deltaY < 0; one with
/// no place goes where the pointer last was.
#[test]
fn r06_scroll_goes_to_the_page_up_and_down() {
    let fake = Fake::new();
    let stream = FakeStream::start(&fake);
    let node = node(&fake, json!({}));
    sign_in(&node, "r06");
    let pane = controlled_pane(&node, "r06");
    pane.control_input(json!({"kind": "scroll", "dx": 0.0, "dy": -120.0, "x": 0.5, "y": 0.5})).unwrap();
    pane.control_input(json!({"kind": "scroll", "dx": 0.0, "dy": 120.0, "x": 0.25, "y": 0.75})).unwrap();
    pane.control_input(json!({"kind": "scroll", "dx": 30.0, "dy": 0.0})).unwrap();
    let got = stream.wait_inputs(3);
    let w: Vec<(f64, f64, f64, f64)> = got
        .iter()
        .map(|m| {
            (
                m["x"].as_f64().unwrap(),
                m["y"].as_f64().unwrap(),
                m["deltaX"].as_f64().unwrap(),
                m["deltaY"].as_f64().unwrap(),
            )
        })
        .collect();
    assert!(got.iter().all(|m| m["eventType"] == "mouseWheel"), "{got:?}");
    assert_eq!(w, [(640.0, 360.0, 0.0, 120.0), (320.0, 540.0, 0.0, -120.0), (320.0, 540.0, -30.0, 0.0)]);
    evidence("r06", format!("wheels (x, y, dx, dy): {w:?}"));
}

// ------------------------------------------------------------------ 7: Save and Cancel

/// Row 7: Save seals the session's state as the login, and a later `browser.run` with that login signs in from it.
#[test]
fn r07_save_seals_the_session_and_a_later_run_with_the_login_is_signed_in() {
    let fake = Fake::new();
    let _stream = FakeStream::start(&fake);
    let node = node(&fake, json!({}));
    sign_in(&node, "r07");
    let _pane = controlled_pane(&node, "r07");
    std::fs::write(fake.dir.path().join("page.url"), "https://stage.example.dev/home").unwrap();
    let saved = save(&node, "r07").unwrap();
    let record = saved["value"].as_str().unwrap().to_string();
    let v: Value = serde_json::from_str(&record).unwrap();
    assert_eq!(v["vars"]["URL"], "https://stage.example.dev");
    assert!(v["vars"]["STATE"].as_str().unwrap().contains("cookie-v4lue-1"));
    drop(node);
    let later = node_with_secrets(&fake, json!({}), &[("browser.stagesheep", record.as_str())]);
    let run = later
        .run(
            "browser.run",
            json!({"args": ["open", "https://stage.example.dev/home"], "agent": "gridbot", "login": "stagesheep"}),
        )
        .unwrap();
    assert_eq!(run.result["signed_in"], "state", "{}", run.result);
    let loaded = std::fs::read_to_string(fake.dir.path().join("state.loaded")).unwrap();
    assert!(loaded.contains("cookie-v4lue-1"), "the run loaded the saved state");
    evidence(
        "r07",
        format!("record URL {}, run signed_in={}, state loaded", v["vars"]["URL"], run.result["signed_in"]),
    );
}

/// Row 7b: Cancel (the form closes the pane) seals nothing: no state is saved, the session and its files go, and a
/// Save after is refused.
#[test]
fn r07b_cancel_seals_nothing() {
    let fake = Fake::new();
    let _stream = FakeStream::start(&fake);
    let node = node(&fake, json!({}));
    sign_in(&node, "r07b");
    let pane = controlled_pane(&node, "r07b");
    pane.close("cancelled").unwrap();
    let dir = node.state_dir_path().join("signins").join("signin-r07b");
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while dir.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!dir.exists(), "its files are gone");
    assert!(fake.calls_of("state").is_empty(), "no state was saved");
    let after = save(&node, "r07b").unwrap_err();
    assert!(after.contains("has ended"), "{after}");
    let closed: Vec<String> = fake.calls_of("close").iter().filter_map(|c| c.flag("--session")).collect();
    assert_eq!(closed, ["signin-r07b"]);
    evidence("r07b", format!("state saves: 0; closed {closed:?}; Save after: {after:?}"));
}

// ------------------------------------------------------------------ 8: a window on the same Mac

/// Whether any call for `session` asked agent-browser for a visible window.
fn headed(fake: &Fake, session: &str) -> bool {
    fake.calls().iter().any(|c| {
        c.flag("--session").as_deref() == Some(session)
            && (c.args.iter().any(|a| a == "--headed") || matches!(c.headed.as_str(), "1" | "true"))
    })
}

/// Row 8: the app on the same Mac opens the pane with `window: true` in its target (signinlocal's interface,
/// EXT-219): the session is opened headed, the pane sends no frames, Save seals it, and the window closes.
#[test]
fn r08_local_window_opens_saves_and_closes() {
    let fake = Fake::new();
    let _stream = FakeStream::start(&fake);
    let node = node(&fake, json!({}));
    sign_in(&node, "r08");
    let pane = node.open_pane("signin", json!({"session": "r08", "window": true})).unwrap();
    pane.viewers(1).unwrap();
    std::thread::sleep(Duration::from_millis(600));
    let window = headed(&fake, "signin-r08");
    let frames = pane.frame_count();
    std::fs::write(fake.dir.path().join("page.url"), "https://stage.example.dev/home").unwrap();
    let saved = save(&node, "r08");
    let closed = fake.calls_of("close").iter().any(|c| c.flag("--session").as_deref() == Some("signin-r08"));
    evidence("r08", format!("headed open: {window}; frames sent: {frames}; save: {}; closed: {closed}", saved.is_ok()));
    assert!(window, "a visible window was asked for");
    assert_eq!(frames, 0, "no video while the window is up");
    assert!(saved.is_ok(), "{saved:?}");
    assert!(closed, "the window closed after Save");
}

/// Row 8b: a second pane on the same sign-in while the window is up (the iPhone opens it, no `window`). Either it's
/// refused with a message, or it opens with no video; then the phone's pane closes. Through all of it the window
/// stays (no close, no reopen), and the Mac's pane stays open with its Save: closing the phone's pane must not end the
/// sign-in (patchbay's review of pointman-browser#17).
#[test]
fn r08b_a_second_pane_leaves_the_window_alone() {
    let fake = Fake::new();
    let _stream = FakeStream::start(&fake);
    let node = node(&fake, json!({}));
    sign_in(&node, "r08b");
    let mac = node.open_pane("signin", json!({"session": "r08b", "window": true})).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let closes_of =
        || fake.calls_of("close").iter().filter(|c| c.flag("--session").as_deref() == Some("signin-r08b")).count();
    let (opens_before, closes_before) = (fake.calls_of("open").len(), closes_of());
    let (phone_said, frames) = match node.open_pane("signin", json!({"session": "r08b"})) {
        Err(e) => (format!("refused: {e:#}"), 0),
        Ok(phone) => {
            phone.viewers(1).unwrap();
            std::thread::sleep(Duration::from_millis(600));
            let frames = phone.frame_count();
            phone.close("closed").unwrap();
            ("opened, then closed".to_string(), frames)
        }
    };
    std::thread::sleep(Duration::from_millis(500));
    let window = headed(&fake, "signin-r08b");
    let closes = closes_of() - closes_before;
    let reopened = fake.calls_of("open").len() - opens_before;
    let mac_open = mac.closed().is_none();
    let alive = node.state_dir_path().join("signins").join("signin-r08b").is_dir();
    evidence(
        "r08b",
        format!("phone: {phone_said}; phone frames: {frames}; window closes after: {closes}; reopened: {reopened}; Mac pane open: {mac_open}; sign-in alive: {alive}"),
    );
    assert!(window, "the window was opened");
    assert_eq!((closes, reopened), (0, 0), "the window stays as it is");
    assert_eq!(frames, 0, "the phone shows the message, not video");
    assert!(mac_open, "the Mac's pane keeps its Save: {:?}", mac.closed());
    assert!(alive, "the sign-in is still going");
}

// ------------------------------------------------------------------ 9: two at once

/// Row 9: two sign-ins at once, each with its own stream. Input goes only to the pane it was meant for; a grant on
/// one isn't a grant on the other; and someone else's sign-in doesn't open for you.
#[test]
fn r09_two_panes_at_once_input_goes_only_where_it_was_meant() {
    let fake = Fake::new();
    let a = FakeStream::start_with(&fake, Some("signin-r09a"), (1280, 720));
    let b = FakeStream::start_with(&fake, Some("signin-r09b"), (1280, 720));
    let node = node(&fake, json!({}));
    sign_in(&node, "r09a");
    sign_in(&node, "r09b");
    let pa = controlled_pane(&node, "r09a");
    let pb = node.open_pane("signin", json!({"session": "r09b"})).unwrap();
    pb.viewers(1).unwrap();
    pb.wait(Duration::from_secs(5), |p| p.frame_count() > 0).unwrap();
    pa.control_input(json!({"kind": "text", "text": "for-a"})).unwrap();
    let b_off = refusal(pb.control_input(json!({"kind": "text", "text": "for-b"})));
    assert!(b_off.contains("control is off"), "A's grant isn't B's: {b_off}");
    pb.control(Some(unix() + 600), "james", "iPhone").unwrap();
    pb.control_input(json!({"kind": "text", "text": "for-b"})).unwrap();
    a.wait_inputs(5);
    b.wait_inputs(5);
    std::thread::sleep(Duration::from_millis(200));
    let (ta, tb) = (typed(&a.inputs()), typed(&b.inputs()));
    assert_eq!((ta.as_str(), tb.as_str()), ("for-a", "for-b"));
    // a second person's sign-in on the same machine
    sign_in_as(&node, "r09c", "alex");
    let theirs =
        node.open_pane("signin", json!({"session": "r09c"})).err().map(|e| format!("{e:#}")).unwrap_or_default();
    assert!(theirs.contains("someone else's"), "{theirs}");
    evidence("r09", format!("A got {ta:?}, B got {tb:?}; B before its grant: {b_off:?}; alex's: {theirs:?}"));
}

/// Row 9b: the same sign-in opened in a second pane (another window or device): the first closes, and its input
/// can't reach the page any more.
#[test]
fn r09b_the_same_sign_in_in_a_second_pane_retires_the_first() {
    let fake = Fake::new();
    let stream = FakeStream::start(&fake);
    let node = node(&fake, json!({}));
    sign_in(&node, "r09d");
    let first = controlled_pane(&node, "r09d");
    let second = controlled_pane(&node, "r09d");
    first.wait(Duration::from_secs(5), |p| p.closed().is_some()).expect("the first pane closes");
    let old = refusal(first.control_input(json!({"kind": "text", "text": "old"})));
    second.control_input(json!({"kind": "text", "text": "new"})).unwrap();
    stream.wait_inputs(3);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(typed(&stream.inputs()), "new", "only the open pane's input");
    evidence(
        "r09b",
        format!("first closed ({:?}); its input: {old:?}; page typed {:?}", first.closed(), typed(&stream.inputs())),
    );
}

// ------------------------------------------------------------------ 10: idle

/// Row 10: a sign-in nobody touches ends by itself (15 minutes; 2 s here), its session closed and its files gone,
/// while one being used stays open.
#[test]
fn r10_idle_ends_it_and_use_keeps_it() {
    let fake = Fake::new();
    let _stream = FakeStream::start(&fake);
    let home = tempfile::tempdir().unwrap();
    let node = StandIn::new(ROOT)
        .env("HOME", home.path().to_str().unwrap())
        .roots([fake.dir.path().to_path_buf()])
        .binary(env!("CARGO_BIN_EXE_browser"))
        .machine("testbox")
        .env("POINTMAN_BROWSER_CLI", fake.path())
        .env("POINTMAN_BROWSER_NIXOS", "0")
        .env("POINTMAN_BROWSER_SIGNIN_IDLE_SECS", "2")
        .env("POINTMAN_BROWSER_SWEEP_SECS", "1")
        .start()
        .unwrap();
    sign_in(&node, "r10idle");
    sign_in(&node, "r10busy");
    let busy = controlled_pane(&node, "r10busy");
    let dir = |id: &str| node.state_dir_path().join("signins").join(format!("signin-{id}"));
    for _ in 0..10 {
        busy.control_input(json!({"kind": "pointer", "x": 0.5, "y": 0.5, "phase": "move"})).unwrap();
        std::thread::sleep(Duration::from_millis(500));
    }
    let (idle_gone, busy_kept) = (!dir("r10idle").exists(), dir("r10busy").exists());
    evidence("r10", format!("after 5 s: idle one ended: {idle_gone}; one in use kept: {busy_kept}"));
    assert!(idle_gone, "the untouched one ended");
    assert!(busy_kept, "the one in use stays");
    let closed: Vec<String> = fake.calls_of("close").iter().filter_map(|c| c.flag("--session")).collect();
    assert_eq!(closed, ["signin-r10idle"]);
}
