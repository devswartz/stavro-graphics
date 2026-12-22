//! Private development adapter. No host callbacks or shared producer state.
use stavro_diagnostics::Recorder;
thread_local! {static LOG:Recorder=Recorder::new("Graphics");}
pub(crate) fn enabled() -> bool {
    LOG.with(Recorder::enabled)
}
pub(crate) fn emit(args: std::fmt::Arguments<'_>) {
    LOG.with(|r| r.emit(args))
}
#[no_mangle]
pub extern "C" fn sg_diagnostics_v1(op: u32, value: u64) -> u64 {
    LOG.with(|r| r.control(op, value))
}
#[test]
fn stream_contract() {
    let f = sg_diagnostics_v1;
    assert_eq!(f(0, 0), 1);
    emit(format_args!("disabled"));
    assert_eq!(f(3, 0), 0);
    f(1, 1);
    f(2, 42);
    emit(format_args!("test"));
    f(1, 0);
    assert_eq!(f(3, 0).to_le_bytes(), *b"frame=42");
    f(4, 0);
    f(1, 1);
    for _ in 0..3000 {
        emit(format_args!("sample"))
    }
    assert!(f(5, 0) > 0);
    f(4, 0);
    assert_eq!(f(3, 0), 0);
    assert_eq!(f(5, 0), 0);
    f(1, 0);
}

// Browser timing belongs to the host. The bare Wasm target has no OS clock.
pub(crate) fn timer() -> Option<std::time::Instant> {
    #[cfg(target_arch = "wasm32")]
    return None;
    #[cfg(not(target_arch = "wasm32"))]
    enabled().then(std::time::Instant::now)
}
