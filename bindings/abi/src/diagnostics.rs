//! One bounded UTF-8 stream on the owner thread. No callbacks or foreign memory.
use std::{cell::RefCell, collections::VecDeque};
const LIMIT: usize = 32768;
#[derive(Default)]
struct Recorder {
    on: bool,
    frame: u64,
    bytes: VecDeque<u8>,
    dropped: u64,
}
thread_local! {static LOG:RefCell<Recorder>=RefCell::default();}
pub(crate) fn enabled() -> bool {
    LOG.with(|r| r.borrow().on)
}
pub(crate) fn emit(args: std::fmt::Arguments<'_>) {
    LOG.with(|cell| {
        let mut r = cell.borrow_mut();
        if !r.on {
            return;
        }
        let line = format!(
            "frame={} Graphics {}\n",
            r.frame,
            args.to_string().replace(['\r', '\n', '\0'], " ")
        );
        if r.bytes.len() + line.len() > LIMIT {
            r.dropped = r.dropped.saturating_add(1)
        } else {
            r.bytes.extend(line.bytes())
        }
    })
}
#[no_mangle]
pub extern "C" fn sg_diagnostics_v1(op: u32, value: u64) -> u64 {
    LOG.with(|cell| {
        let mut r = cell.borrow_mut();
        match op {
            0 => 1,
            1 => {
                r.on = value != 0;
                0
            }
            2 => {
                r.frame = value;
                0
            }
            3 => {
                let mut data = [0u8; 8];
                for byte in &mut data {
                    let Some(b) = r.bytes.pop_front() else { break };
                    *byte = b
                }
                u64::from_le_bytes(data)
            }
            4 => {
                r.bytes.clear();
                r.dropped = 0;
                0
            }
            5 => r.dropped,
            _ => u64::MAX,
        }
    })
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
