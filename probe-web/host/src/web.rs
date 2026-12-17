use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result};
use http_body_util::Full;
use hyper::body::{Bytes, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use qrcode::{render::unicode::Dense1x2, QrCode};
use tokio::net::TcpListener;
use url::{form_urlencoded, Url};

type Assets = HashMap<&'static str, (&'static str, Bytes)>;

pub fn load_assets() -> Result<Assets> {
    let binary = std::env::current_exe()?;
    let root = binary.parent().context("无法定位程序目录")?.join("www");
    let mut assets = Assets::new();
    for (path, mime) in [
        ("/index.html", "text/html; charset=utf-8"),
        ("/direct.js", "text/javascript; charset=utf-8"),
        ("/transfer.js", "text/javascript; charset=utf-8"),
        ("/app.js", "text/javascript; charset=utf-8"),
        ("/pkg/page.js", "text/javascript; charset=utf-8"),
        ("/pkg/page_bg.wasm", "application/wasm"),
    ] {
        let file = root.join(&path[1..]);
        let bytes = std::fs::read(&file).with_context(|| file.display().to_string())?;
        assets.insert(path, (mime, Bytes::from(bytes)));
    }
    Ok(assets)
}

fn respond(
    request: Request<Incoming>,
    assets: &Assets,
) -> hyper::http::Result<Response<Full<Bytes>>> {
    let path = match request.uri().path() {
        "/" => "/index.html",
        path => path,
    };
    let response = Response::builder().header("Cache-Control", "no-store");
    if request.method() != Method::GET && request.method() != Method::HEAD {
        return response
            .status(StatusCode::METHOD_NOT_ALLOWED)
            .body(Full::default());
    }
    match assets.get(path) {
        Some((mime, content)) => response
            .header("Content-Type", *mime)
            .header("Content-Length", content.len())
            .body(Full::new(content.clone())),
        None => response.status(StatusCode::NOT_FOUND).body(Full::default()),
    }
}

pub async fn serve(listener: TcpListener, assets: Assets) -> Result<()> {
    let assets = Arc::new(assets);
    loop {
        let (socket, _) = listener.accept().await?;
        let assets = assets.clone();
        tokio::spawn(async move {
            let service = service_fn(move |request| std::future::ready(respond(request, &assets)));
            if let Err(error) = http1::Builder::new()
                .serve_connection(TokioIo::new(socket), service)
                .await
            {
                eprintln!("HTTP 请求失败：{error}");
            }
        });
    }
}

pub fn print_invite(
    port: u16,
    base_url: Option<Url>,
    id: iroh::EndpointId,
    relay: &iroh::RelayUrl,
    token: &str,
) -> Result<()> {
    let mut interfaces = netdev::get_interfaces();
    interfaces.retain(|network| network.is_up() && !network.is_loopback());
    interfaces.sort_by_key(|network| (network.is_tun(), !network.default, !network.is_physical()));
    let mut addresses = Vec::new();
    for network in interfaces {
        for ip in network.ipv4_addrs() {
            let address = Url::parse(&format!("http://{ip}:{port}/"))?;
            println!("{}  {address}", network.name);
            addresses.push(address);
        }
    }
    let mut url = base_url
        .or_else(|| addresses.into_iter().next())
        .context("没有可用的局域网 IPv4 地址，请指定 --base-url")?;
    let mut browser_relay = Url::from(relay.clone());
    if let Some(domain) = relay.domain().and_then(|name| name.strip_suffix('.')) {
        browser_relay.set_host(Some(domain))?;
    }
    let fragment = form_urlencoded::Serializer::new(String::new())
        .append_pair("id", &id.to_string())
        .append_pair("relay", browser_relay.as_str())
        .append_pair("token", token)
        .finish();
    url.set_fragment(Some(&fragment));
    let qr = QrCode::new(url.as_str())?.render::<Dense1x2>().build();
    println!("扫码地址 {url}");
    println!(
        "\x1b[30;107m{}\x1b[0m",
        qr.replace('\n', "\x1b[0m\n\x1b[30;107m")
    );
    Ok(())
}
