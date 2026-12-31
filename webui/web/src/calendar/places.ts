/** Where a map shows a place (Google Maps, in its app where there is one); `null`: it isn't a place but a link. */
export function mapLink(location: string): string | null {
  const l = location
    .split('\n')
    .map((r) => r.trim())
    .filter(Boolean)
    .join(', ');
  if (!l || /https?:\/\//i.test(l)) return null;
  return `https://www.google.com/maps/search/?api=1&query=${encodeURIComponent(l.slice(0, 300))}`;
}

/** Whether what's being written is worth searching: not a link, and long enough to say something. */
export const toSearch = (text: string): boolean => text.trim().length > 2 && !/https?:\/\//i.test(text);
