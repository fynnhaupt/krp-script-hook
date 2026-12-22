//! A script that crashes before the hook knows it: in the function that it exports.

use std::hint::black_box;

#[unsafe(no_mangle)]
extern "C" fn krp_script_hook_script() -> *const i32 {
    let nowhere: *const *const i32 = black_box(std::ptr::null());
    // SAFETY: not safe at all, which is the point.
    unsafe { nowhere.read_volatile() }
}
