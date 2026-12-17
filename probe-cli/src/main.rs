mod net;
#[cfg(windows)]
mod ocr;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["serve", key, clients] => {
            net::serve(
                key,
                clients.parse()?,
                std::sync::Arc::new(|line| println!("{line}")),
            )
            .await
        }
        ["connect", key] => net::connect(key, &|line| println!("{line}")).await,
        #[cfg(windows)]
        ["ocr", image] => ocr::run(image),
        _ => anyhow::bail!("usage: serve <key> <clients> | connect <key> | ocr <image>"),
    }
}
