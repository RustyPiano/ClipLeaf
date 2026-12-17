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
        ["serve", key] => net::serve(key, std::sync::Arc::new(|line| println!("{line}"))).await,
        ["connect", key] => net::connect(key, &|line| println!("{line}")).await,
        #[cfg(windows)]
        ["ocr", image] => ocr::run(image),
        _ => {
            anyhow::bail!("用法：serve <连接码> 或 connect <连接码>，Windows 还支持 ocr <图片路径>")
        }
    }
}
