// Name Protect: a chat message's text as the chat is about to wrap it, the names replaced. The
// message kept stays as it came.
fn mors_name_protect(content: Text) -> Text {
    let Some(p) = ::mors::protected() else { return content };
    if !content.spans.iter().any(|s| p.iter().any(|(n, _)| s.text.contains(n.as_str()))) {
        return content;
    }
    let spans = content
        .into_spans()
        .into_iter()
        .map(|s| match ::mors::core::modules::name_protect::replace(&s.text, &p) {
            Some(n) => s.with_text(n),
            None => s,
        })
        .collect();
    Text::from_spans(spans)
}
