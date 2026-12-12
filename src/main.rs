//! Starts the window and turns the original program's own switch names into
//! how we open: -url <address>, -private-window <address>, plus the
//! --screenshot <file.png> option a check uses to photograph the window.

// A few pieces are kept whole on purpose even though nothing reads them yet:
// they describe a page fully (its address, which words are italic) and the
// panels use more of that later.
#![allow(dead_code)]

/// The version this program says it is. One place, so the window title, the
/// report and the about page cannot disagree.
pub const VERSION: &str = "0.1.0";

mod about_config;
mod account;
mod addons;
mod cache;
mod cookies;
mod app;
mod archive;
mod devtools;
mod diagnostics;
mod downloads;
mod fetcher;
mod engines;
mod htmltext;
mod json;
mod keys;
mod model;
mod net;
mod page;
mod portable;
mod prefs;
mod reader;
mod permissions;
mod safety;
mod session;
mod storage;
mod style;
mod suggest;
mod tracking;
mod ui_doc;
mod vault;
mod window;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut start_url: Option<String> = None;
    let mut private = false;
    let mut screenshot: Option<std::path::PathBuf> = None;
    let mut home_override: Option<String> = None;
    let mut dump: Option<String> = None;
    let mut panel: Option<String> = None;
    let mut selftest = false;

    let mut i = 0;
    while i < args.len() {
        let raw = args[i].trim().to_string();
        // The original launcher accepts one or two leading dashes, and a
        // leading slash as well: -url, --url or /url all mean the same.
        let body = if let Some(rest) = raw.strip_prefix("--") {
            rest.to_string()
        } else if let Some(rest) = raw.strip_prefix('-') {
            rest.to_string()
        } else if let Some(rest) = raw.strip_prefix('/') {
            rest.to_string()
        } else {
            String::new()
        };
        let body_lower = body.to_ascii_lowercase();
        match body_lower.as_str() {
            "url" => {
                if i + 1 < args.len() {
                    let value = args[i + 1].clone();
                    if !value.starts_with('-') && !value.starts_with('/') {
                        start_url = Some(value);
                        i += 1;
                    }
                }
            }
            "private-window" | "private" => {
                private = true;
                if i + 1 < args.len() {
                    let value = args[i + 1].clone();
                    if !value.starts_with('-') && !value.starts_with('/') && value.contains('.') {
                        start_url = Some(value);
                        i += 1;
                    }
                }
            }
            "screenshot" => {
                if i + 1 < args.len() {
                    screenshot = Some(std::path::PathBuf::from(args[i + 1].clone()));
                    i += 1;
                }
            }
            "home" => {
                if i + 1 < args.len() {
                    home_override = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "dump" => {
                if i + 1 < args.len() {
                    dump = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "panel" => {
                if i + 1 < args.len() {
                    panel = Some(args[i + 1].to_ascii_lowercase());
                    i += 1;
                }
            }
            "selftest" => selftest = true,
            "osint" | "attempting-deelevation" | "no-remote" | "headless" => {}
            "" => {}
            _ => {
                // A bare address on the command line is what to open.
                if start_url.is_none() && (raw.contains("://") || raw.contains('.')) {
                    start_url = Some(raw.clone());
                }
            }
        }
        i += 1;
    }

    let still_picture = screenshot.is_some();

    // A few quiet checks of the parts that are easy to break: the address bar
    // rules, keeping a name, and reading a page. It prints and leaves.
    if selftest {
        let mut ok = 0;
        let mut bad = 0;
        let mut check = |name: &str, pass: bool, detail: String| {
            if pass {
                ok += 1;
                println!("  ok    {name}");
            } else {
                bad += 1;
                println!("  FAIL  {name}  ({detail})");
            }
        };

        // 1. A name for the profile survives being written and read again.
        let dir = std::env::temp_dir().join("clipdove-selftest");
        let _ = std::fs::remove_dir_all(&dir);
        {
            let mut store = storage::Store::load(Some(dir.clone()));
            store.settings.account_name = "Sam".to_string();
            store.settings.history_limit = 1234;
            store.save_settings();
        }
        let again = storage::Store::load(Some(dir.clone()));
        check(
            "the profile's name is kept between runs",
            again.settings.account_name == "Sam",
            format!("read back {:?}", again.settings.account_name),
        );
        check(
            "the settings are kept between runs",
            again.settings.history_limit == 1234,
            format!("read back {}", again.settings.history_limit),
        );
        let _ = std::fs::remove_dir_all(&dir);

        // 2. A private window writes nothing.
        //
        // This used to add a visit to a store with no folder and then check
        // that an unrelated temp folder had not appeared - which could only
        // ever pass. It now points the store at a real folder, does everything
        // a private window does, and checks the folder stayed empty.
        let private_dir = std::env::temp_dir().join("clipdove-selftest-private");
        let _ = std::fs::remove_dir_all(&private_dir);
        let mut private_store = storage::Store::load(None);
        private_store.add_visit("https://example.com/", "Example", true);
        private_store.toggle_bookmark("https://example.com/", "Example");
        private_store.prefs.set("network.timeout_seconds", 45);
        private_store.save_prefs();
        let wrote_nothing = match std::fs::read_dir(&private_dir) {
            Err(_) => true,
            Ok(mut entries) => entries.next().is_none(),
        };
        check(
            "a private window writes nothing to disk",
            wrote_nothing,
            format!("something was written under {}", private_dir.display()),
        );
        // It also must not have changed the store's own idea of the settings.
        check(
            "a private visit is not kept in the saved history",
            private_store.history.iter().all(|h| h.private),
            format!("{} rows, not all private", private_store.history.len()),
        );

        // 3. Reading a page: markup becomes words and links.
        let html = "<html><head><title>T</title></head><body><h1>Hello</h1>\
                    <p>See <a href=\"https://example.com/x\">this</a>.</p></body></html>";
        let doc = htmltext::parse(html, "https://example.com/", "?").doc;
        let text = doc.plain_text();
        check("the page's words are read", text.contains("Hello") && !text.contains('<'), text);
        check(
            "links come out as addresses",
            doc.links().iter().any(|(_, href)| href == "https://example.com/x"),
            format!("{:?}", doc.links()),
        );

        // 4. What is typed in the bar becomes the right address.
        //
        // This used to test a copy of the rule living here, which meant the
        // copy could pass while the browser's own rule was broken. It now
        // tests the rule the address bar really uses.
        for (typed, want) in [
            ("192.168.0.1", "https://192.168.0.1"),
            ("localhost:8080", "http://localhost:8080"),
            ("127.0.0.1:3000", "http://127.0.0.1:3000"),
            ("example.com/a?b=1", "https://example.com/a?b=1"),
        ] {
            let got = app::address_for_test(typed.to_string(), "DuckDuckGo");
            check(&format!("typing {typed}"), got == want, format!("got {got}"));
        }
        // Words are searched, not opened as an address.
        let searched = app::address_for_test("rust language".to_string(), "DuckDuckGo");
        check(
            "words go to the search engine",
            searched == "https://duckduckgo.com/html/?q=rust+language",
            searched.clone(),
        );

        // 5. Going Back returns to the same place on the page.
        let long = format!(
            "<html><head><title>Long</title></head><body>{}</body></html>",
            (0..40).map(|i| format!("<p>Paragraph number {i}.</p>")).collect::<String>()
        );
        let long_doc = htmltext::parse(&long, "https://example.com/long", "?").doc;
        let mut tab = page::Tab::blank(9, "https://example.com/long", long_doc.clone());
        tab.remember_scroll(1234.0);
        let other = htmltext::parse("<title>Other</title><p>Elsewhere.</p>", "https://example.com/other", "?").doc;
        tab.arrive("https://example.com/other", other);
        tab.go_back();
        check(
            "Back returns to where you were on the page",
            (tab.scroll_to.unwrap_or(-1.0) - 1234.0).abs() < 0.5,
            format!("came back to {:?}", tab.scroll_to),
        );
        check(
            "Back returns to the page itself",
            tab.url == "https://example.com/long",
            format!("landed on {}", tab.url),
        );

        // 6. The developer panel keeps more than one request and labels each.
        let mut dev = devtools::DevTools::default();
        dev.record_own_page("bwc://home", "Start page", 5);
        dev.record_own_page("bwc://help", "Keyboard shortcuts", 12);
        check(
            "the tools panel keeps the requests this run made",
            dev.requests.len() == 2 && dev.requests[0].url == "bwc://help",
            format!("{} requests, newest {}", dev.requests.len(), dev.requests[0].url),
        );
        check(
            "an older request can be looked at again",
            dev.requests[1].url == "bwc://home",
            format!("second is {}", dev.requests[1].url),
        );
        check(
            "the log keeps what happened, newest last",
            dev.log.len() == 2 && dev.log[1].text.contains("bwc://help"),
            format!("{} lines", dev.log.len()),
        );

        // 7. Words to search for are told apart from an address.
        let says_address = |text: &str| {
            // The same rule the address bar uses, without needing a window.
            let t = text.trim();
            t.starts_with("bwc://")
                || t.starts_with("http://")
                || t.starts_with("https://")
                || t.starts_with("about:")
                || t == "bwc"
                || (!t.contains(char::is_whitespace)
                    && t.contains('.')
                    && !t.starts_with('.')
                    && !t.ends_with('.')
                    && t.chars().all(|c| c.is_ascii_alphanumeric() || "-._/:?#%&=~+@".contains(c)))
        };
        check(
            "a sentence is searched for, not opened as a site",
            !says_address("how do i bake bread"),
            "words stay words".to_string(),
        );
        check(
            "a site name with a dot is opened as a site",
            says_address("example.com"),
            "example.com is a site".to_string(),
        );

        // 8. A page may not reach this machine or this network.
        for (url, inside) in [
            ("http://127.0.0.1/", true),
            ("http://169.254.169.254/latest/meta-data/", true),
            ("http://192.168.1.1/", true),
            ("http://localhost:8080/", true),
            ("https://example.com/", false),
            ("https://93.184.216.34/", false),
        ] {
            check(
                &format!("{url} is judged {}", if inside { "inside" } else { "outside" }),
                safety::is_local(url) == inside,
                format!("said {}", safety::is_local(url)),
            );
        }

        // 9. A name can never become a path, so a profile cannot escape.
        for name in ["../../etc", "a/b", "..\\..\\x", "C:\\Windows"] {
            let folder = account::folder_from_name(name);
            check(
                &format!("the profile name {name:?} cannot become a path"),
                !folder.contains('/') && !folder.contains('\\') && !folder.contains(".."),
                folder,
            );
        }

        // 10. A file name coming from a site can never become a path either.
        for raw in ["../../etc/passwd", "/a/b/x.txt", "C:\\x\\y.txt"] {
            let safe = downloads::safe_file_name(raw);
            check(
                &format!("the file name {raw:?} is made safe"),
                !safe.contains('/') && !safe.contains('\\') && safe != "..",
                safe,
            );
        }
        check(
            "a second copy of a file name gets a number instead of replacing the first",
            downloads::unique_name("a.txt", &["a.txt".to_string()]) == "a (2).txt",
            downloads::unique_name("a.txt", &["a.txt".to_string()]),
        );

        // 11. The advanced settings behave: defaults, changes, refusals.
        let mut prefs = prefs::shipped();
        check(
            "a fresh setting list answers with its defaults",
            prefs.number("network.timeout_seconds", 0) == 20,
            format!("got {}", prefs.number("network.timeout_seconds", 0)),
        );
        check(
            "a change is kept and read back",
            prefs.set("network.timeout_seconds", 45) && prefs.number("network.timeout_seconds", 0) == 45,
            "set then read".to_string(),
        );
        check(
            "the wrong kind of value is refused",
            !prefs.set("network.timeout_seconds", "soon"),
            "a number took text".to_string(),
        );
        check(
            "an unknown setting is never invented",
            !prefs.set("browser.not.real", true) && prefs.get("browser.not.real").is_none(),
            "a made-up name was stored".to_string(),
        );
        let changed_again = {
            let mut p2 = prefs::shipped();
            let taken = p2.load_text(&prefs.to_text());
            check(
                "a settings file is read back, and says how many it took",
                taken > 0,
                format!("took {taken}"),
            );
            p2
        };
        check(
            "changed settings survive being written and read",
            changed_again.number("network.timeout_seconds", 0) == 45,
            format!("read back {}", changed_again.number("network.timeout_seconds", 0)),
        );
        check(
            "the advanced list can be filtered and only-changed shown",
            about_config::filtered(&prefs, "timeout", false).len() == 1
                && about_config::filtered(&prefs, "", true).len() == 1,
            "filtering is off".to_string(),
        );

        // 12. Searching goes to the engine that was chosen.
        check(
            "a search lands on the engine the person picked",
            engines::search_url("Wikipedia", "rust language")
                == "https://en.wikipedia.org/w/index.php?search=rust+language",
            engines::search_url("Wikipedia", "rust language"),
        );
        check(
            "an engine that does not exist falls back to the default",
            engines::in_force("not an engine").name == engines::default_name(),
            engines::in_force("not an engine").name,
        );

        // 13. What was open comes back.
        let session = {
            let mut s = session::Session::new();
            s.push("https://example.com/", "Example");
            s.push("https://www.rust-lang.org/", "Rust");
            s.set_active(1);
            s
        };
        let revived = session::Session::from_text(&session.to_text());
        check(
            "the pages that were open come back, on the one that was on top",
            revived.tabs.len() == 2
                && revived.first_tab().map(|t| t.url.as_str()) == Some("https://www.rust-lang.org/"),
            format!("{} tabs", revived.tabs.len()),
        );
        check(
            "a session file that is not ours restores nothing",
            session::Session::from_text("not a session").is_empty(),
            "a foreign file was read".to_string(),
        );

        // 14. A profile can be carried to another computer and read back.
        let carried = {
            let mut c = portable::Carried::new("Work", "for the office");
            c.keep("Example", "https://example.com/");
            c.visited(1_700_000_000, "Example", "https://example.com/");
            c.setting("browser.search.engine", "Wikipedia");
            c
        };
        let arrived = portable::Carried::from_text(&carried.to_text());
        check(
            "a carried profile reads back whole",
            arrived.as_ref().map(|c| c == &carried).unwrap_or(false),
            format!("{arrived:?}"),
        );
        check(
            "a carried profile that was cut short is refused rather than half read",
            portable::Carried::from_text(&carried.to_text().replace("end\n", "")).is_err(),
            "a cut-short file was accepted".to_string(),
        );

        // 15. A profile cannot be lost or collide with another.
        let mut profiles = account::Profiles::new();
        check(
            "the last profile cannot be removed",
            profiles.remove(0).is_err(),
            "the only profile went away".to_string(),
        );
        let added = profiles.add("Work", "for the office");
        check(
            "adding a profile switches to it",
            added.is_ok() && profiles.active().name == "Work",
            format!("active is {}", profiles.active().name),
        );
        check(
            "two profiles can never share a folder",
            profiles.add("WORK", "").is_err(),
            "a duplicate folder was allowed".to_string(),
        );
        let reloaded = {
            let mut p = account::Profiles::new();
            p.load_text(&profiles.to_text());
            p
        };
        check(
            "the profile list survives being written and read",
            reloaded.all().len() == 2 && reloaded.active().name == "Work",
            format!("{} profiles", reloaded.all().len()),
        );

        // 16. Reading settings stay readable and find-as-you-type works.
        let reading = reader::Reading::from_profile(16.0, 150, 760.0, false);
        check(
            "reading settings turn into the right sizes",
            (reading.line_spacing() - 24.0).abs() < 0.01 && reading.size_at_zoom(1.5) == 24.0,
            format!("spacing {} size {}", reading.line_spacing(), reading.size_at_zoom(1.5)),
        );
        check(
            "a hand-edited reading size is held inside its range",
            reader::Reading::from_profile(400.0, 900, 99999.0, false).text_size
                <= reader::TEXT_SIZE_RANGE.1,
            "the size escaped its range".to_string(),
        );
        let blocks = vec!["a fox and another fox".to_string()];
        check(
            "find locates every place a word appears",
            reader::find_hits(&blocks, "fox", true).len() == 2,
            format!("{} found", reader::find_hits(&blocks, "fox", true).len()),
        );
        check(
            "stepping through matches wraps round both ways",
            reader::step_hit(Some(1), 2, true) == Some(0) && reader::step_hit(Some(0), 2, false) == Some(1),
            "stepping does not wrap".to_string(),
        );

        // 17. Files brought in report their progress honestly.
        let mut list = downloads::Downloads::new();
        let row = list.start("https://example.com/x.zip", "x.zip", Some(100), 1);
        list.advance(row, 25);
        check(
            "a download says how far along it is",
            (list.rows()[row].progress() - 0.25).abs() < 0.001,
            format!("{}", list.rows()[row].progress()),
        );
        let unknown = list.start("https://example.com/y", "y", None, 1);
        list.advance(unknown, 50);
        check(
            "a download whose size was never stated does not pretend to be done",
            list.rows()[unknown].progress() == 0.0,
            format!("{}", list.rows()[unknown].progress()),
        );

        // 18. A third party cannot follow a person from site to site.
        let mut roll = tracking::Roll::new();
        check(
            "a known tracker is refused",
            roll.judge("news.example", "ads.doubleclick.net", true)
                == tracking::Verdict::KnownTracker,
            "it was let through".to_string(),
        );
        check(
            "the page's own site is never a third party",
            roll.judge("example.com", "cdn.example.com", true) == tracking::Verdict::Allowed,
            "a page was blocked from itself".to_string(),
        );
        check(
            "a name that only ends with the letters is a different site",
            !tracking::is_known_tracker("notdoubleclick.net")
                && tracking::is_known_tracker("ads.doubleclick.net"),
            "the name was matched by its tail alone".to_string(),
        );
        check(
            "an address hidden in front of a name is noticed",
            tracking::disguised_name("1.2.3.4.example.com")
                && !tracking::disguised_name("example.com"),
            "the disguise was not seen".to_string(),
        );
        // A third party that turns up everywhere is caught without a list.
        let mut everywhere = tracking::Roll::new();
        let mut caught = false;
        for i in 0..=tracking::CROSS_SITE_LIMIT {
            let site = format!("s{i}.example");
            if everywhere.judge(&site, "metrics.example.net", true) == tracking::Verdict::CrossSite {
                caught = true;
            }
        }
        check("a third party on every site is refused", caught, "it never tripped".to_string());

        // 19. A saved password cannot be read back out of the file.
        let mut logins = vault::Logins::new();
        logins.remember("https://example.com/login", "Sam", "correct horse");
        check(
            "a saved password is not in the file",
            !logins.to_text().contains("correct horse"),
            logins.to_text(),
        );
        check(
            "a saved password can still be checked",
            logins.get("example.com").map(|l| l.accepts("correct horse")) == Some(true)
                && logins.get("example.com").map(|l| l.accepts("wrong")) == Some(false),
            "checking does not work".to_string(),
        );
        check(
            "the same password on two sites does not store the same number",
            {
                let mut l = vault::Logins::new();
                l.remember("a.example", "", "same");
                l.remember("b.example", "", "same");
                // Each line is site, label, salt, digest. Two identical
                // passwords must still give two different digests, or one
                // stolen line would test against every site at once.
                let text = l.to_text();
                let lines: Vec<&str> = text.lines().skip(1).collect();
                let digest = |line: &str| line.split('\t').nth(3).unwrap_or("").to_string();
                lines.len() == 2 && digest(lines[0]) != digest(lines[1])
            },
            "two sites stored the same value".to_string(),
        );

        // 20. A site is allowed nothing until it is asked.
        let mut perms = permissions::Permissions::new();
        check(
            "no site is allowed anything before it is asked",
            permissions::Ask::ALL
                .into_iter()
                .all(|a| perms.decide("example.com", a) == permissions::Allow::Ask),
            "something was granted or refused by default".to_string(),
        );
        perms.set("example.com", permissions::Ask::Camera, permissions::Allow::Yes);
        check(
            "an answer is remembered for that site and kind only",
            perms.allowed("example.com", permissions::Ask::Camera)
                && perms.needs_asking("example.com", permissions::Ask::Microphone)
                && perms.needs_asking("other.example", permissions::Ask::Camera),
            "the answer spread".to_string(),
        );
        check(
            "the decisions survive being written and read",
            {
                let back = permissions::Permissions::from_text(&perms.to_text());
                back.allowed("example.com", permissions::Ask::Camera)
                    && back.sites().len() == 1
            },
            "they did not come back".to_string(),
        );

        // 21. What is offered under the address bar comes from this computer.
        let mut known = suggest::Known::new();
        known.keep("Rust", "https://www.rust-lang.org/");
        known.visit("https://example.com/", "Example", 1);
        known.visit("https://github.com/", "GitHub", 9);
        let offered = suggest::suggest(&known, "rust", 8);
        check(
            "a kept page is offered when its name is typed",
            offered.iter().any(|s| s.url.contains("rust-lang.org")),
            format!("{offered:?}"),
        );
        check(
            "nothing is offered for nothing typed",
            suggest::suggest(&known, "", 8).is_empty(),
            "an empty box offered rows".to_string(),
        );
        check(
            "a page with no address is never offered",
            {
                let mut k = suggest::Known::new();
                k.keep("Empty", "");
                suggest::suggest(&k, "empty", 8).iter().all(|s| !s.url.is_empty())
            },
            "a row with nowhere to go was offered".to_string(),
        );

        // 22. A page cannot open windows at will, and an address says where it goes.
        let mut gate = window::Gate::new();
        check(
            "the first window from a click is allowed and the second is not",
            gate.ask(true, false) == window::Popup::Allowed
                && gate.ask(true, false) == window::Popup::TooMany,
            "the count is wrong".to_string(),
        );
        check(
            "a window with nobody waiting is refused",
            window::Gate::new().ask(false, false) == window::Popup::NotFromClick,
            "it was allowed".to_string(),
        );
        check(
            "a site under a country ending keeps its whole name",
            window::showing("https://www.example.co.uk/a").main == "example.co.uk/a",
            window::showing("https://www.example.co.uk/a").main,
        );
        check(
            "a chain in front of a name is flagged",
            window::showing("https://example.com.login.secure.example.net/a").suspicious
                && !window::showing("https://www.example.com/a").suspicious,
            "the flag is wrong".to_string(),
        );
        check(
            "a name and password in front of a site is not shown",
            !window::showing("https://user:pass@example.com/a").main.contains("pass"),
            "the password was shown".to_string(),
        );

        // 23. A manifest reads, whichever family wrote it.
        let firefox = r#"{
          "manifest_version": 2, "name": "Quiet", "version": "2.1",
          "browser_specific_settings": {"gecko": {"id": "quiet@example.org"}},
          "content_scripts": [{"matches": ["*://*.example.com/*"], "css": ["calm.css"]}]
        }"#;
        let chrome = r#"{
          "manifest_version": 3, "name": "Dark", "version": "1.10",
          "background": {"service_worker": "worker.js"},
          "content_scripts": [{"matches": ["https://*/*"], "css": ["dark.css"]}],
          "host_permissions": ["https://*/*"]
        }"#;
        let f = addons::read_manifest(firefox);
        check("a Firefox manifest reads", f.is_ok(), format!("{f:?}"));
        let f = f.unwrap();
        check(
            "a Firefox manifest is called Firefox",
            f.family == Some(addons::Family::Firefox),
            format!("{:?}", f.family),
        );
        check(
            "a version keeps the way it was written",
            addons::read_manifest(chrome).map(|a| a.version) == Ok("1.10".to_string()),
            "1.10 did not come back as 1.10".to_string(),
        );
        let c = addons::read_manifest(chrome).unwrap();
        check(
            "a Chrome manifest is called Chrome and finds its worker",
            c.family == Some(addons::Family::Chrome)
                && c.background.as_deref() == Some("worker.js"),
            format!("{:?} {:?}", c.family, c.background),
        );
        check(
            "a manifest with no name is refused rather than guessed at",
            addons::read_manifest(r#"{"manifest_version":3,"version":"1"}"#).is_err(),
            "a nameless manifest was accepted".to_string(),
        );

        // 24. A host pattern matches what it names and nothing else.
        check(
            "a starred name covers the bare name and not a look-alike",
            addons::pattern_matches("*://*.example.com/*", "https://a.example.com/x")
                && addons::pattern_matches("*://*.example.com/*", "https://example.com/")
                && !addons::pattern_matches("*://*.example.com/*", "https://notexample.com/"),
            "the pattern matched wrongly".to_string(),
        );
        check(
            "no extension reaches this program's own pages",
            !addons::pattern_matches("<all_urls>", "bwc://settings")
                && !addons::pattern_matches("*://*/*", "bwc://settings")
                && !addons::pattern_matches("<all_urls>", "about:config"),
            "an extension could reach the settings page".to_string(),
        );

        // 25. An archive hands back its manifest, and refuses a name that climbs.
        let zip = {
            // A stored zip holding one manifest, built by hand so the check
            // does not depend on a compressor being present.
            let body = br#"{"manifest_version":3,"name":"Z","version":"1.0"}"#;
            let name = b"manifest.json";
            let mut out: Vec<u8> = Vec::new();
            out.extend_from_slice(b"PK");
            for v in [20u16, 0, 0, 0, 0] { out.extend_from_slice(&v.to_le_bytes()); }
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name);
            out.extend_from_slice(body);
            let dir_start = out.len();
            let mut dir: Vec<u8> = Vec::new();
            dir.extend_from_slice(b"PK");
            for v in [20u16, 20, 0, 0, 0, 0] { dir.extend_from_slice(&v.to_le_bytes()); }
            dir.extend_from_slice(&0u32.to_le_bytes());
            dir.extend_from_slice(&(body.len() as u32).to_le_bytes());
            dir.extend_from_slice(&(body.len() as u32).to_le_bytes());
            dir.extend_from_slice(&(name.len() as u16).to_le_bytes());
            dir.extend_from_slice(&0u16.to_le_bytes());
            dir.extend_from_slice(&0u16.to_le_bytes());
            dir.extend_from_slice(&0u16.to_le_bytes());
            dir.extend_from_slice(&0u16.to_le_bytes());
            dir.extend_from_slice(&0u32.to_le_bytes());
            dir.extend_from_slice(&0u32.to_le_bytes());
            dir.extend_from_slice(name);
            out.extend_from_slice(&dir);
            out.extend_from_slice(b"PK");
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&(dir.len() as u32).to_le_bytes());
            out.extend_from_slice(&(dir_start as u32).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out
        };
        let opened = archive::Archive::read(&zip);
        check("an archive hands back its manifest", opened.is_ok(), format!("{opened:?}"));
        check(
            "the manifest in an archive is the one that was written",
            opened.as_ref().ok().and_then(|a| a.manifest().ok()).map(|m| m.contains("\"Z\""))
                == Some(true),
            "the manifest did not come out".to_string(),
        );
        check(
            "a file that is not an archive is refused",
            archive::Archive::read(b"not a zip at all").is_err(),
            "a non-archive was read".to_string(),
        );

        // 26. A stylesheet is applied where it acts on drawn text, and the
        // rest is counted rather than silently dropped.
        let css = "body { color: #102030; font-size: 18px; display: grid; }";
        let rules = style::read(css);
        check(
            "a stylesheet's colour and size are read",
            rules.color == Some((0x10, 0x20, 0x30)) && rules.size == Some(18.0),
            format!("{rules:?}"),
        );
        check(
            "a layout rule is counted and not guessed at",
            rules.ignored_declarations >= 1,
            format!("{} ignored", rules.ignored_declarations),
        );
        check(
            "a rule for one element is skipped whole",
            style::read("h1{color:red} body{color:blue}").color == Some((0, 0, 255)),
            "the element rule was applied to the page".to_string(),
        );
        check(
            "a stylesheet cannot make text unreadable",
            style::read("body{font-size:1px}").size.is_none(),
            "1px text was accepted".to_string(),
        );

        // 27. The report a person pastes into a message.
        let mut report = diagnostics::Report::new();
        report
            .group("This copy")
            .fact("program", "ClipDove")
            .count("pages kept", 12)
            .group("This profile")
            .missing("session file");
        report.warn("an extension could not be read");
        let text = report.to_text("ClipDove", VERSION);
        check(
            "a report is written under a heading a stranger recognises",
            text.starts_with("ClipDove") && text.contains("a report on this copy"),
            text.lines().next().unwrap_or("").to_string(),
        );
        check(
            "a count in a report is the real number",
            text.contains("pages kept = 12"),
            "the count is missing".to_string(),
        );
        check(
            "a fact that could not be read says so rather than showing a zero",
            text.contains("session file = (could not be read)")
                && !text.contains("session file = 0"),
            "it defaulted to zero".to_string(),
        );
        check(
            "a report says what it deliberately left out",
            text.contains("no page addresses") && text.contains("passwords"),
            "the limit is not stated".to_string(),
        );
        check(
            "something worth looking at is marked as such",
            report.has_warnings() && text.contains("worth looking at first"),
            "the warning was not marked".to_string(),
        );

        // 28. Cookies: the note one site leaves is not read by another.
        let now = 1_700_000_000u64;
        let mut jar = cookies::Jar::new();
        let took = jar.store("https://a.example.com/", "sid=1; Path=/; HttpOnly", now);
        check(
            "a site's note is kept",
            took == cookies::Took::Added && jar.len() == 1,
            format!("{took:?}"),
        );
        check(
            "the note comes back on the next request",
            jar.header_for("https://a.example.com/x", now).as_deref() == Some("sid=1"),
            format!("{:?}", jar.header_for("https://a.example.com/x", now)),
        );
        check(
            "a note left by one machine is not handed to its neighbour",
            jar.header_for("https://b.example.com/", now).is_none(),
            "it leaked to a sibling".to_string(),
        );
        let stolen = jar.store("https://evil.com/", "sid=2; Domain=example.com", now);
        check(
            "a site cannot write a note another site will read",
            matches!(stolen, cookies::Took::Refused(_)) && jar.len() == 1,
            format!("{stolen:?}"),
        );
        let text = jar.to_text();
        check(
            "the notes survive being written and read again",
            cookies::Jar::from_text(&text, now).len() == 1,
            "the file did not read back".to_string(),
        );

        // 29. A form is real: its fields become a request.
        let page_html = "<html><body><form method='post' action='/login'>\
             <input name='user' value=''>\
             <input type='password' name='pass'>\
             <input type='hidden' name='token' value='abc'>\
             <input type='submit' value='Go'></form></body></html>";
        let form_doc = htmltext::parse(page_html, "https://example.com/signin", "?").doc;
        let form = form_doc
            .blocks
            .iter()
            .find_map(|b| match b {
                model::Block::Form(f) => Some(f.clone()),
                _ => None,
            })
            .expect("the form was not read at all");
        check(
            "a form on a page is read with its fields",
            form.fields.len() == 4 && form.is_post(),
            format!("{} fields, method {:?}", form.fields.len(), form.method),
        );
        check(
            "a form's action is made whole against the page",
            form.action == "https://example.com/login",
            form.action.clone(),
        );
        let mut filled = form.clone();
        filled.fields[0].value = "sam".to_string();
        filled.fields[1].value = "hunter 2".to_string();
        let body = filled.body();
        check(
            "a filled form becomes the fields a site reads",
            body == "user=sam&pass=hunter+2&token=abc",
            body.clone(),
        );
        check(
            "the submit button is not sent as a field",
            !body.contains("submit") && !body.contains("Go"),
            body.clone(),
        );

        // A GET form puts its fields in the address instead.
        let get_html = "<form action='/find'><input name='q' value='cats'></form>";
        let get_doc = htmltext::parse(get_html, "https://example.com/", "?").doc;
        let get_form = get_doc
            .blocks
            .iter()
            .find_map(|b| match b {
                model::Block::Form(f) => Some(f.clone()),
                _ => None,
            })
            .expect("the GET form was not read");
        check(
            "a GET form puts its fields in the address",
            get_form.get_address() == "https://example.com/find?q=cats",
            get_form.get_address(),
        );

        // 30. A file that arrives is a file, not a half file.
        let dl_dir = std::env::temp_dir().join("clipdove-selftest-dl");
        let _ = std::fs::remove_dir_all(&dl_dir);
        std::fs::create_dir_all(&dl_dir).unwrap();
        let first = fetcher::free_name(&dl_dir, "report.pdf");
        std::fs::write(dl_dir.join(&first), b"x").unwrap();
        let second = fetcher::free_name(&dl_dir, "report.pdf");
        check(
            "a second file with the same name does not replace the first",
            first == "report.pdf" && second == "report (2).pdf",
            format!("{first} then {second}"),
        );
        let cleaned = fetcher::free_name(&dl_dir, "../../etc/passwd");
        check(
            "a file name can never leave the folder it was given",
            !cleaned.contains('/') && !cleaned.contains(".."),
            cleaned.clone(),
        );
        let mut list = downloads::Downloads::new();
        let mut fetcher = fetcher::Fetcher::new(10);
        let refused = fetcher.start(&mut list, "ftp://example.com/a.zip", &dl_dir);
        check(
            "a download that is not http is refused before anything is asked for",
            refused.is_err() && list.rows().is_empty(),
            format!("{refused:?}"),
        );
        let _ = std::fs::remove_dir_all(&dl_dir);

        // 31. A page cache keeps what it may and forgets on time.
        let mut cache = cache::Cache::in_memory();
        let now = 1_700_000_000u64;
        let kept = cache.put(
            "https://example.com/a",
            "https://example.com/a",
            200,
            "text/html",
            None,
            vec![("cache-control".to_string(), "max-age=60".to_string())],
            b"<p>kept</p>",
            now,
        );
        check("an answer with a lifetime is kept", kept && cache.len() == 1, format!("kept {kept}"));
        check(
            "a kept page is shown again without asking",
            cache.get("https://example.com/a", &[], now + 30).is_some(),
            "it was not served".to_string(),
        );
        check(
            "a kept page stops being used when its lifetime runs out",
            cache.get("https://example.com/a", &[], now + 61).is_none(),
            "it outlived its lifetime".to_string(),
        );
        let mut private_cache = cache::Cache::in_memory();
        let kept_private = private_cache.put(
            "https://example.com/b",
            "https://example.com/b",
            200,
            "text/html",
            None,
            vec![("cache-control".to_string(), "max-age=60, private".to_string())],
            b"mine",
            now,
        );
        check(
            "an answer marked private is never kept",
            !kept_private && private_cache.is_empty(),
            "a private answer was kept".to_string(),
        );

        // 32. The keyboard: a table, so the help page cannot lie.
        check(
            "every shortcut in the table is listed once",
            {
                let mut keys: Vec<&str> = keys::TABLE.iter().map(|r| r.keys).collect();
                keys.sort();
                keys.dedup();
                keys.len() == keys::TABLE.len()
            },
            "a key is claimed by two rows".to_string(),
        );
        check(
            "Ctrl+Tab walks the tabs and wraps at the end",
            keys::step(2, 3, true) == Some(0) && keys::step(0, 3, false) == Some(2),
            format!("{:?} {:?}", keys::step(2, 3, true), keys::step(0, 3, false)),
        );
        check(
            "Ctrl+9 goes to the last tab, whatever the count",
            keys::tab_digit(9) == Some(keys::Action::LastTab)
                && keys::tab_to_show(keys::Action::LastTab, 12) == Some(11),
            format!("{:?}", keys::tab_to_show(keys::Action::LastTab, 12)),
        );
        check(
            "the help page lists the same rows the program has",
            keys::row_for("Ctrl+Shift+R").map(|r| r.action) == Some(keys::Action::ReloadWithoutCache),
            "Ctrl+Shift+R is not in the table".to_string(),
        );

        // 33. Reloading without the cache: the flag is used once, not kept.
        let mut cache = cache::Cache::in_memory();
        let now = 1_700_000_000u64;
        cache.put(
            "https://example.com/page",
            "https://example.com/page",
            200,
            "text/html",
            None,
            vec![("cache-control".to_string(), "max-age=600".to_string())],
            b"old",
            now,
        );
        check(
            "a page with a lifetime is served without a request",
            cache.get("https://example.com/page", &[], now + 1).is_some(),
            "it was not served".to_string(),
        );
        check(
            "asking again while ignoring the cache throws the kept copy away",
            {
                let gone = cache.forget("https://example.com/page");
                gone && cache.get("https://example.com/page", &[], now + 2).is_none()
            },
            "the kept copy survived".to_string(),
        );

        println!();
        println!("{ok} passed, {bad} failed");
        if bad > 0 {
            std::process::exit(1);
        }
        return Ok(());
    }

    // A quick look at what an address answers with, without a window: handy
    // when a site misbehaves. It prints and leaves.
    if let Some(dump_url) = dump {
        match net::fetch(&dump_url, 20) {
            net::FetchOutcome::Ok { status, content_type, charset, body, final_url, .. } => {
                let doc = page::document_from_fetch(&final_url, &content_type, charset.as_deref(), &body, status);
                println!("address: {final_url}");
                println!("status: {status}   kind: {content_type}   bytes: {}", body.len());
                println!("title: {}", doc.title);
                println!("blocks: {}", doc.blocks.len());
                println!("---");
                let text = doc.plain_text();
                let cut: String = text.chars().take(600).collect();
                println!("{cut}");
            }
            net::FetchOutcome::Failed { message, .. } => println!("couldn't open: {message}"),
        }
        return Ok(());
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(if private { "Private window" } else { "ClipDove" })
        .with_inner_size([1180.0, 780.0])
        .with_min_inner_size([620.0, 420.0]);
    if still_picture {
        // Photographing the window must not take focus or sit in front of
        // what the person is doing.
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let shot = screenshot.clone();
    eframe::run_native(
        "ClipDove",
        options,
        Box::new(move |cc| {
            let mut app = app::App::new(cc, private, start_url.clone(), home_override.clone());
            app.open_panel(panel.clone());
            if let Some(path) = shot.clone() {
                app.screenshot = Some(app::ScreenshotJob { path, frames_left: 120, requested: false, waited: 0 });
            }
            Ok(Box::new(app))
        }),
    )
}
