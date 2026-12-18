// Ping Spoof: the play keep-alive answered after the delay, from a thread of its own.
fn mors_ping_spoof(
    keep_alive: &cfg::KeepAlive,
    writer: &Arc<Mutex<Option<QueuedWriter>>>,
) -> ::core::ops::ControlFlow<()> {
    let delay = ::mors::core::live::ping_delay();
    if delay == 0 {
        return ::core::ops::ControlFlow::Continue(());
    }
    let id = keep_alive.id;
    let writer = Arc::clone(writer);
    let spawned = std::thread::Builder::new().name("mors-ping-spoof".into()).spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(delay));
        if let Some(w) = writer.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = w.send(&play::Serverbound::KeepAlive(cfg::KeepAlive { id }).encode());
        }
    });
    if spawned.is_ok() { ::core::ops::ControlFlow::Break(()) } else { ::core::ops::ControlFlow::Continue(()) }
}
