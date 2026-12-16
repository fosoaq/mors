// Better Tab: heads in the player list also where the server does not check accounts. The second value
// is what the game asks before drawing them.
fn mors_tab_heads(
    list: Option<(Vec<horizon_client::tab_list::TabPlayer>, bool, Vec<u128>)>,
) -> Option<(Vec<horizon_client::tab_list::TabPlayer>, bool, Vec<u128>)> {
    use ::mors::core::modules::better_tab as bt;
    let heads = ::mors::core::runtime::with(|rt| rt.registry.is_on(bt::ID) && rt.registry.bool(bt::ID, "heads"));
    list.map(|(players, online, upside_down)| (players, online || heads, upside_down))
}
