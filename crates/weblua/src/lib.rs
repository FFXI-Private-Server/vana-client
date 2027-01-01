//! Lua 5.4 inside the browser build. mlua is built there with `module`, which only declares Lua's functions; this crate
//! links them (build.rs), with the parts of a C library that need Rust or the browser. An error in Lua (longjmp) is a
//! wasm exception: it passes the Rust frames of a callback without running anything in them, as it does natively.
#![cfg(target_arch = "wasm32")]

use std::ffi::{CStr, c_char, c_int};

/// Keeps this crate linked.
pub fn link() {}

#[unsafe(no_mangle)]
extern "C" fn weblua_now() -> f64 {
    js_sys::Date::now() / 1000.0
}

/// Local time minus UTC at `t`, in seconds.
#[unsafe(no_mangle)]
extern "C" fn weblua_offset(t: f64) -> c_int {
    let m = js_sys::Date::new(&(t * 1000.0).into()).get_timezone_offset();
    if m.is_finite() { (-m * 60.0) as c_int } else { 0 }
}

/// The digits of `v` (not negative) as printf's e / f / g / a; the length.
#[unsafe(no_mangle)]
unsafe extern "C" fn weblua_double(v: f64, conv: c_int, prec: c_int, alt: c_int, out: *mut c_char) -> c_int {
    let mut s = format_double(v, conv as u8, prec, alt != 0);
    s.truncate(500);
    unsafe { std::ptr::copy_nonoverlapping(s.as_ptr().cast(), out, s.len()) };
    s.len() as c_int
}

fn exponent(v: f64, prec: usize) -> (String, i32) {
    let s = format!("{v:.prec$e}");
    let (m, e) = s.split_once('e').unwrap();
    (m.to_string(), e.parse().unwrap())
}

fn format_double(v: f64, conv: u8, prec: c_int, alt: bool) -> String {
    let upper = conv.is_ascii_uppercase();
    let p = if prec < 0 { 6 } else { prec as usize };
    let sci = |m: &str, e: i32| format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs());
    let s = if v.is_nan() {
        "nan".into()
    } else if v.is_infinite() {
        "inf".into()
    } else {
        match conv.to_ascii_lowercase() {
            b'e' => {
                let (m, e) = exponent(v, p);
                sci(&m, e)
            }
            b'f' => format!("{v:.p$}"),
            b'a' => hex(v, prec),
            _ => {
                let p = p.max(1);
                let (m, e) = exponent(v, p - 1);
                let cut = |s: String| {
                    if alt || !s.contains('.') { s } else { s.trim_end_matches('0').trim_end_matches('.').to_string() }
                };
                if e < -4 || e >= p as i32 { sci(&cut(m), e) } else { cut(format!("{v:.*}", (p as i32 - 1 - e) as usize)) }
            }
        }
    };
    if upper { s.to_uppercase() } else { s }
}

/// %a, exact unless a precision is asked for (then cut, not rounded).
fn hex(v: f64, prec: c_int) -> String {
    let bits = v.to_bits();
    let (e, m) = ((bits >> 52) as i32 & 0x7ff, bits & ((1 << 52) - 1));
    let (lead, e) = if e == 0 { (0, if m == 0 { 0 } else { -1022 }) } else { (1, e - 1023) };
    let mut d = format!("{m:013x}");
    if prec < 0 { d.truncate(d.trim_end_matches('0').len()) } else { d.truncate(prec as usize) }
    format!("0x{lead}{}{d}p{e:+}", if d.is_empty() { "" } else { "." })
}

/// Decimal numbers and inf / nan (Lua reads its hexadecimal ones itself).
#[unsafe(no_mangle)]
unsafe extern "C" fn strtod(s: *const c_char, end: *mut *mut c_char) -> f64 {
    let b = unsafe { CStr::from_ptr(s) }.to_bytes();
    let mut i = b.iter().take_while(|c| c.is_ascii_whitespace() || **c == 11).count();
    let from = i;
    let digits = |i: &mut usize| {
        let a = *i;
        while b.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
        *i - a
    };
    if matches!(b.get(i), Some(b'+' | b'-')) {
        i += 1;
    }
    let mut n = digits(&mut i);
    if b.get(i) == Some(&b'.') {
        i += 1;
        n += digits(&mut i);
    }
    let v = if n == 0 {
        i = 0;
        0.0
    } else {
        if matches!(b.get(i), Some(b'e' | b'E')) {
            let mut k = i + 1;
            if matches!(b.get(k), Some(b'+' | b'-')) {
                k += 1;
            }
            if digits(&mut k) > 0 {
                i = k;
            }
        }
        std::str::from_utf8(&b[from..i]).ok().and_then(|t| t.parse().ok()).unwrap_or(0.0)
    };
    if !end.is_null() {
        unsafe { *end = s.add(i).cast_mut() };
    }
    v
}

#[unsafe(no_mangle)]
extern "C" fn ldexp(v: f64, e: c_int) -> f64 {
    // In steps, so that neither factor leaves the range.
    let (mut v, mut e) = (v, e.clamp(-2200, 2200));
    while e > 1000 {
        (v, e) = (v * 2f64.powi(1000), e - 1000);
    }
    while e < -1000 {
        (v, e) = (v * 2f64.powi(-1000), e + 1000);
    }
    v * 2f64.powi(e)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn frexp(v: f64, e: *mut c_int) -> f64 {
    if v == 0.0 || !v.is_finite() {
        unsafe { *e = 0 };
        return v;
    }
    let (w, k) = if v.abs() < f64::MIN_POSITIVE { (v * 2f64.powi(64), 64) } else { (v, 0) };
    let b = w.to_bits();
    unsafe { *e = ((b >> 52) as i32 & 0x7ff) - 1022 - k };
    f64::from_bits(b & !(0x7ff << 52) | 1022 << 52)
}
