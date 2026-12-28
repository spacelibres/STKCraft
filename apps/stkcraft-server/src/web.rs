//! Explicitly selected, immutable web build. No static file server, pathname
//! resolution from requests, or credentials in the build.
use super::*;
use sha2::{Digest, Sha256};

pub struct Bundle {
    module: Arc<[u8]>,
    wasm: Arc<[u8]>,
    index: Arc<[u8]>,
    icon: Option<Arc<[u8]>>,
}

fn read(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let result = (|| {
        ensure!(path.symlink_metadata()?.is_file(), "expected a regular web asset");
        let mut data = Vec::new();
        std::fs::File::open(path)?.take(limit + 1).read_to_end(&mut data)?;
        ensure!(!data.is_empty() && data.len() as u64 <= limit, "web asset size rejected");
        Ok(data)
    })();
    function_result(
        "server::web::read",
        || json!({"input":{"limit":limit},"output":{"bytes":result.as_ref().ok().map(Vec::len)},"error":result.is_err()}),
    );
    result
}

impl Bundle {
    pub fn load(root: &Path) -> Result<Self> {
        let result = (|| {
            let script = read(&root.join("stkcraft.js"), 2 * 1024 * 1024)?;
            let wasm = read(&root.join("stkcraft_bg.wasm"), 16 * 1024 * 1024)?;
            ensure!(std::str::from_utf8(&script).is_ok() && wasm.starts_with(b"\0asm\x01\0\0\0"), "invalid WASM build");
            let master = root.join("icon-white.svg");
            let icon = if master.try_exists()? {
                let bytes = read(&master, 32768)?;
                // Only the approved, externally supplied monochrome master.
                ensure!(
                    format!("{:x}", Sha256::digest(&bytes)) == "91e2e044a633df1b388040d425345f1737776da53d6fde3c0bb8bb581886fa79",
                    "unknown brand asset"
                );
                Some(bytes.into())
            } else {
                None
            };
            let favicon = if icon.is_some() { r#"<link id="brand" rel="icon" href="/icon-white.svg">"# } else { "" };
            let index = format!(
                r#"<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">{favicon}<title>STKCraft · 任务工作区</title><script type="module" src="/stkcraft.js"></script></head><body><main id="app">STKCraft · 正在载入任务工作区。若载入失败，请检查浏览器的 WebAssembly 支持及客户端证书。</main></body></html>"#
            );
            Ok(Self { module: script.into(), wasm: wasm.into(), index: Arc::from(index.as_bytes()), icon })
        })();
        function_result(
            "server::web::Bundle::load",
            || json!({"input":{"configured":true},"output":{"loaded":result.is_ok()},"error":result.is_err()}),
        );
        result
    }
    pub fn get(&self, path: &str) -> Option<(&'static str, Arc<[u8]>)> {
        let response = match path {
            "/" => Some(("text/html; charset=utf-8", Arc::clone(&self.index))),
            "/stkcraft.js" => Some(("text/javascript; charset=utf-8", Arc::clone(&self.module))),
            "/stkcraft_bg.wasm" => Some(("application/wasm", Arc::clone(&self.wasm))),
            "/icon-white.svg" => self.icon.clone().map(|v| ("image/svg+xml", v)),
            _ => None,
        };
        function_result(
            "server::web::Bundle::get",
            || json!({"input":{"path_bytes":path.len()},"output":{"type":response.as_ref().map(|v|v.0)},"error":response.is_none()}),
        );
        response
    }
}
