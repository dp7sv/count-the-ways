use crate::api;
use crate::solver::{Problem, Subtrees};
use crate::syllables;
use std::cell::RefCell;

thread_local! {
    static RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static SUBTREES: RefCell<Option<Subtrees>> = const { RefCell::new(None) };
}

fn set_result(text: String) {
    RESULT.with(|r| *r.borrow_mut() = text.into_bytes());
}

// Takes back a buffer handed out by alloc.
unsafe fn take_bytes(ptr: *mut u8, len: usize) -> Vec<u8> {
    unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) }.into_vec()
}

// Takes back a buffer handed out by alloc and reads it as text.
unsafe fn take(ptr: *mut u8, len: usize) -> String {
    String::from_utf8_lossy(&unsafe { take_bytes(ptr, len) }).into_owned()
}

// Hands the page a buffer to write an input string into.
#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

// Address of the text produced by the last call.
#[unsafe(no_mangle)]
pub extern "C" fn result_ptr() -> *const u8 {
    RESULT.with(|r| r.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn result_len() -> usize {
    RESULT.with(|r| r.borrow().len())
}

// Guesses the syllable layout of pasted verse; the result is the layout text.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syllables(ptr: *mut u8, len: usize, target: u32) {
    set_result(syllables::guess(&unsafe { take(ptr, len) }, target as usize));
}

// Finds and draws tilings of a layout; the result is JSON.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solve(ptr: *mut u8, len: usize, n: u32, seed: u32, whole: u32) {
    set_result(api::solve(&unsafe { take(ptr, len) }, n as u64, seed as u64, whole != 0));
}

// Draws one tiling in the chosen text style; the result is JSON.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn draw(ptr: *mut u8, len: usize, whole: u32, fit: u32, scale: f64, cell_w: f64, cell_h: f64) {
    set_result(api::draw(&unsafe { take(ptr, len) }, whole != 0, fit != 0, scale, cell_w, cell_h));
}

// Makes one tiling into an STL file; the result is the file, or with a return of -1 the error message.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stl(ptr: *mut u8, len: usize, whole: u32, fit: u32, scale: f64, cell_w: f64, cell_h: f64) -> i32 {
    match api::stl(&unsafe { take(ptr, len) }, whole != 0, fit != 0, scale, cell_w, cell_h) {
        Ok(file) => {
            RESULT.with(|r| *r.borrow_mut() = file);
            0
        }
        Err(e) => {
            set_result(e);
            -1
        }
    }
}

// Loads a font file to take letter outlines from, or unloads it when given no bytes; the result is JSON.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn font(ptr: *mut u8, len: usize) {
    set_result(api::set_font(unsafe { take_bytes(ptr, len) }));
}

// Lists the poems that come with the app; the result is JSON.
#[unsafe(no_mangle)]
pub extern "C" fn poems() {
    set_result(api::poems());
}

// Lists the stanzas of a layout; the result is JSON.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stanzas(ptr: *mut u8, len: usize) {
    set_result(api::labels(&unsafe { take(ptr, len) }));
}

// Prepares to count one stanza and returns its number of subtrees, or -1 with the error message as the result.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn open(ptr: *mut u8, len: usize, stanza: u32, memory_mb: u32) -> i32 {
    SUBTREES.with(|s| *s.borrow_mut() = None);
    let opened = api::stanzas(&unsafe { take(ptr, len) })
        .and_then(|s| s.get(stanza as usize).ok_or("no such stanza".to_string()).and_then(|st| Problem::for_stanza(st, None)))
        .and_then(|p| Subtrees::new(p, memory_mb as usize));
    match opened {
        Ok(subtrees) => {
            let n = subtrees.len() as i32;
            SUBTREES.with(|s| *s.borrow_mut() = Some(subtrees));
            n
        }
        Err(e) => {
            set_result(e);
            -1
        }
    }
}

// Counts the tilings in subtrees from..to of the stanza prepared by open.
#[unsafe(no_mangle)]
pub extern "C" fn count_range(from: u32, to: u32) -> f64 {
    SUBTREES.with(|s| s.borrow().as_ref().map_or(0, |t| (from..to).map(|i| t.count(i as usize)).sum::<u64>())) as f64
}
