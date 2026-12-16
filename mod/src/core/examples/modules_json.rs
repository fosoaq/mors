//! Every module as JSON, for the launcher's Profiles page (`launcher/assets/modules.json`):
//! `cargo run --example modules_json > ../../../launcher/assets/modules.json`.

use mors_core::{modules, setting::Kind};

fn s(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn main() {
    let mut list = Vec::new();
    for m in modules::all() {
        let settings: Vec<String> = m
            .settings
            .iter()
            .filter(|st| !matches!(st.kind, Kind::Action(_)))
            .map(|st| {
                let (kind, unit) = match &st.kind {
                    Kind::Bool => ("bool", ""),
                    Kind::Int { unit, .. } => ("int", *unit),
                    Kind::Float { unit, .. } => ("float", *unit),
                    Kind::Choice(_) => ("choice", ""),
                    Kind::Multi(_) => ("multi", ""),
                    Kind::Color => ("color", ""),
                    Kind::Text { .. } => ("text", ""),
                    Kind::List => ("list", ""),
                    Kind::Action(_) => unreachable!(),
                };
                format!(
                    "{{\"id\":{},\"name\":{},\"help\":{},\"group\":{},\"kind\":{},\"unit\":{},\"default\":{}}}",
                    s(st.id),
                    s(st.name),
                    s(st.help),
                    s(st.group),
                    s(kind),
                    s(unit.trim()),
                    s(&st.show(&st.default))
                )
            })
            .collect();
        list.push(format!(
            "{{\"id\":{},\"name\":{},\"help\":{},\"category\":{},\"on\":{},\"bind\":{},\"hold\":{},\"hidden\":{},\"risky\":{},\"settings\":[{}]}}",
            s(m.id),
            s(m.name),
            s(m.help),
            s(m.category.name()),
            m.default_on,
            m.default_bind.and_then(mors_core::bind::key).map_or("null".into(), |k| s(&k)),
            m.default_hold,
            m.hidden,
            m.risky,
            settings.join(",")
        ));
    }
    println!("[\n{}\n]", list.join(",\n"));
}
