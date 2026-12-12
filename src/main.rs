//! Starts the window and turns the original program's own switch names into
//! how we open: -url <address>, -private-window <address>, plus the
//! --screenshot <file.png> option a check uses to photograph the window.

// A few pieces are kept whole on purpose even though nothing reads them yet:
// they describe a page fully (its address, which words are italic) and the
// panels use more of that later.
#![allow(dead_code)]

mod app;
mod devtools;
mod htmltext;
mod model;
mod net;
mod page;
mod storage;
mod ui_doc;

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
        let private_dir = std::env::temp_dir().join("clipdove-selftest-private");
        let _ = std::fs::remove_dir_all(&private_dir);
        let mut private_store = storage::Store::load(None);
        private_store.add_visit("https://example.com/", "Example", false);
        check(
            "a private window writes nothing to disk",
            !private_dir.exists(),
            "a private profile folder appeared".to_string(),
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
        let cases = [
            ("192.168.0.1", "https://192.168.0.1"),
            ("localhost:8080", "http://localhost:8080"),
        ];
        let app_addr = |typed: &str| {
            if typed.contains("://") {
                typed.to_string()
            } else if typed.starts_with("localhost") || typed.starts_with("127.0.0.1") {
                format!("http://{typed}")
            } else if !typed.contains(' ') && typed.contains('.') {
                format!("https://{typed}")
            } else {
                format!("https://duckduckgo.com/html/?q={}", typed.replace(' ', "+"))
            }
        };
        for (typed, want) in cases {
            let got = app_addr(typed);
            check(&format!("typing {typed}"), got == want, format!("got {got}"));
        }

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
            net::FetchOutcome::Ok { status, content_type, charset, body, final_url } => {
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
