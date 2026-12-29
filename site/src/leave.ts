/** A link that leaves the site opens in a tab of its own, so the page the reader came to stays
 *  open. A page of the lab's own opens in place, as Back brings the reader here, and so does a file
 *  to download, which leaves no page. One listener for every link, whoever drew it; with no script
 *  a link is a plain link. */
export function keepPageOpen(): void {
  document.addEventListener(
    'click',
    (event) => {
      const link = event.target instanceof Element ? event.target.closest<HTMLAnchorElement>('a[href]') : null;
      if (!link || link.target || !/^https?:$/.test(link.protocol)) return;
      if (link.host === window.location.host || link.pathname.includes('/releases/latest/download/')) return;
      link.target = '_blank';
      link.relList.add('noopener');
    },
    { capture: true },
  );
}
