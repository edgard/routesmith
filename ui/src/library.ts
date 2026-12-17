import type { Collection, Home, Pair, Query, Route, Snapshot, Progress, Suggestion } from './types'

const compareIds = new Intl.Collator('en', { numeric: true }).compare
export const fold = (s: string) =>
  s.toLowerCase().normalize('NFD').replace(/\p{M}/gu, '').replaceAll('ł', 'l').trim()
export const blank = (base = 'all'): Query => ({
  base,
  search: '',
  sport: '',
  distance: '',
  ascent: '',
  near: false,
  status: '',
})
export const orders = [
  'Default order',
  'Name',
  'Shortest first',
  'Longest first',
  'Most ascent',
  'Least ascent',
]
const roots = {
  all: 'All routes',
  favorites: 'Favorites',
  archive: 'Archive',
  near: 'Near home',
  gravel: 'Gravel under 50 km',
  unfiled: 'No folder',
}
export const metric = (km: number, miles: boolean) => (km / (miles ? 1.609344 : 1)).toFixed(1)
export const height = (meters: number, miles: boolean) =>
  Math.round(meters / (miles ? 0.3048 : 1)).toLocaleString('en-US')

export type RefreshIssue = { label: string; message: string; reconnect: boolean }

// IPC currently returns safe text. Only explicit session errors warrant asking for credentials.
export function refreshIssue(message: string): RefreshIssue {
  switch (message) {
    case 'Komoot could not verify your account. Sign in again.':
    case 'Sign in to Komoot again.':
      return { label: 'Sign-in required', message, reconnect: true }
    case 'Komoot is unavailable. Check your connection and try again.':
      return { label: 'Offline', message, reconnect: false }
    case 'Komoot could not verify the track against the GPX export. Refresh and retry.':
      return { label: 'Track verification failed', message, reconnect: false }
    default:
      return { label: 'Refresh failed', message, reconnect: false }
  }
}

export function acceptProgress(p: Progress, last: Progress | null, account: string) {
  return (
    p.account === account &&
    p.sequence > 0 &&
    (!last ||
      last.account !== account ||
      (p.job === last.job && p.sequence > last.sequence && !last.finished))
  )
}
export function nearHome(route: Route, home: Home | null): boolean {
  if (!home) return false
  const rad = Math.PI / 180
  const cos = Math.cos(home.lat * rad)
  const radius = (home.radius / 6371.0088) ** 2
  for (const segment of route.segments) {
    if (segment.length < 2) continue
    let prev: { x: number; y: number } | undefined
    for (const p of segment) {
      const x = (((p.lon - home.lon + 540) % 360) - 180) * rad * cos,
        y = (p.lat - home.lat) * rad
      if (x * x + y * y <= radius) return true
      if (prev && Math.abs(prev.x - x) < Math.PI * cos) {
        const dx = x - prev.x,
          dy = y - prev.y
        const t = Math.max(0, Math.min(1, -(prev.x * dx + prev.y * dy) / (dx * dx + dy * dy || 1)))
        if ((prev.x + t * dx) ** 2 + (prev.y + t * dy) ** 2 <= radius) return true
      }
      prev = { x, y }
    }
  }
  return false
}

export function project(s: Snapshot, suggestions: Record<string, Suggestion> = {}) {
  const analyzed = new Set(s.analyzed)
  const routes: Route[] = s.inventory.routes.map((r) => {
    const assignment = s.organization.assignments[r.id] ?? {
      folder: null,
      tags: [],
      favorite: false,
      archived: false,
    }
    const proposal = !assignment.archived && suggestions[r.id]
    return {
      ...r,
      ...assignment,
      hasSuggestion: !!(proposal && (proposal.title || proposal.description || proposal.stop)),
      analyzed: s.analyzed ? analyzed.has(r.id) : !!proposal,
      status: proposal
        ? proposal.protection
          ? 'protected'
          : 'suggestion'
        : analyzed.has(r.id)
          ? 'analyzed'
          : 'unanalyzed',
    }
  })
  const byId = new Map(routes.map((r) => [r.id, r]))
  const pairs: Pair[] = s.pairs
    .map((p) => ({ keeper: byId.get(p.keeper)!, copy: byId.get(p.copy)! }))
    .filter((p) => p.keeper && p.copy && !p.keeper.archived && !p.copy.archived)
  return indexLibrary(routes, s.organization.collections, s.preferences.home, pairs, s.preferences.imperial)
}

export function indexLibrary(
  routes: Route[],
  collections: Collection[],
  home: Home | null,
  pairs: Pair[],
  imperial: boolean,
) {
  const lookup = new Map(collections.map((c) => [c.id, c]))
  const labels: Record<string, string> = {
    ...roots,
    gravel: imperial ? 'Gravel under 31.1 mi' : roots.gravel,
    ...Object.fromEntries(collections.map((c) => [c.id, c.name])),
  }
  const duplicates = new Set(pairs.flatMap((p) => [p.keeper.id, p.copy.id]))
  const text = new Map(
    routes.map((r) => [
      r.id,
      fold([r.title, r.place, r.folder && labels[r.folder], ...r.tags.map((id) => labels[id])].join(' ')),
    ]),
  )
  const near = new Set(routes.filter((r) => nearHome(r, home)).map((r) => r.id))
  function test(q: Query) {
    const search = fold(q.search)
    return (r: Route) =>
      (!search || text.get(r.id)!.includes(search)) &&
      (!q.sport || r.sport === q.sport) &&
      (!q.near || near.has(r.id)) &&
      (!q.distance ||
        (q.distance === 'lt30'
          ? r.distance < 30
          : q.distance === 'lt50'
            ? r.distance < 50
            : r.distance >= 50)) &&
      (!q.ascent || (q.ascent === 'lt500' ? r.ascent < 500 : r.ascent >= 500)) &&
      (!q.status ||
        (q.status === 'duplicate'
          ? duplicates.has(r.id)
          : q.status === 'suggestion'
            ? r.status === 'suggestion' || !!r.hasSuggestion
            : q.status === 'unanalyzed'
              ? r.analyzed === false || r.status === 'unanalyzed'
              : q.status === r.status))
  }
  const active = routes.filter((r) => !r.archived)
  const buckets = new Map<string, Route[]>([
    ['all', active],
    ['archive', routes.filter((r) => r.archived)],
    ['favorites', active.filter((r) => r.favorite)],
    ['unfiled', active.filter((r) => !r.folder)],
    ['near', active.filter((r) => near.has(r.id))],
    ['gravel', active.filter((r) => fold(r.sport).includes('gravel') && r.distance < 50)],
  ])
  for (const c of collections) if (c.kind !== 'smart') buckets.set(c.id, [])
  for (const r of active) {
    if (r.folder) buckets.get(r.folder)?.push(r)
    for (const id of r.tags) buckets.get(id)?.push(r)
  }
  const archived = new Set(['archive'])
  for (const c of collections) {
    let cur: Collection | undefined = c
    const chain: Collection[] = []
    while (cur?.query && !buckets.has(cur.id)) {
      chain.push(cur)
      if (chain.length > collections.length) throw Error('Circular collection.')
      cur = lookup.get(cur.query.base)
    }
    for (const item of chain.reverse()) {
      const q = item.query!
      buckets.set(item.id, (buckets.get(q.base) ?? []).filter(test(q)))
      if (archived.has(q.base)) archived.add(item.id)
    }
  }
  function search(q: Query, sort = 0) {
    const matches = (buckets.get(q.base) ?? []).filter(test(q))
    if (sort)
      matches.sort(
        (a, b) =>
          (sort === 1
            ? a.title.localeCompare(b.title)
            : sort === 2
              ? a.distance - b.distance
              : sort === 3
                ? b.distance - a.distance
                : sort === 4
                  ? b.ascent - a.ascent
                  : a.ascent - b.ascent) || compareIds(a.id, b.id),
      )
    return matches
  }
  return { routes, pairs, labels, lookup, active, archived, buckets, search, collections }
}

export type LibraryIndex = ReturnType<typeof indexLibrary>
export function intersect(ids: string[], rows: Route[]) {
  const keep = new Set(rows.map((r) => r.id))
  return ids.filter((id) => keep.has(id))
}

// Search results are immutable for the lifetime of a query. An array identity
// changes even for a reissued identical search or a same-count replacement.
export function pageWindow() {
  let generation = 0
  let revision = ''
  let rows: Route[] = []
  function bind(next: Route[], version: string) {
    if (rows !== next || revision !== version) {
      rows = next
      revision = version
      generation++
    }
    const token = { generation, revision }
    return {
      token,
      page(start: number, end: number) {
        return { token, rows: next.slice(Math.max(start, 0), Math.max(start, end, 0)) }
      },
    }
  }
  function current(token: { generation: number; revision: string }) {
    return token.generation === generation && token.revision === revision
  }
  return { bind, current }
}
