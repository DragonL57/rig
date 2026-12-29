import { DOCS, MAKER, SITE } from '../links';
import { escapeHtml } from './highlight';

/** The card every link preview shows, as on the landing: prerender.mjs holds index.html to these words. */
const IMAGE = `${SITE}/og.png`;
export const IMAGE_ALT =
  'Localix CLI is ready to type in after 7.1 ms; seven other agents take from 68 to 2,159 ms';

export type Meta = { title: string; headline: string; description: string; route: string };

/** A docs page's own head: its title, description, canonical URL, link previews and what it is. */
export function head({ title, headline, description, route }: Meta): string {
  const url = `${SITE}${route}`;
  const [t, d] = [escapeHtml(title), escapeHtml(description)];
  const orgId = `${MAKER.href}/#organization`;
  const crumbs = [
    { name: MAKER.label, item: `${MAKER.href}/` },
    { name: 'Localix CLI', item: `${SITE}/` },
    { name: 'Docs', item: `${SITE}${DOCS}` },
    ...(route !== DOCS ? [{ name: headline, item: url }] : []),
  ];
  const data = {
    '@context': 'https://schema.org',
    '@graph': [
      {
        '@type': 'TechArticle',
        headline,
        description,
        url,
        isPartOf: { '@type': 'WebSite', name: 'Localix CLI', url: `${SITE}/` },
        publisher: { '@type': 'Organization', '@id': orgId, name: MAKER.label, url: MAKER.href },
      },
      {
        '@type': 'BreadcrumbList',
        itemListElement: crumbs.map((entry, index) => ({
          '@type': 'ListItem',
          position: index + 1,
          name: entry.name,
          item: entry.item,
        })),
      },
    ],
  };
  return [
    `<title>${t}</title>`,
    `<meta name="description" content="${d}">`,
    `<link rel="canonical" href="${url}">`,
    '<meta property="og:type" content="article">',
    '<meta property="og:site_name" content="Localix CLI">',
    '<meta property="og:locale" content="en_US">',
    `<meta property="og:url" content="${url}">`,
    `<meta property="og:title" content="${t}">`,
    `<meta property="og:description" content="${d}">`,
    `<meta property="og:image" content="${IMAGE}">`,
    '<meta property="og:image:type" content="image/png">',
    '<meta property="og:image:width" content="1200">',
    '<meta property="og:image:height" content="630">',
    `<meta property="og:image:alt" content="${IMAGE_ALT}">`,
    '<meta name="twitter:card" content="summary_large_image">',
    `<meta name="twitter:title" content="${t}">`,
    `<meta name="twitter:description" content="${d}">`,
    `<meta name="twitter:image" content="${IMAGE}">`,
    `<meta name="twitter:image:alt" content="${IMAGE_ALT}">`,
    `<script type="application/ld+json">${JSON.stringify(data).replace(/</g, '\\u003c')}</script>`,
  ].join('\n  ');
}
