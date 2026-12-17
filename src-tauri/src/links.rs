use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use regex::Regex;
use serde::Deserialize;
use tauri::{AppHandle, Manager};
use url::Url;

use crate::AppState;

const RULES_URL: &str = "https://clipleaf.app/rules/tracking-rules-v1.json";
const BUNDLED_RULES: &str = include_str!("../../website/public/rules/tracking-rules-v1.json");
const CACHE_FILE: &str = "tracking-rules-v1.json";
const MAX_RULES_BYTES: usize = 1024 * 1024;

pub const MAX_SOURCE_URL_BYTES: usize = 8192;

pub fn is_web_url(value: &str) -> bool {
    !value.chars().any(|c| c.is_whitespace() || c.is_control())
        && value
            .split_once(':')
            .is_some_and(|(_, rest)| rest.starts_with("//"))
        && Url::parse(value)
            .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
}

pub fn is_source_url(value: &str) -> bool {
    value.len() <= MAX_SOURCE_URL_BYTES && is_web_url(value)
}

const GOOGLE_DOMAINS: [&str; 11] = [
    "google.com",
    "google.com.hk",
    "google.com.tw",
    "google.co.jp",
    "google.co.kr",
    "google.co.uk",
    "google.de",
    "google.fr",
    "google.ca",
    "google.com.au",
    "google.com.sg",
];

const REDIRECTS: &[(&str, &str, &[&str])] = &[
    ("youtube.com", "/redirect", &["q"]),
    ("l.facebook.com", "/l.php", &["u"]),
    ("lm.facebook.com", "/l.php", &["u"]),
    ("instagram.com", "/linkshim/", &["u"]),
    ("link.zhihu.com", "/", &["target"]),
    ("link.juejin.cn", "/", &["target"]),
    ("link.csdn.net", "/", &["target"]),
    ("gitee.com", "/link", &["target"]),
    ("sspai.com", "/link", &["target"]),
    ("gcores.com", "/link", &["target"]),
    ("afdian.net", "/link", &["target"]),
    ("links.jianshu.com", "/go", &["to"]),
    ("douban.com", "/link2/", &["url"]),
    ("weibo.cn", "/sinaurl", &["u", "toasturl"]),
    ("steamcommunity.com", "/linkfilter/", &["u"]),
    ("out.reddit.com", "/", &["url"]),
    ("click.redditmail.com", "/", &["url"]),
    ("linkedin.com", "/redir/redirect", &["url"]),
    ("linkedin.com", "/safety/go", &["url"]),
    ("vk.com", "/away.php", &["to"]),
    ("safelinks.protection.outlook.com", "/", &["url"]),
    ("mp.weixin.qq.com", "/mp/readtemplate", &["url"]),
];

static URL_START: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("(?i:https?://)").expect("the URL pattern is valid"));

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RulesFile {
    version: u32,
    global_params: Vec<String>,
    sites: Vec<SiteFile>,
    share_texts: Vec<ShareTextFile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShareTextFile {
    domains: Vec<String>,
    patterns: Vec<String>,
    examples: Vec<[String; 2]>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SiteFile {
    domains: Vec<String>,
    #[serde(default)]
    paths: Vec<String>,
    keep: Option<Vec<String>>,
    #[serde(default)]
    remove: Vec<String>,
    #[serde(default)]
    path_cut: Vec<String>,
    examples: Vec<[String; 2]>,
}

struct SiteRule {
    domains: Vec<String>,
    paths: Vec<String>,
    keep: Option<Vec<String>>,
    remove: Vec<String>,
    path_cut: Vec<String>,
}

struct ShareTextRule {
    domains: Vec<String>,
    patterns: Vec<Regex>,
}

pub struct LinkRules {
    pub version: u32,
    global_params: Vec<String>,
    sites: Vec<SiteRule>,
    share_texts: Vec<ShareTextRule>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Cleaned {
    pub text: String,
    pub removed: Vec<String>,
    pub sites: Vec<String>,
}

fn lowercase_all(values: Vec<String>) -> Vec<String> {
    values
        .into_iter()
        .map(|value| value.to_ascii_lowercase())
        .collect()
}

fn param_matches(patterns: &[String], key: &str) -> bool {
    patterns
        .iter()
        .any(|pattern| param_matches_rule(pattern, key))
}

fn param_matches_rule(pattern: &str, key: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => key.starts_with(prefix),
        None => key == pattern,
    }
}

pub fn domain_matches(host: &str, domain: &str) -> bool {
    let host = host.trim_end_matches('.');
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|rest| rest.ends_with('.'))
}

fn urls_in(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut cursor = 0;
    std::iter::from_fn(move || {
        let scheme = URL_START.find_at(text, cursor)?;
        let candidate = &text[scheme.end()..];
        let tail = url_tail(candidate);
        cursor = scheme.end() + tail.len();
        let link =
            text[scheme.start()..cursor].trim_end_matches(['.', ',', ';', ':', '!', '?', '}']);
        Some((scheme.start(), link))
    })
}

fn url_tail(candidate: &str) -> &str {
    let mut depth = [0usize; 2];
    let mut end = candidate.len();
    for (index, character) in candidate.char_indices() {
        if character.is_whitespace()
            || "<>\"'`，。！？；：、（）【】「」『』《》〈〉“”‘’".contains(character)
            || (character == ','
                && [b"http://".as_slice(), b"https://"].iter().any(|scheme| {
                    candidate.as_bytes()[index + 1..]
                        .get(..scheme.len())
                        .is_some_and(|head| head.eq_ignore_ascii_case(scheme))
                }))
        {
            end = index;
            break;
        }
        let (slot, opens) = match character {
            '(' => (0, true),
            ')' => (0, false),
            '[' => (1, true),
            ']' => (1, false),
            _ => continue,
        };
        if opens {
            depth[slot] += 1;
        } else if depth[slot] == 0 {
            end = index;
            break;
        } else {
            depth[slot] -= 1;
        }
    }
    &candidate[..end]
}

fn path_start(prefix: &str) -> Option<usize> {
    let authority = prefix.find("://")? + 3;
    prefix[authority..]
        .find('/')
        .map(|offset| authority + offset)
}

fn redirect_path_matches(path: &str, endpoint: &str) -> bool {
    endpoint == "/" || path.trim_end_matches('/') == endpoint.trim_end_matches('/')
}

fn redirect_target(url: &Url, host: &str) -> Option<String> {
    let google = GOOGLE_DOMAINS.map(|domain| (domain, "/url", ["q", "url"].as_slice()));
    let (_, _, params) = REDIRECTS
        .iter()
        .chain(google.iter())
        .find(|(domain, path, _)| {
            domain_matches(host, domain) && redirect_path_matches(url.path(), path)
        })?;
    let target = url
        .query_pairs()
        .find(|(key, _)| params.contains(&key.as_ref()))
        .map(|(_, value)| value.into_owned())?;
    let valid = (target.starts_with("http://") || target.starts_with("https://"))
        && !target.chars().any(char::is_whitespace)
        && Url::parse(&target).is_ok_and(|parsed| parsed.host_str().is_some());
    valid.then_some(target)
}

impl SiteRule {
    fn applies_to(&self, host: &str, path: &str) -> bool {
        self.domains
            .iter()
            .any(|domain| domain_matches(host, domain))
            && (self.paths.is_empty()
                || self.paths.iter().any(|route| {
                    path.trim_end_matches('/') == route
                        || (route.ends_with('/') && path.starts_with(route))
                }))
    }
}

impl ShareTextRule {
    fn mentioned_in(&self, hosts: &[String]) -> bool {
        hosts.iter().any(|host| {
            self.domains
                .iter()
                .any(|domain| domain_matches(host, domain))
        })
    }
}

impl LinkRules {
    pub fn bundled() -> Self {
        Self::parse(BUNDLED_RULES).expect("the bundled tracking rules are valid")
    }

    pub fn parse(json: &str) -> Result<Self, String> {
        let file: RulesFile =
            serde_json::from_str(json).map_err(|e| format!("Invalid tracking rules: {e}"))?;
        let mut examples = Vec::new();
        let mut share_examples = Vec::new();
        let mut sites = Vec::with_capacity(file.sites.len());
        for site in file.sites {
            if site.domains.is_empty() || site.examples.is_empty() {
                return Err("Every tracking rule needs domains and examples".into());
            }
            examples.extend(site.examples);
            sites.push(SiteRule {
                domains: lowercase_all(site.domains),
                paths: site.paths,
                keep: site.keep.map(lowercase_all),
                remove: lowercase_all(site.remove),
                path_cut: site.path_cut,
            });
        }
        let mut share_texts = Vec::with_capacity(file.share_texts.len());
        for share_text in file.share_texts {
            if share_text.domains.is_empty() || share_text.examples.is_empty() {
                return Err("Every share text rule needs domains and examples".into());
            }
            let patterns = share_text
                .patterns
                .iter()
                .map(|pattern| {
                    Regex::new(pattern)
                        .map_err(|e| format!("Invalid share text pattern {pattern}: {e}"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            share_examples.extend(share_text.examples);
            share_texts.push(ShareTextRule {
                domains: lowercase_all(share_text.domains),
                patterns,
            });
        }
        let rules = Self {
            version: file.version,
            global_params: lowercase_all(file.global_params),
            sites,
            share_texts,
        };
        for [input, expected] in &examples {
            let actual = rules.clean_links(input, &[]).text;
            if actual != *expected {
                return Err(format!(
                    "Tracking rule example failed: {input} became {actual}, expected {expected}"
                ));
            }
        }
        for [input, expected] in &share_examples {
            let actual = rules.clean_shared_text(input);
            if actual != *expected {
                return Err(format!(
                    "Share text example failed: {input} became {actual}, expected {expected}"
                ));
            }
        }
        for link in [
            "https://youtube.com/watch_videos?video_ids=a,b",
            "https://youtu.be/video?t=42&lc=comment",
            "https://youtube.com/shorts/video?t=42&lc=comment",
        ] {
            if rules.clean_links(link, &[]).text != link {
                return Err(format!(
                    "Tracking rules removed a functional parameter from {link}"
                ));
            }
        }
        Ok(rules)
    }

    pub fn clean_copied_text(&self, text: &str, excluded_domains: &[String]) -> Option<Cleaned> {
        if !URL_START.is_match(text) {
            return None;
        }
        for line in text.lines() {
            if !URL_START.is_match(line) {
                continue;
            }
            if line.contains(['\t', '"', '\'', '<', '>', '\x60', '{', '}', '\\'])
                || line.trim_start().starts_with(['[', '$'])
                || line.contains(" = ")
                || urls_in(line).any(|(start, url)| {
                    url.contains([',', ';', '|']) || line[..start].ends_with([',', ';', '|', '='])
                })
            {
                return None;
            }
        }
        Some(self.clean_links(text, excluded_domains))
    }

    pub fn clean_links(&self, text: &str, excluded_domains: &[String]) -> Cleaned {
        let mut output = String::with_capacity(text.len());
        let mut removed = Vec::new();
        let mut sites = Vec::new();
        let mut cursor = 0;
        for (start, raw) in urls_in(text) {
            let Ok(url) = Url::parse(raw) else { continue };
            let Some((cleaned, changes)) = self.clean_url(raw, &url, excluded_domains) else {
                continue;
            };
            if let Some(host) = url.host_str() {
                let host = host.trim_end_matches('.').to_owned();
                if !sites.contains(&host) {
                    sites.push(host);
                }
            }
            output.push_str(&text[cursor..start]);
            output.push_str(&cleaned);
            cursor = start + raw.len();
            for change in changes {
                if !removed.contains(&change) {
                    removed.push(change);
                }
            }
        }
        output.push_str(&text[cursor..]);
        Cleaned {
            text: output,
            removed,
            sites,
        }
    }

    pub fn clean_shared_text(&self, text: &str) -> String {
        let hosts = urls_in(text)
            .filter_map(|(_, raw)| Url::parse(raw).ok())
            .filter_map(|url| url.host_str().map(str::to_owned))
            .collect::<Vec<_>>();
        let mut trimmed = text.to_string();
        for rule in self
            .share_texts
            .iter()
            .filter(|rule| rule.mentioned_in(&hosts))
        {
            for pattern in &rule.patterns {
                trimmed = pattern.replace_all(&trimmed, "${keep}").into_owned();
            }
        }
        self.clean_links(&trimmed, &[]).text
    }

    pub fn clean_qr_content(&self, text: String, excluded_domains: &[String]) -> String {
        let raw = text.trim();
        let Some(scheme) = URL_START.find(raw) else {
            return text;
        };
        if scheme.start() != 0 || url_tail(&raw[scheme.end()..]) != &raw[scheme.end()..] {
            return text;
        }
        let Ok(url) = Url::parse(raw) else {
            return text;
        };
        match self.clean_url(raw, &url, excluded_domains) {
            Some((cleaned, _)) => text.replacen(raw, &cleaned, 1),
            None => text,
        }
    }

    pub fn report_params(&self, removed: &[String]) -> Vec<String> {
        self.global_params
            .iter()
            .chain(
                self.sites
                    .iter()
                    .flat_map(|site| site.remove.iter().chain(&site.path_cut)),
            )
            .filter(|pattern| removed.iter().any(|key| param_matches_rule(pattern, key)))
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    fn clean_url(
        &self,
        raw: &str,
        url: &Url,
        excluded_domains: &[String],
    ) -> Option<(String, Vec<String>)> {
        let host = url.host_str()?.to_ascii_lowercase();
        let excluded = |host: &str| {
            excluded_domains
                .iter()
                .any(|domain| domain_matches(host, domain))
        };
        if excluded(&host) {
            return None;
        }
        if let Some(target) = redirect_target(url, &host) {
            let target_host = Url::parse(&target).ok()?.host_str()?.to_ascii_lowercase();
            if excluded(&target_host) {
                return None;
            }
            let (cleaned, mut removed) = self
                .strip_url(&target)
                .unwrap_or_else(|| (target.clone(), Vec::new()));
            removed.insert(0, host);
            return Some((cleaned, removed));
        }
        self.strip_url(raw)
    }

    fn strip_url(&self, raw: &str) -> Option<(String, Vec<String>)> {
        let url = Url::parse(raw).ok()?;
        let host = url.host_str()?.to_ascii_lowercase();
        let site = self
            .sites
            .iter()
            .find(|site| site.applies_to(&host, url.path()));
        let (base, fragment) = match raw.split_once('#') {
            Some((base, fragment)) => (base, Some(fragment)),
            None => (raw, None),
        };
        let (mut prefix, query) = match base.split_once('?') {
            Some((prefix, query)) => (prefix, Some(query)),
            None => (base, None),
        };

        let mut removed = Vec::new();
        if let (Some(site), Some(start)) = (site, path_start(prefix)) {
            let mut offset = start;
            for segment in prefix[start + 1..].split('/') {
                if let Some(cut) = site
                    .path_cut
                    .iter()
                    .find(|cut| segment.starts_with(cut.as_str()))
                {
                    removed.push(cut.clone());
                    prefix = &prefix[..offset];
                    break;
                }
                offset += 1 + segment.len();
            }
        }

        let mut kept = Vec::new();
        for pair in query.unwrap_or_default().split('&') {
            if pair.is_empty() {
                continue;
            }
            let key = url::form_urlencoded::parse(pair.as_bytes())
                .next()
                .map(|(key, _)| key.to_ascii_lowercase())
                .unwrap_or_default();
            let remove = match site {
                Some(SiteRule {
                    keep: Some(keep), ..
                }) => !param_matches(keep, &key),
                Some(site) => {
                    param_matches(&site.remove, &key) || param_matches(&self.global_params, &key)
                }
                None => param_matches(&self.global_params, &key),
            };
            if remove {
                if !removed.contains(&key) {
                    removed.push(key);
                }
            } else {
                kept.push(pair);
            }
        }
        if removed.is_empty() {
            return None;
        }

        let mut cleaned = prefix.to_string();
        if !kept.is_empty() {
            cleaned.push('?');
            cleaned.push_str(&kept.join("&"));
        }
        if let Some(fragment) = fragment {
            cleaned.push('#');
            cleaned.push_str(fragment);
        }
        Some((cleaned, removed))
    }
}

pub fn current(app: &AppHandle) -> Arc<LinkRules> {
    app.state::<AppState>().link_rules.lock().unwrap().clone()
}

fn cache_path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_cache_dir()
        .map(|dir| dir.join(CACHE_FILE))
        .map_err(|e| format!("Failed to resolve the cache directory: {e}"))
}

fn read_cached(path: &Path) -> Result<Option<LinkRules>, String> {
    match std::fs::read_to_string(path) {
        Ok(json) => LinkRules::parse(&json).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Failed to read {}: {e}", path.display())),
    }
}

pub fn load(app: &AppHandle) -> LinkRules {
    let bundled = LinkRules::bundled();
    let cached = cache_path(app).and_then(|path| read_cached(&path));
    match cached {
        Ok(Some(cached)) if cached.version > bundled.version => cached,
        Ok(_) => bundled,
        Err(e) => {
            log::warn!("Ignoring the downloaded tracking rules: {e}");
            bundled
        }
    }
}

pub async fn refresh(app: &AppHandle) -> Result<(), String> {
    #[cfg(not(windows))]
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        return Err("The TLS provider is installed by the first update check".into());
    }
    let mut response = reqwest::Client::builder()
        .user_agent(format!("ClipLeaf/{}", app.package_info().version))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?
        .get(RULES_URL)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("Failed to download tracking rules: {e}"))?;
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("Failed to download tracking rules: {e}"))?
    {
        if body.len() + chunk.len() > MAX_RULES_BYTES {
            return Err(format!("Tracking rules exceed {MAX_RULES_BYTES} bytes"));
        }
        body.extend_from_slice(&chunk);
    }
    let json =
        std::str::from_utf8(&body).map_err(|e| format!("Tracking rules are not UTF-8: {e}"))?;
    let rules = LinkRules::parse(json)?;
    if rules.version <= current(app).version {
        return Ok(());
    }

    let path = cache_path(app)?;
    let temporary = path.with_extension("download");
    let version = rules.version;
    let json = json.to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        std::fs::create_dir_all(
            path.parent()
                .expect("the cache file has a parent directory"),
        )?;
        std::fs::write(&temporary, json)?;
        std::fs::rename(&temporary, &path)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("Failed to save tracking rules: {e}"))?;
    *app.state::<AppState>().link_rules.lock().unwrap() = Arc::new(rules);
    log::info!("Tracking rules updated to version {version}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(text: &str) -> Cleaned {
        LinkRules::bundled().clean_links(text, &[])
    }

    #[test]
    fn bundled_rules_parse_and_pass_their_examples() {
        assert!(LinkRules::bundled().version >= 1);
    }

    #[test]
    fn automatic_cleanup_leaves_ambiguous_text_unchanged() {
        let rules = LinkRules::bundled();
        for text in [
            "2026,https://example.org/p?utm_source=feed,42,已完成",
            "https://example.org/p?utm_source=feed,正文",
            "const url = 'https://example.org/p?utm_source=feed';",
            r#"{"url":"https://example.org/p?utm_source=feed"}"#,
        ] {
            assert!(rules.clean_copied_text(text, &[]).is_none());
        }
        assert_eq!(
            rules
                .clean_copied_text("详情：https://example.org/p?utm_source=feed，见附件", &[])
                .unwrap()
                .text,
            "详情：https://example.org/p，见附件"
        );
    }

    #[test]
    fn links_inside_text_stop_at_chinese_punctuation() {
        let cleaned = clean("看看这个：https://example.com/a?utm_source=wx&id=7，很有意思。");
        assert_eq!(
            cleaned.text,
            "看看这个：https://example.com/a?id=7，很有意思。"
        );
        assert_eq!(cleaned.removed, ["utm_source"]);
    }

    #[test]
    fn fragments_balanced_parentheses_and_trailing_punctuation_survive() {
        assert_eq!(
            clean("(see https://example.com/p?id=1&fbclid=x#top).").text,
            "(see https://example.com/p?id=1#top)."
        );
        assert_eq!(
            clean("https://en.wikipedia.org/wiki/Rust_(programming_language)?utm_source=x").text,
            "https://en.wikipedia.org/wiki/Rust_(programming_language)"
        );
    }

    #[test]
    fn clean_links_report_no_removals_and_keep_text_unchanged() {
        let text =
            "https://example.com/a?id=1&&b=%20 https://www.bilibili.com/video/BV1GJ411x7h7/?p=2";
        let cleaned = clean(text);
        assert_eq!(cleaned.text, text);
        assert!(cleaned.removed.is_empty());
    }

    #[test]
    fn markdown_links_keep_their_destinations() {
        assert_eq!(
            clean("[https://a.test/?utm_source=x](https://b.test/doc?fbclid=y)").text,
            "[https://a.test/](https://b.test/doc)"
        );
    }

    #[test]
    fn comma_separated_links_keep_their_boundaries_and_hosts() {
        let cleaned = clean("https://notes.example/,https://a.example/list?a=1,2&utm_source=mail,HTTPS://reader@b.example:8443/p?fbclid=feed");
        assert_eq!(
            cleaned.text,
            "https://notes.example/,https://a.example/list?a=1,2,HTTPS://reader@b.example:8443/p"
        );
        assert_eq!(cleaned.sites, ["a.example", "b.example"]);
    }

    #[test]
    fn report_uses_only_rule_names_and_hostnames() {
        let rules = LinkRules::bundled();
        let cleaned = rules.clean_links("https://www.amazon.com/dp/ID/ref=listing?utm_source=mail https://youtu.be/video?extra=1", &[]);
        assert_eq!(cleaned.sites, ["www.amazon.com", "youtu.be"]);
        assert_eq!(rules.report_params(&cleaned.removed), ["ref=", "utm_*"]);
    }

    #[test]
    fn only_single_url_qr_contents_are_cleaned() {
        let rules = LinkRules::bundled();
        let url = "https://example.org/page?utm_source=poster";
        assert_eq!(
            rules.clean_qr_content(url.into(), &[]),
            "https://example.org/page"
        );
        for text in [
            format!("BEGIN:VCARD\r\nURL:{url}\r\nEND:VCARD"),
            format!("See {url}"),
            format!("{url},https://b.example/"),
        ] {
            assert_eq!(rules.clean_qr_content(text.clone(), &[]), text);
        }
    }

    #[test]
    fn share_boilerplate_does_not_change_surrounding_formatting() {
        let rules = LinkRules::bundled();
        let body = "\r\n\r\n    print(1)  \r\n\tprint(2)\r\n";
        let note = format!("【教程-哔哩哔哩】 https://b23.tv/demo{body}");
        assert_eq!(
            rules.clean_shared_text(&note),
            format!("教程 https://b23.tv/demo{body}")
        );
    }

    #[test]
    fn redirect_endpoints_match_whole_paths() {
        let page = "https://gitee.com/linkease?target=https://example.org/";
        assert_eq!(clean(page).text, page);
        assert_eq!(
            clean("https://gitee.com/link/?target=https%3A%2F%2Fexample.org%2F").text,
            "https://example.org/"
        );
    }

    #[test]
    fn redirect_wrappers_are_unwrapped_and_their_targets_cleaned() {
        let cleaned = clean(
            "https://link.zhihu.com/?target=https%3A//example.com/post%3Futm_source%3Dzhihu%26id%3D3",
        );
        assert_eq!(cleaned.text, "https://example.com/post?id=3");
        assert_eq!(cleaned.removed, ["link.zhihu.com", "utm_source"]);
        assert_eq!(
            clean("https://www.google.com.hk/url?sa=t&url=https%3A%2F%2Fexample.com%2F&ved=2ah")
                .text,
            "https://example.com/"
        );
        let unsafe_target = "https://link.zhihu.com/?target=javascript%3Aalert(1)";
        assert_eq!(clean(unsafe_target).text, unsafe_target);
    }

    #[test]
    fn excluded_domains_keep_their_links_and_redirect_targets() {
        let rules = LinkRules::bundled();
        let excluded = ["example.com".to_string()];
        for text in [
            "https://shop.example.com/?utm_source=newsletter",
            "https://shop.example.com./?utm_source=newsletter",
            "https://link.zhihu.com./?target=https%3A%2F%2Fexample.com.%2F%3Futm_source%3Dzhihu",
            "https://link.zhihu.com/?target=https%3A%2F%2Fexample.com%2F%3Futm_source%3Dzhihu",
        ] {
            let cleaned = rules.clean_links(text, &excluded);
            assert_eq!(cleaned.text, text);
            assert!(cleaned.removed.is_empty());
        }
    }

    #[test]
    fn invalid_rules_are_rejected() {
        let failing_example = r#"{"version":2,"globalParams":[],"shareTexts":[],
            "sites":[{"domains":["a.com"],"remove":["x"],"examples":[["https://a.com/?x=1","https://a.com/?x=1"]]}]}"#;
        let error = LinkRules::parse(failing_example).err().unwrap();
        assert!(error.contains("example failed"), "{error}");
        let loses_comments = r#"{"version":3,"globalParams":[],"shareTexts":[],
            "sites":[{"domains":["youtu.be"],"remove":["lc"],"examples":[["https://youtu.be/v?lc=1","https://youtu.be/v"]]}]}"#;
        let error = LinkRules::parse(loses_comments).err().unwrap();
        assert!(error.contains("functional parameter"), "{error}");
        let invalid_pattern = r#"{"version":2,"globalParams":[],"sites":[],
            "shareTexts":[{"domains":["a.com"],"patterns":["("],"examples":[["a","a"]]}]}"#;
        assert!(LinkRules::parse(invalid_pattern).is_err());
        assert!(LinkRules::parse(r#"{"version":2}"#).is_err());
    }

    #[test]
    fn shared_text_without_rules_or_tracking_is_returned_verbatim() {
        let rules = LinkRules::bundled();
        for text in [
            "plain  note\n\nwithout links",
            "读  https://example.com/a?id=1  ！",
        ] {
            assert_eq!(rules.clean_shared_text(text), text);
        }
    }
}
