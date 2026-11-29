// Liquid Interact: the crosshair's block ray meets fluids too.
fn mors_liquid_interact(fluids: bool) -> bool {
    use ::mors::core::modules::liquid_interact as li;
    fluids || ::mors::core::runtime::try_with(|rt| rt.registry.is_on(li::ID) && !rt.registry.panicked()) == Some(true)
}
