//! Chat Log, the game side: logs chat to `.txt` and/or `.jsonl`, extracts auction deals into
//! CSV-injection-safe `auction.csv`, routes custom `rules.txt` filters, and forwards lines to an
//! optional Discord webhook. Added as `crate::game::mors_chatlog`.

use super::Game;
use ::mors::core::modules::chat_log as cl;
use ::mors::core::runtime;
use horizon_client::text::Text;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::{Duration, SystemTime};

const RULES_FILE: &str = "rules.txt";
const RULES_TEMPLATE: &str = "\
# Route matching chat messages to <name>.txt inside the log folder.
# Syntax: <file_name> = <pattern>   (* matches anything; without *, substring match)
# mail = From your mail:*
# diamonds = diamond
";

struct RulesCache {
    mtime: Option<SystemTime>,
    rules: Vec<cl::Rule>,
}

static RULES_CACHE: OnceLock<Mutex<RulesCache>> = OnceLock::new();
static WEBHOOK_TX: OnceLock<mpsc::Sender<(String, String)>> = OnceLock::new();

fn rules_cache() -> &'static Mutex<RulesCache> {
    RULES_CACHE.get_or_init(|| Mutex::new(RulesCache { mtime: None, rules: Vec::new() }))
}

fn webhook_sender() -> &'static mpsc::Sender<(String, String)> {
    WEBHOOK_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<(String, String)>();
        std::thread::spawn(move || {
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(10))
                .timeout(Duration::from_secs(15))
                .redirects(0)
                .build();
            while let Ok((url, content)) = rx.recv() {
                if !is_discord_webhook(&url) {
                    continue;
                }
                let body = serde_json::json!({
                    "content": content,
                    "allowed_mentions": { "parse": [] },
                    "flags": 4,
                });
                let _ = agent.post(&url).set("Content-Type", "application/json").send_string(&body.to_string());
            }
        });
        tx
    })
}

fn is_discord_webhook(url: &str) -> bool {
    url.starts_with("https://discord.com/api/webhooks/")
        || url.starts_with("https://discordapp.com/api/webhooks/")
        || url.starts_with("https://ptb.discord.com/api/webhooks/")
        || url.starts_with("https://canary.discord.com/api/webhooks/")
}

fn strip_legacy(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '§' {
            let _ = chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

fn log_root(game: &Game<'_>) -> PathBuf {
    game.native_data_dir(::mors::ID).join("chatlog")
}

fn append_line(path: &Path, text: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(text.as_bytes());
    }
}

fn load_rules(root: &Path, force: bool) -> Vec<cl::Rule> {
    let path = root.join(RULES_FILE);
    if !path.exists() {
        append_line(&path, RULES_TEMPLATE);
    }
    let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    let mut cache = rules_cache().lock().unwrap_or_else(|e| e.into_inner());
    if force || cache.mtime != mtime {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        cache.rules = cl::read_rules(&content);
        cache.mtime = mtime;
    }
    cache.rules.clone()
}

pub(in crate::game) fn received(game: &Game<'_>, system: bool, overlay: bool, line: &Text) {
    let (on, fmt, per_server, log_sys, log_overlay, auction_csv, rules_on, webhook) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(cl::ID),
            r.choice(cl::ID, "format").to_owned(),
            r.bool(cl::ID, "per_server"),
            r.bool(cl::ID, "system"),
            r.bool(cl::ID, "overlay"),
            r.bool(cl::ID, "auction_csv"),
            r.bool(cl::ID, "rules_file"),
            r.text(cl::ID, "webhook").trim().to_owned(),
        )
    });
    if !on || (overlay && !log_overlay) || (system && !log_sys) {
        return;
    }

    let plain = strip_legacy(&line.plain());
    let plain_trim = plain.trim();
    if plain_trim.is_empty() {
        return;
    }

    let now = chrono::Local::now();
    let date = now.format("%Y-%m-%d").to_string();
    let time = now.format("%H:%M:%S").to_string();
    let server = game.last_server.address().map(cl::sanitize_server).unwrap_or_else(|| "singleplayer".into());

    let root = log_root(game);
    let dir = if per_server { root.join(&server) } else { root.clone() };

    if matches!(fmt.as_str(), "txt" | "both") {
        let line_out = format!("[{time}] {plain_trim}\n");
        append_line(&dir.join(format!("{date}.txt")), &line_out);
    }
    if matches!(fmt.as_str(), "jsonl" | "both") {
        let json = format!(
            "{{\"date\":{},\"time\":{},\"server\":{},\"system\":{system},\"text\":{}}}\n",
            cl::json_escape(&date),
            cl::json_escape(&time),
            cl::json_escape(&server),
            cl::json_escape(plain_trim),
        );
        append_line(&dir.join(format!("{date}.jsonl")), &json);
    }

    let mut did_auction = false;
    if auction_csv && let Some(deal) = cl::Deal::read(plain_trim) {
        let csv_path = dir.join("auction.csv");
        let need_header = !csv_path.exists() || std::fs::metadata(&csv_path).is_ok_and(|m| m.len() == 0);
        if need_header {
            append_line(&csv_path, cl::Deal::HEADER);
        }
        append_line(&csv_path, &deal.row(&date, &time, plain_trim));
        did_auction = true;
    }

    if rules_on {
        for rule in load_rules(&root, false) {
            if cl::like(plain_trim, &rule.pattern) {
                append_line(&dir.join(format!("{}.txt", rule.name)), &format!("[{date} {time}] {plain_trim}\n"));
            }
        }
    }

    let mut sent_hook = false;
    if !webhook.is_empty() && is_discord_webhook(&webhook) {
        let msg = format!("[{server} {time}] {plain_trim}");
        if webhook_sender().send((webhook, msg)).is_ok() {
            sent_hook = true;
        }
    }

    runtime::with(|rt| {
        rt.modules.chat_log.logged_count += 1;
        if did_auction {
            rt.modules.chat_log.auction_count += 1;
        }
        if sent_hook {
            rt.modules.chat_log.webhook_sent += 1;
        }
    });
}

pub(in crate::game) fn command(game: &mut Game<'_>, args: &[&str]) -> Vec<String> {
    let sub = args.first().map(|s| s.to_ascii_lowercase());
    let root = log_root(game);
    match sub.as_deref() {
        Some("test") => {
            let url = runtime::with(|rt| rt.registry.text(cl::ID, "webhook").trim().to_owned());
            if url.is_empty() {
                return vec![
                    ::mors::core::lang::tr("Chat Log webhook is empty. Set it in ClickGUI first.").into_owned(),
                ];
            }
            if !is_discord_webhook(&url) {
                return vec![
                    ::mors::core::lang::tr("Chat Log only posts to https://discord.com/api/webhooks/... URLs.")
                        .into_owned(),
                ];
            }
            let _ = webhook_sender().send((url, "Mors: chat log test.".into()));
            vec![::mors::core::lang::tr("Queued test message 'Mors: chat log test.' to Discord webhook.").into_owned()]
        }
        Some("reload") => {
            let count = load_rules(&root, true).len();
            vec![::mors::core::lang::trf(
                "Reloaded {rules} from {path}",
                &[
                    ("rules", &::mors::core::lang::trn(count, "{n} rule", "{n} rules")),
                    ("path", &root.join(RULES_FILE).display().to_string()),
                ],
            )]
        }
        Some("status") | None => runtime::with(|rt| {
            let s = &rt.modules.chat_log;
            let on = rt.registry.is_on(cl::ID);
            vec![
                [
                    ::mors::core::lang::trf(
                        "Chat Log: {state}",
                        &[("state", &::mors::core::lang::tr(if on { "ON" } else { "OFF" }))],
                    ),
                    ::mors::core::lang::trf("fmt={fmt}", &[("fmt", rt.registry.choice(cl::ID, "format"))]),
                    ::mors::core::lang::trf("logged={n}", &[("n", &s.logged_count.to_string())]),
                    ::mors::core::lang::trf("auction={n}", &[("n", &s.auction_count.to_string())]),
                    ::mors::core::lang::trf("webhooks={n}", &[("n", &s.webhook_sent.to_string())]),
                    ::mors::core::lang::trf("dir={dir}", &[("dir", &root.display().to_string())]),
                ]
                .join(" | "),
            ]
        }),
        _ => vec![::mors::core::lang::trf("Use {usage}", &[("usage", ".chatlog [status|test|reload]")])],
    }
}
