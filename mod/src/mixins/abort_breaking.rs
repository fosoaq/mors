// Abort Breaking: the client never stops a dig, so letting go sends no abort and keeps the progress.
fn mors_abort_breaking(game: &mut Game<'_>) -> ::core::ops::ControlFlow<bool> {
    let _ = game;
    if ::mors::abort_breaking() {
        return ::core::ops::ControlFlow::Break(false);
    }
    ::core::ops::ControlFlow::Continue(())
}
