import { COPY, RELEASES_URL, RELEASE_VERSION, REPO_URL, SITE_URL, type Locale } from './i18n';

export const PAGE_PATH: Record<Locale, string> = { zh: '/', en: '/en/' };
export const HTML_LANG: Record<Locale, string> = { zh: 'zh-CN', en: 'en' };
const OG_LOCALE: Record<Locale, string> = { zh: 'zh_CN', en: 'en_US' };
const OG_IMAGE_URL = `${SITE_URL}/og.png`;

function escapeHtml(value: string): string {
  return value
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
}

function pageUrl(locale: Locale): string {
  return `${SITE_URL}${PAGE_PATH[locale]}`;
}

function structuredData(locale: Locale): string {
  const copy = COPY[locale];
  const data = {
    '@context': 'https://schema.org',
    '@graph': [
      {
        '@type': 'WebSite',
        '@id': `${SITE_URL}/#website`,
        url: `${SITE_URL}/`,
        name: 'ClipLeaf',
        inLanguage: [HTML_LANG.zh, HTML_LANG.en],
      },
      {
        '@type': 'SoftwareApplication',
        '@id': `${SITE_URL}/#app`,
        name: 'ClipLeaf',
        alternateName: 'ClipMan',
        description: copy.metaDescription,
        url: pageUrl(locale),
        inLanguage: HTML_LANG[locale],
        applicationCategory: 'UtilitiesApplication',
        operatingSystem: 'macOS 13.3+, Windows 10, Windows 11, Linux',
        softwareVersion: RELEASE_VERSION,
        downloadUrl: RELEASES_URL,
        license: 'https://opensource.org/licenses/MIT',
        isAccessibleForFree: true,
        offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
        image: `${SITE_URL}/icon-1024.png`,
        screenshot: OG_IMAGE_URL,
        featureList: [...copy.craftItems, ...copy.detailGridItems].map((item) => item.title),
        author: { '@type': 'Person', name: 'RustyPiano', url: 'https://github.com/RustyPiano' },
        sameAs: [REPO_URL],
      },
    ],
  };
  return JSON.stringify(data).replaceAll('<', '\\u003c');
}

export function renderHead(locale: Locale): string {
  const copy = COPY[locale];
  const otherLocale: Locale = locale === 'zh' ? 'en' : 'zh';
  const title = escapeHtml(copy.metaTitle);
  const description = escapeHtml(copy.metaDescription);
  const imageAlt = escapeHtml(copy.ogImageAlt);
  return [
    `<title>${title}</title>`,
    `<meta name="description" content="${description}" />`,
    `<link rel="canonical" href="${pageUrl(locale)}" />`,
    `<link rel="alternate" hreflang="${HTML_LANG.zh}" href="${pageUrl('zh')}" />`,
    `<link rel="alternate" hreflang="${HTML_LANG.en}" href="${pageUrl('en')}" />`,
    `<link rel="alternate" hreflang="x-default" href="${pageUrl('en')}" />`,
    `<meta property="og:type" content="website" />`,
    `<meta property="og:site_name" content="ClipLeaf" />`,
    `<meta property="og:url" content="${pageUrl(locale)}" />`,
    `<meta property="og:locale" content="${OG_LOCALE[locale]}" />`,
    `<meta property="og:locale:alternate" content="${OG_LOCALE[otherLocale]}" />`,
    `<meta property="og:title" content="${title}" />`,
    `<meta property="og:description" content="${description}" />`,
    `<meta property="og:image" content="${OG_IMAGE_URL}" />`,
    `<meta property="og:image:width" content="1200" />`,
    `<meta property="og:image:height" content="630" />`,
    `<meta property="og:image:alt" content="${imageAlt}" />`,
    `<meta name="twitter:card" content="summary_large_image" />`,
    `<script type="application/ld+json">${structuredData(locale)}</script>`,
  ].join('\n    ');
}
