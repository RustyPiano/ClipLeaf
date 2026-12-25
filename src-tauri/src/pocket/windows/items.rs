use super::{
    data::{self, Incoming, Text},
    files::{Picture, TrackedFile},
};
use crate::pocket::view::{PocketEntry, PocketKind};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};
use uuid::Uuid;

const COPY_DAYS: u64 = 7;

#[derive(Clone)]
pub struct Cache {
    root: PathBuf,
}

impl Cache {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn pocket(&self) -> PathBuf {
        self.root.join("pocket")
    }

    pub fn contains(&self, path: &Path) -> bool {
        inside(path, &self.root)
    }

    pub fn folder(&self, group: &str) -> Result<PathBuf, String> {
        let folder = self.pocket().join(group).join(Uuid::new_v4().to_string());
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        Ok(folder)
    }

    pub fn clear_items(&self) {
        let items = self.pocket().join("items");
        if items.exists() {
            if let Err(error) = fs::remove_dir_all(items) {
                log::warn!("Pocket items cleanup: {error}");
            }
        }
    }

    pub fn clear_copies(&self) -> std::io::Result<()> {
        let copied = self.pocket().join("copied");
        if !copied.exists() {
            return Ok(());
        }
        let limit = Duration::from_secs(COPY_DAYS * 24 * 60 * 60);
        for entry in fs::read_dir(copied)? {
            let entry = entry?;
            let age = SystemTime::now().duration_since(entry.metadata()?.modified()?);
            if age.is_ok_and(|age| age > limit) {
                fs::remove_dir_all(entry.path())?;
            }
        }
        Ok(())
    }
}

pub fn inside(path: &Path, folder: &Path) -> bool {
    if path.starts_with(folder) {
        return true;
    }
    match (fs::canonicalize(path), fs::canonicalize(folder)) {
        (Ok(path), Ok(folder)) => path.starts_with(folder),
        _ => false,
    }
}

#[derive(Clone)]
pub enum Content {
    File(TrackedFile),
    Text(Text),
}

#[derive(Clone)]
pub struct Item {
    pub id: String,
    pub content: Content,
    pub received: bool,
    pub photo: bool,
    pub folder: bool,
    pub picture: Option<Arc<Picture>>,
}

impl Item {
    pub fn new(incoming: Incoming) -> Self {
        let received = matches!(incoming, Incoming::Received(_));
        let content = match incoming {
            Incoming::File(path) | Incoming::Received(path) => {
                Content::File(TrackedFile::new(path))
            }
            Incoming::Text(text) => Content::Text(text),
        };
        let folder = matches!(&content, Content::File(file) if file.original().is_dir());
        Self {
            id: Uuid::new_v4().to_string(),
            content,
            received,
            photo: false,
            folder,
            picture: None,
        }
    }

    pub fn is_available(&self) -> bool {
        match &self.content {
            Content::File(file) => file.current().is_some(),
            Content::Text(_) => true,
        }
    }

    pub fn is_same(&self, other: &Self) -> bool {
        match (&self.content, &other.content) {
            (Content::File(a), Content::File(b)) => a.original() == b.original(),
            _ => false,
        }
    }

    pub fn entry(&self) -> PocketEntry {
        let (kind, name, text) = match &self.content {
            Content::File(file) => {
                let path = file.original();
                let name = path.file_name().unwrap_or(path.as_os_str());
                let kind = if self.folder {
                    PocketKind::Folder
                } else {
                    PocketKind::File
                };
                (kind, name.to_string_lossy().into_owned(), None)
            }
            Content::Text(text) => {
                let line = text.plain.trim();
                let preview: String = line.chars().take(400).collect();
                match &text.link {
                    Some(link) => {
                        let host = url::Url::parse(link)
                            .ok()
                            .and_then(|url| url.host_str().map(str::to_owned));
                        (
                            PocketKind::Link,
                            host.unwrap_or_else(|| link.clone()),
                            Some(link.clone()),
                        )
                    }
                    None => (
                        PocketKind::Text,
                        line.chars()
                            .take(60)
                            .map(|c| if c.is_control() { ' ' } else { c })
                            .collect(),
                        Some(preview),
                    ),
                }
            }
        };
        PocketEntry {
            id: self.id.clone(),
            kind,
            name,
            text,
            photo: self.photo,
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Output {
    Files(Vec<PathBuf>),
    Text(Text),
    Image(PathBuf),
}

fn is_image(path: &Path) -> bool {
    use image::ImageFormat::{Jpeg, Png, WebP};
    image::ImageReader::open(path)
        .and_then(image::ImageReader::with_guessed_format)
        .is_ok_and(|reader| matches!(reader.format(), Some(Jpeg | Png | WebP)))
}

fn text_name(english: bool, number: usize) -> String {
    let name = if english { "Text" } else { "文字" };
    if number == 1 {
        format!("{name}.txt")
    } else {
        format!("{name} {number}.txt")
    }
}

pub fn output(
    items: &[Item],
    cache: &Cache,
    copying: bool,
    english: bool,
) -> Result<Output, String> {
    if items.is_empty() {
        return Err("Pocket is empty".into());
    }
    let texts: Vec<&Text> = items
        .iter()
        .filter_map(|item| match &item.content {
            Content::Text(text) => Some(text),
            Content::File(_) => None,
        })
        .collect();
    if let ([text], [_]) = (texts.as_slice(), items) {
        return Ok(Output::Text((*text).clone()));
    }
    if texts.len() == items.len() {
        let lines: Vec<&str> = texts.iter().map(|text| text.plain.as_str()).collect();
        return Ok(Output::Text(Text {
            plain: lines.join("\r\n"),
            ..Text::default()
        }));
    }
    let group = if copying { "copied" } else { "items" };
    let mut text_folder = None;
    let mut written = 0;
    let mut paths = Vec::new();
    for item in items {
        match &item.content {
            Content::File(file) => {
                let path = file.current().ok_or("File or folder no longer exists")?;
                if copying && items.len() == 1 && item.received && is_image(&path) {
                    return Ok(Output::Image(path));
                }
                if copying && cache.contains(&path) {
                    paths.push(data::clone_into(&path, &cache.folder(group)?)?);
                } else {
                    paths.push(path);
                }
            }
            Content::Text(text) => {
                let folder = match &text_folder {
                    Some(folder) => folder,
                    None => text_folder.insert(cache.folder(group)?),
                };
                written += 1;
                let path = folder.join(text_name(english, written));
                fs::write(&path, &text.plain).map_err(|e| e.to_string())?;
                paths.push(path);
            }
        }
    }
    Ok(Output::Files(paths))
}

pub fn for_phone(items: &[Item]) -> Result<(Vec<String>, Vec<String>), String> {
    let mut paths = Vec::new();
    let mut texts = Vec::new();
    for item in items {
        match &item.content {
            Content::File(file) => {
                let path = file.current().ok_or("File or folder no longer exists")?;
                paths.push(path.to_str().ok_or("Invalid file path")?.to_owned());
            }
            Content::Text(text) => texts.push(text.plain.clone()),
        }
    }
    Ok((paths, texts))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> Item {
        Item::new(Incoming::Text(Text {
            plain: value.into(),
            html: Some(b"html".to_vec()),
            ..Text::default()
        }))
    }

    #[test]
    fn texts_join_and_mixed_items_become_files() {
        let folder = tempfile::tempdir().unwrap();
        let cache = Cache::new(folder.path().join("cache"));
        let original = folder.path().join("note.md");
        fs::write(&original, "note").unwrap();

        let Output::Text(single) = output(&[text("a")], &cache, true, true).unwrap() else {
            panic!("one text keeps its formats");
        };
        assert_eq!(single.html.as_deref(), Some(b"html".as_slice()));
        assert_eq!(
            output(&[text("a"), text("b")], &cache, true, true).unwrap(),
            Output::Text(Text {
                plain: "a\r\nb".into(),
                ..Text::default()
            })
        );

        let file = Item::new(Incoming::File(original.clone()));
        let Output::Files(paths) =
            output(&[text("一"), file.clone(), text("二")], &cache, true, false).unwrap()
        else {
            panic!("mixed items are files");
        };
        assert_eq!(paths[0].file_name().unwrap(), "文字.txt");
        assert_eq!(paths[1], original);
        assert_eq!(paths[2].file_name().unwrap(), "文字 2.txt");
        assert_eq!(fs::read_to_string(&paths[2]).unwrap(), "二");

        let (files, texts) = for_phone(&[file, text("一")]).unwrap();
        assert_eq!(files, [original.to_str().unwrap()]);
        assert_eq!(texts, ["一"]);
    }

    #[test]
    fn copies_outlive_the_pocket_and_received_pictures_stay_pictures() {
        let folder = tempfile::tempdir().unwrap();
        let cache = Cache::new(folder.path().into());
        let photo = cache.folder("items").unwrap().join("photo.png");
        image::RgbaImage::new(2, 2).save(&photo).unwrap();
        let received = Item::new(Incoming::Received(photo.clone()));
        assert_eq!(
            output(std::slice::from_ref(&received), &cache, true, true).unwrap(),
            Output::Image(photo.clone())
        );
        assert_eq!(
            output(std::slice::from_ref(&received), &cache, false, true).unwrap(),
            Output::Files(vec![photo.clone()])
        );
        let Output::Files(paths) = output(&[received, text("a")], &cache, true, true).unwrap()
        else {
            panic!("mixed items are files");
        };
        cache.clear_items();
        assert!(!photo.exists());
        assert!(paths.iter().all(|path| path.exists()));
        cache.clear_copies().unwrap();
        assert!(paths.iter().all(|path| path.exists()));
    }
}
