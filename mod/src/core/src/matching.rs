//! Finding a module or setting by what someone typed: the id or name, its start, its initials
//! (`ka` for Kill Aura), or its letters in order (`klaur`).

/// How well `query` names `name` (higher is better); None when it doesn't.
pub fn score(query: &str, name: &str) -> Option<u32> {
    let q = norm(query);
    if q.is_empty() {
        return None;
    }
    let n = norm(name);
    if n == q {
        return Some(100);
    }
    if initials(name) == q {
        return Some(90);
    }
    if n.starts_with(&q) {
        return Some(80);
    }
    if initials(name).starts_with(&q) && q.len() >= 2 {
        return Some(70);
    }
    if n.contains(&q) {
        return Some(60);
    }
    if in_order(&q, &n) && q.len() >= 3 {
        return Some(40);
    }
    None
}

/// The one best of `names` for `query`: Ok(index), or Err with the tied names when two are
/// equally good, or Err(empty) when none fits.
pub fn best<'a>(query: &str, names: impl IntoIterator<Item = (usize, &'a str, &'a str)>) -> Result<usize, Vec<String>> {
    let mut scored: Vec<(u32, usize, &str)> = names
        .into_iter()
        .filter_map(|(i, id, name)| {
            let s = score(query, id).max(score(query, name))?;
            Some((s, i, name))
        })
        .collect();
    scored.sort_by_key(|a| std::cmp::Reverse(a.0));
    match scored.as_slice() {
        [] => Err(Vec::new()),
        [(_, i, _)] => Ok(*i),
        [(a, i, _), (b, ..), ..] if a > b => Ok(*i),
        [(top, ..), ..] => Err(scored.iter().filter(|s| s.0 == *top).map(|s| s.2.to_string()).collect()),
    }
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// `Kill Aura` → `ka`, `kill_aura` → `ka`, `KillAura` → `ka`.
fn initials(s: &str) -> String {
    let mut out = String::new();
    let mut prev: Option<char> = None;
    for c in s.chars() {
        let start = match prev {
            None => true,
            Some(p) => !p.is_alphanumeric() || (c.is_uppercase() && p.is_lowercase()),
        };
        if start && c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        }
        prev = Some(c);
    }
    out
}

fn in_order(q: &str, n: &str) -> bool {
    let mut it = n.chars();
    q.chars().all(|c| it.any(|x| x == c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_initials_and_order_match() {
        assert_eq!(score("killaura", "Kill Aura"), Some(100));
        assert_eq!(score("ka", "Kill Aura"), Some(90));
        assert_eq!(score("ka", "kill_aura"), Some(90));
        assert_eq!(score("kill", "Kill Aura"), Some(80));
        assert_eq!(score("aura", "Kill Aura"), Some(60));
        assert_eq!(score("klaur", "Kill Aura"), Some(40));
        assert_eq!(score("zz", "Kill Aura"), None);
    }

    #[test]
    fn the_best_is_unique_or_the_ties_are_named() {
        let mods = [(0, "kill_aura", "Kill Aura"), (1, "anchor_aura", "Anchor Aura"), (2, "auto_totem", "Auto Totem")];
        assert_eq!(best("ka", mods), Ok(0));
        assert_eq!(best("at", mods), Ok(2));
        assert_eq!(best("aura", mods), Err(vec!["Kill Aura".into(), "Anchor Aura".into()]));
        assert_eq!(best("xyz", mods), Err(vec![]));
    }
}
