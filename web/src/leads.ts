type Name = { title: string; aliases: string[] };
type Page = { title: string; query?: string };

const words = (value: string) => value.toLowerCase().split(/[^a-z0-9]+/).filter(word => word.length >= 3);

/**
 * A source backs a product only when the product's own words appear in the source's title or the
 * query that found it. No match means no link: no card and no map edge invents one.
 */
export function backing<T extends Page>(candidate: Name, leads: T[]): T[] {
  const wanted = new Set([...words(candidate.title), ...candidate.aliases.flatMap(words)]);
  if (wanted.size === 0) return [];
  return leads.filter(lead => {
    const seen = new Set([...words(lead.title), ...words(lead.query ?? '')]);
    return [...wanted].some(word => seen.has(word));
  });
}
