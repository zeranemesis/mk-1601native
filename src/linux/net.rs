//! The network, by libcurl, which nearly every Linux has: the same questions as with WinHTTP.
use super::{library, symbol, Ptr};
use std::{ffi::{c_int, c_long, c_void, CString}, ptr::null, sync::OnceLock};

struct Curl { new: unsafe extern "C" fn() -> Ptr, set: unsafe extern "C" fn(Ptr, c_int, ...) -> c_int, run: unsafe extern "C" fn(Ptr) -> c_int, know: unsafe extern "C" fn(Ptr, c_int, ...) -> c_int, end: unsafe extern "C" fn(Ptr), list: unsafe extern "C" fn(Ptr, *const i8) -> Ptr, free: unsafe extern "C" fn(Ptr) }
fn curl() -> Option<&'static Curl> {
    static CURL: OnceLock<Option<Curl>> = OnceLock::new();
    CURL.get_or_init(|| unsafe {
        let l = library(&[c"libcurl.so.4", c"libcurl-gnutls.so.4", c"libcurl.so"]);
        if l.is_null() { eprintln!("libcurl est absent : pas de reseau. / libcurl is missing: no network."); return None; }
        macro_rules! find { ($n:literal) => {{ let f = symbol(l, $n); if f.is_null() { return None; } std::mem::transmute(f) }} }
        let begin: unsafe extern "C" fn(c_long) -> c_int = find!(c"curl_global_init");
        if begin(3) != 0 { return None; }
        Some(Curl { new: find!(c"curl_easy_init"), set: find!(c"curl_easy_setopt"), run: find!(c"curl_easy_perform"), know: find!(c"curl_easy_getinfo"), end: find!(c"curl_easy_cleanup"), list: find!(c"curl_slist_append"), free: find!(c"curl_slist_free_all") })
    }).as_ref()
}

/// Why there is no answer.
#[derive(Debug, PartialEq)]
pub enum Lost { Silent, Cut, TooLarge }
struct Got<'a> { all: Vec<u8>, most: usize, told: &'a dyn Fn(usize), large: bool }
unsafe extern "C" fn take(d: *const u8, one: usize, n: usize, to: *mut c_void) -> usize {
    let g = &mut *to.cast::<Got>();
    let n = one * n;
    if g.all.len() + n > g.most { g.large = true; return 0; }
    g.all.extend_from_slice(std::slice::from_raw_parts(d, n));
    (g.told)(g.all.len());
    n
}
/// What a server answers, always over TLS, of at most `most` bytes, and its code: posts `body`, or only reads. `told`: how much is there.
pub fn ask(agent: &str, host: &str, path: &str, body: Option<&str>, most: usize, told: &dyn Fn(usize)) -> Result<(u32, Vec<u8>), Lost> {
    let c = curl().ok_or(Lost::Silent)?;
    let text = |s: &str| CString::new(s).map_err(|_| Lost::Silent);
    let (agent, url) = (text(agent)?, text(&format!("https://{host}{path}"))?);
    let mut got = Got { all: vec![], most, told, large: false };
    unsafe {
        let h = (c.new)();
        if h.is_null() { return Err(Lost::Silent); }
        let number = |what: c_int, v: c_long| (c.set)(h, what, v);
        (c.set)(h, 10002, url.as_ptr());
        (c.set)(h, 10018, agent.as_ptr());
        // Only https, also where the server sends to; no signals, as threads are used.
        for (what, v) in [(181, 2), (182, 2), (52, 1), (68, 10), (99, 1), (78, 10), (19, 1), (20, 20)] { number(what, v); }
        // Other certificates than those of the system, asked for as for the program `curl`.
        let other = std::env::var("CURL_CA_BUNDLE").ok().and_then(|p| CString::new(p).ok());
        if let Some(p) = &other { (c.set)(h, 10065, p.as_ptr()); }
        let mut headers = null();
        if let Some(b) = body {
            headers = (c.list)(null(), c"Content-Type: application/x-www-form-urlencoded".as_ptr().cast());
            (c.set)(h, 10023, headers);
            number(47, 1);
            number(60, b.len() as c_long);
            (c.set)(h, 10015, b.as_ptr());
        }
        (c.set)(h, 20011, take as *const c_void);
        (c.set)(h, 10001, (&raw mut got).cast::<c_void>());
        let r = (c.run)(h);
        let mut code: c_long = 0;
        (c.know)(h, 0x20_0002, &raw mut code);
        (c.end)(h);
        if !headers.is_null() { (c.free)(headers); }
        match r { 0 => Ok((code as u32, got.all)), _ if got.large => Err(Lost::TooLarge), _ if got.all.is_empty() => Err(Lost::Silent), _ => Err(Lost::Cut) }
    }
}

/// Needs the Internet: the answer of a real server, a page that is not there, and a limit.
#[test]
#[ignore]
fn the_real_network() {
    let get = |path: &str, most: usize| ask("test", "raw.githubusercontent.com", path, None, most, &|_| {});
    let page = "/zeranemesis/nes-recomp/main/LICENSE";
    assert!(matches!(get(page, 1 << 20), Ok((200, d)) if d.windows(7).any(|w| w == b"GENERAL")));
    assert!(matches!(get("/zeranemesis/nes-recomp/main/absent", 1 << 20), Ok((404, _))));
    assert!(matches!(get(page, 1000), Err(Lost::TooLarge)));
}
