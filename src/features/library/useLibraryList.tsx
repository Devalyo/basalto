import { useMemo, useState } from "react";
import { btn, Hint, Icon, plural } from "../../components/ui";

const PAGE_SIZE = 40;

/** Bound rendered library items without changing catalog persistence or identity. */
export function useLibraryList<T extends { name: string }>(items: T[], label: string) {
  const [query, setQuery] = useState("");
  const [requestedPage, setPage] = useState(0);
  const filtered = useMemo(() => {
    const term = query.trim().toLocaleLowerCase();
    return term ? items.filter(item => item.name.toLocaleLowerCase().includes(term)) : items;
  }, [items, query]);
  const pages = Math.max(1, Math.ceil(filtered.length / PAGE_SIZE));
  const page = Math.min(requestedPage, pages - 1);
  const clear = () => { setQuery(""); setPage(0); };
  return {
    items: filtered.slice(page * PAGE_SIZE, (page + 1) * PAGE_SIZE),
    search: items.length > 0 && <label className="relative flex items-center [&_svg]:absolute [&_svg]:left-13 [&_svg]:text-ash [&_svg]:pointer-events-none [&_input]:w-[clamp(140px,18vw,220px)] [&_input]:pl-38 phone:[&_input]:w-full">
      <span className="sr-only">Search {label}</span>
      <Icon name="search" size={16} />
      <input type="search" placeholder="Search" value={query} onChange={event => { setQuery(event.target.value); setPage(0); }} />
    </label>,
    footer: (query.trim() || pages > 1) && <div className="flex flex-wrap items-center justify-between gap-12">
      {filtered.length === 0
        ? <Hint role="status">No {label} match “{query.trim()}”.</Hint>
        : <Hint as="span" role="status">{plural(filtered.length, "result")}{pages > 1 ? ` · page ${page + 1} of ${pages}` : ""}</Hint>}
      <div className="flex flex-wrap items-center gap-2">
        {query && <button type="button" className={btn("link")} onClick={clear}>Clear search</button>}
        {pages > 1 && <>
          <button type="button" className={btn("default", "sm")} disabled={page === 0} onClick={() => setPage(page - 1)}>Previous</button>
          <button type="button" className={btn("default", "sm")} disabled={page + 1 === pages} onClick={() => setPage(page + 1)}>Next</button>
        </>}
      </div>
    </div>,
  };
}
