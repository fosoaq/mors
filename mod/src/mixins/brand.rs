// Server Spoof: the brand told to the server on joining.
fn mors_brand() -> ::core::ops::ControlFlow<Vec<u8>> {
    match ::mors::core::live::brand() {
        Some(brand) => {
            let mut w = horizon_protocol::buf::Writer::new();
            w.string(&brand);
            ::core::ops::ControlFlow::Break(w.data)
        }
        None => ::core::ops::ControlFlow::Continue(()),
    }
}
