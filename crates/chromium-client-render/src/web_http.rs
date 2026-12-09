//! HTTP GET for the browser build. The desktop HTTP client (ureq) reads the system clock
//! and opens sockets, neither of which a browser's WebAssembly threads have: calling it
//! there panics the thread. In the browser a GET goes to the page instead
//! (`chromiumHttpGet` in web/play.js and web/worker-common.js), which fetches it through
//! the local server's `/__fetch` (no CORS limits) or, hosted, straight from the web.
#[cfg(target_family = "wasm")]
pub fn get(url: &str, headers: &[(&str, String)], max: usize) -> Result<Vec<u8>, String> {
    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = globalThis, js_name = chromiumHttpGet, catch)]
        fn http_get(url: &str, headers: &str) -> Result<js_sys::Uint8Array, wasm_bindgen::JsValue>;
    }
    let headers = headers
        .iter()
        .map(|(name, value)| format!("{name}: {value}"))
        .collect::<Vec<_>>()
        .join("\n");
    let body = http_get(url, &headers).map_err(|e| {
        e.as_string()
            .or_else(|| js_sys::Reflect::get(&e, &"message".into()).ok().and_then(|m| m.as_string()))
            .unwrap_or_else(|| format!("could not download {url}"))
    })?;
    if body.length() as usize > max {
        return Err(format!("{url} is larger than {max} bytes"));
    }
    Ok(body.to_vec())
}

/// Natively the desktop HTTP client answers; this is for the browser build.
#[cfg(not(target_family = "wasm"))]
pub fn get(url: &str, headers: &[(&str, String)], max: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut call = ureq::AgentBuilder::new()
        .timeout(web_time::Duration::from_secs(15))
        .build()
        .get(url);
    for (name, value) in headers {
        call = call.set(name, value);
    }
    let mut body = Vec::new();
    call.call()
        .map_err(|e| e.to_string())?
        .into_reader()
        .take(max as u64 + 1)
        .read_to_end(&mut body)
        .map_err(|e| e.to_string())?;
    if body.len() > max {
        return Err(format!("{url} is larger than {max} bytes"));
    }
    Ok(body)
}
