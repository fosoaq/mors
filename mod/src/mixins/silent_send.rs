// Silent Sneak: injects server sneak bit into outgoing PlayerInput packet flags.
fn mors_silent_send(input: u8) -> u8 {
    crate::game::remote::mors_stealth::outgoing(input)
}
