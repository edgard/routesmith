import { describe, expect, it } from 'vitest'
import {
  pageWindow,
  acceptProgress,
  blank,
  height,
  indexLibrary,
  intersect,
  metric,
  nearHome,
  project,
  refreshIssue,
} from './library'
import type { Collection, Home, Point, Progress, Query, Route, Snapshot } from './types'

describe('refresh recovery', () => {
  it.each([
    ['Sign in to Komoot again.', 'Sign-in required', true],
    ['Komoot could not verify your account. Sign in again.', 'Sign-in required', true],
    [
      'Komoot could not verify the track against the GPX export. Refresh and retry.',
      'Track verification failed',
      false,
    ],
    ['Komoot is unavailable. Check your connection and try again.', 'Offline', false],
    ['Secure storage is unavailable. Unlock your system keychain and try again.', 'Refresh failed', false],
    ['Komoot returned an incomplete route list. Refresh to check all pages again.', 'Refresh failed', false],
    ['Unknown failure', 'Refresh failed', false],
  ])('preserves host guidance for %s', (message, label, reconnect) => {
    expect(refreshIssue(message)).toEqual({ label, message, reconnect })
  })
})

const home: Home = { name: 'Home', lat: 50, lon: 20, radius: 5 }
const point = (lon: number, lat = home.lat): Point => ({ lat, lon, ele: null })
const ids = (rows: Route[]) => rows.map((row) => row.id)
const folder: Collection = { id: 'f', name: 'Łąki', kind: 'folder', query: null }
const tag: Collection = { id: 't', name: 'Góry', kind: 'tag', query: null }
const saved = (id: string, base: string, filters: Partial<Query> = {}): Collection => ({
  id,
  name: id,
  kind: 'smart',
  query: { ...blank(base), ...filters },
})

function route(id: string, props: Partial<Route> = {}): Route {
  return {
    id,
    revision: '1',
    title: 'Ride ' + id,
    place: 'Kraków',
    sport: 'Gravel',
    visibility: 'private',
    distance: 25,
    ascent: 200,
    segments: [[point(19.8), point(20.2)]],
    stops: [],
    description: '',
    status: 'unanalyzed',
    favorite: false,
    folder: null,
    tags: [],
    archived: false,
    ...props,
  }
}

describe('Library search', () => {
  it('folds Polish letters and combining accents in titles, places and local names within scope', () => {
    const rides = [
      route('1', { title: 'Niepołomice', folder: 'f', tags: ['t'] }),
      route('2', { title: 'Niepołomice', place: 'Łódź' }),
      route('3', { title: 'Forest', place: 'Gdańsk', folder: 'f' }),
    ]
    const lib = indexLibrary(rides, [folder, tag], null, [], false)
    const search = (search: string, base = 'all') => ids(lib.search({ ...blank(base), search }))
    expect(search(' niePOLOMICE ')).toEqual(['1', '2'])
    expect(search('Niepolomice', 'f')).toEqual(['1'])
    expect(search('LODZ')).toEqual(['2'])
    expect(search('GDAŃSK')).toEqual(['3'])
    expect(search('laki')).toEqual(['1', '3'])
    expect(search('gory')).toEqual(['1'])
    expect(lib.buckets.get('f')).toHaveLength(2)
    expect(lib.buckets.get('all')).toHaveLength(3)
  })

  it('combines all criteria and retains the physical threshold boundaries in either unit system', () => {
    const rides = [
      route('1', { distance: 29.99, ascent: 499, status: 'suggestion' }),
      route('2', { distance: 30, ascent: 500, status: 'protected' }),
      route('3', { distance: 50, ascent: 500 }),
      route('4', { distance: 49.99, ascent: 600, segments: [] }),
      route('5', { sport: 'Road', ascent: 500 }),
    ]
    for (const imperial of [false, true]) {
      const lib = indexLibrary(rides, [], home, [{ keeper: rides[0], copy: rides[1] }], imperial)
      const matches = (q: Partial<Query>) => ids(lib.search({ ...blank(), ...q }))
      expect(matches({ distance: 'lt30' })).toEqual(['1', '5'])
      expect(matches({ distance: 'lt50' })).toEqual(['1', '2', '4', '5'])
      expect(matches({ distance: 'ge50' })).toEqual(['3'])
      expect(matches({ ascent: 'lt500' })).toEqual(['1'])
      expect(matches({ ascent: 'ge500' })).toEqual(['2', '3', '4', '5'])
      expect(matches({ status: 'duplicate' })).toEqual(['1', '2'])
      expect(matches({ status: 'suggestion' })).toEqual(['1'])
      expect(matches({ status: 'protected' })).toEqual(['2'])
      expect(matches({ status: 'unanalyzed' })).toEqual(['3', '4', '5'])
      expect(matches({ base: 'gravel' })).toEqual(['1', '2', '4'])
      expect(
        matches({
          search: 'krakow',
          sport: 'Gravel',
          distance: 'lt50',
          ascent: 'ge500',
          near: true,
          status: 'duplicate',
        }),
      ).toEqual(['2'])
    }
    expect(metric(50, true)).toBe('31.1')
    expect(height(500, true)).toBe('1,640')
  })

  it('breaks every sort tie by stable numeric route ID without disturbing default order', () => {
    const rides = [
      route('10', { title: 'B', distance: 20, ascent: 500 }),
      route('8', { title: 'C', distance: 40, ascent: 100 }),
      route('2', { title: 'B', distance: 20, ascent: 500 }),
      route('6', { title: 'A', distance: 10, ascent: 300 }),
      route('9', { title: 'D', distance: 15, ascent: 200 }),
    ]
    const lib = indexLibrary(rides, [], null, [], false)
    const sorted = (order: number) => ids(lib.search(blank(), order))
    expect(sorted(1)).toEqual(['6', '2', '10', '8', '9'])
    expect(sorted(2)).toEqual(['6', '9', '2', '10', '8'])
    expect(sorted(3)).toEqual(['8', '2', '10', '9', '6'])
    expect(sorted(4)).toEqual(['2', '10', '6', '9', '8'])
    expect(sorted(5)).toEqual(['8', '9', '6', '2', '10'])
    expect(sorted(0)).toEqual(['10', '8', '2', '6', '9'])
  })
})

describe('Near home', () => {
  it('finds a crossing when both endpoints are outside, never across a gap or with no track', () => {
    const within = (segments: Point[][]) => nearHome(route('1', { segments }), home)
    expect(within([[point(19.8), point(20.2)]])).toBe(true)
    expect(
      within([
        [point(19.8), point(19.9)],
        [point(20.1), point(20.2)],
      ]),
    ).toBe(false)
    expect(within([[point(19.8), point(19.8)]])).toBe(false)
    expect(within([[point(20)]])).toBe(false)
    expect(within([])).toBe(false)
    expect(nearHome(route('1'), null)).toBe(false)
  })

  it('uses the short crossing of the antimeridian and excludes the opposite hemisphere', () => {
    const crossing = route('1', { segments: [[point(179.8), point(-179.8)]] })
    expect(nearHome(crossing, { ...home, lon: 180 })).toBe(true)
    expect(nearHome(crossing, { ...home, lon: 0 })).toBe(false)
  })

  it.each([5, 10, 20, 30, 50])('applies the %i km radius independently of the displayed units', (radius) => {
    const parallel = (id: string, km: number) => {
      const lat = home.lat + km / 111.195
      return route(id, { segments: [[point(19.9, lat), point(20.1, lat)]] })
    }
    const rides = [parallel('in', radius - 0.1), parallel('out', radius + 0.1)]
    for (const imperial of [true, false]) {
      const lib = indexLibrary(rides, [], { ...home, radius }, [], imperial)
      expect(ids(lib.search(blank('near')))).toEqual(['in'])
      expect(ids(lib.search({ ...blank(), near: true }))).toEqual(['in'])
    }
  })
})

describe('Scoped collections', () => {
  it('recomputes saved membership by ID after renaming, moving, retagging and changing home or route data', () => {
    const collections = [
      saved('local', 'short', { near: true }),
      saved('short', 'f', { distance: 'lt50' }),
      saved('tagged', 't', { search: 'Krakow' }),
      folder,
      tag,
    ]
    const a = route('1', { folder: 'f', tags: ['t'], favorite: true })
    const b = route('2')
    const before = indexLibrary([a, b], collections, home, [], false)
    const after = indexLibrary(
      [
        { ...a, folder: null, tags: [] },
        { ...b, folder: 'f', tags: ['t'] },
      ],
      [...collections.slice(0, 3), { ...folder, name: 'New' }, tag],
      home,
      [],
      true,
    )
    const members = (lib: typeof before, base: string) => ids(lib.search(blank(base)))
    for (const id of ['local', 'short', 'tagged']) {
      expect(members(before, id)).toEqual(['1'])
      expect(members(after, id)).toEqual(['2'])
    }
    expect(members(after, 'favorites')).toEqual(['1'])
    expect(members(after, 'unfiled')).toEqual(['1'])
    expect(members(indexLibrary([a], collections, { ...home, lon: 15 }, [], false), 'local')).toEqual([])
    expect(members(indexLibrary([{ ...a, distance: 51 }], collections, home, [], false), 'short')).toEqual([])
  })

  it('propagates Archive through nested saved searches without admitting active routes on reset', () => {
    const assignments = { folder: 'f', tags: ['t'], favorite: true }
    const rides = [route('1', assignments), route('2', { ...assignments, archived: true })]
    const lib = indexLibrary(
      rides,
      [folder, tag, saved('recent', 'old'), saved('old', 'archive', { sport: 'Gravel' })],
      home,
      [],
      false,
    )
    for (const scope of ['all', 'favorites', 'near', 'gravel', 'f', 't']) {
      expect(ids(lib.search(blank(scope)))).toEqual(['1'])
      expect(lib.archived.has(scope)).toBe(false)
    }
    for (const scope of ['archive', 'old', 'recent']) {
      expect(lib.archived.has(scope)).toBe(true)
      expect(lib.search({ ...blank(scope), search: 'absent' })).toEqual([])
      expect(ids(lib.search(blank(scope)))).toEqual(['2'])
      expect(lib.search(blank(scope))[0]).toMatchObject(assignments)
    }
  })

  it('does not silently widen missing or circular smart folder references', () => {
    const search = indexLibrary([route('1')], [saved('s', 'missing')], null, [], false)
    expect(search.search(blank('s'))).toEqual([])
    expect(() => indexLibrary([route('1')], [saved('a', 'b'), saved('b', 'a')], null, [], false)).toThrow(
      /circular/i,
    )
  })
})

describe('Snapshot changes', () => {
  function snapshot(archived: string): Snapshot {
    const routes = ['1', '2', '3', '4'].map((id) => route(id))
    return {
      account: 'rider',
      version: '1',
      synthetic: true,
      data: '',
      cache: '',
      bytes: 0,
      history: [],
      inventory: { routes, refreshed: 1 },
      organization: {
        collections: [folder, tag, saved('copies', 'all', { status: 'duplicate' })],
        assignments: { [archived]: { favorite: true, folder: 'f', tags: ['t'], archived: true } },
      },
      preferences: {
        view: 'list',
        imperial: false,
        home,
        titles: false,
        descriptions: false,
        stops: false,
        notifications: false,
        time: '09:00',
        ai: '',
        model: '',
        analyst: '',
        input_rate: null,
        output_rate: null,
        overpass: '',
        wikidata: '',
        agent: '',
      },
      policy: { enabled: false, revision: 0 },
      pairs: [
        { keeper: '1', copy: '2' },
        { keeper: '3', copy: '4' },
        { keeper: '5', copy: '6' },
      ],
    }
  }

  it.each(['1', '2'])(
    'drops both duplicate badges when %s is archived and rebuilds on an equal-count swap',
    (id) => {
      const first = project(snapshot(id))
      const second = project(snapshot('4'))
      for (const [lib, expected] of [
        [first, ['3', '4']],
        [second, ['1', '2']],
      ] as const) {
        expect(lib.active).toHaveLength(3)
        expect(lib.pairs).toHaveLength(1)
        expect(ids([lib.pairs[0].keeper, lib.pairs[0].copy])).toEqual(expected)
        expect(ids(lib.search(blank('copies')))).toEqual(expected)
        expect(ids(lib.search({ ...blank(), status: 'duplicate' }))).toEqual(expected)
        expect(lib.search({ ...blank('archive'), status: 'duplicate' })).toEqual([])
      }
      expect(first.search(blank('archive'))[0]).toMatchObject({
        id,
        favorite: true,
        folder: 'f',
        tags: ['t'],
      })
      expect(second.search(blank('archive'))[0].id).toBe('4')
    },
  )

  it('keeps selection by ID across a reorder and never reselects filtered, removed or newly visible rows', () => {
    const rows = [route('1'), route('2'), route('3')]
    const picked = intersect(['1', '2'], rows.slice().reverse())
    expect(picked).toEqual(['1', '2'])
    const narrowed = intersect(picked, rows.slice(1))
    expect(narrowed).toEqual(['2'])
    expect(intersect(narrowed, rows)).toEqual(['2'])
    expect(intersect(narrowed, [route('3'), route('4')])).toEqual([])
    expect(intersect([], rows)).toEqual([])
  })

  it('reattaches mid-job and rejects stale, repeated, misdirected and post-completion progress', () => {
    const last: Progress = {
      account: 'rider',
      job: 'new',
      sequence: 4,
      completed: 3,
      total: 10,
      finished: false,
    }
    expect(acceptProgress(last, null, 'rider')).toBe(true)
    expect(acceptProgress({ ...last, sequence: 0 }, null, 'rider')).toBe(false)
    expect(acceptProgress(last, null, 'other')).toBe(false)
    const next = { ...last, sequence: 5, completed: 4 }
    expect(acceptProgress(next, last, 'rider')).toBe(true)
    expect(acceptProgress(last, last, 'rider')).toBe(false)
    expect(acceptProgress(last, next, 'rider')).toBe(false)
    expect(acceptProgress({ ...next, account: 'other' }, last, 'rider')).toBe(false)
    expect(acceptProgress({ ...next, job: 'old' }, last, 'rider')).toBe(false)
    expect(acceptProgress({ ...next, job: 'old', sequence: 1 }, last, 'rider')).toBe(false)
    expect(acceptProgress(next, { ...last, finished: true }, 'rider')).toBe(false)
  })

  it('selects and totals all matches across 10,000 rows, then keeps only original matches after refresh', () => {
    const routes = Array.from({ length: 10_000 }, (_, i) =>
      route(String(i), {
        title: 'Route ' + (i % 8),
        sport: i % 2 ? 'Road' : 'Gravel',
        distance: i % 100,
        ascent: 500,
      }),
    )
    const query = { ...blank('gravel'), search: 'krakow', near: true }
    const before = indexLibrary(routes, [], home, [], false)
    const rows = before.search(query, 3)
    const selection = ids(rows)
    expect(selection).toHaveLength(2_500)
    expect(selection).toContain('9948')
    expect(rows.reduce((sum, r) => sum + r.distance, 0)).toBe(60_000)
    expect(rows.reduce((sum, r) => sum + r.ascent, 0)).toBe(1_250_000)

    const refreshed = routes.slice(1).reverse()
    refreshed.push(route('10000'))
    const after = indexLibrary(refreshed, [], home, [], false)
    const matches = after.search({ ...query, distance: 'lt30' }, 2)
    const retained = intersect(selection, matches)
    expect(matches).toHaveLength(1_500)
    expect(retained).toHaveLength(1_499)
    expect(retained).not.toContain('0')
    expect(retained).not.toContain('10000')
    expect(retained).toContain('9928')
    expect(retained).not.toContain('9930')
  })
})

it('refuses late pages after each query generation, revision and identical reissue', () => {
  const pager = pageWindow()
  const rows = [route('5'), route('4'), route('3')]
  const late = pager.bind(rows, 'A').page(0, 2)
  const smaller = pager.bind(rows.slice(1), 'A').page(0, 2)
  expect(pager.current(late.token)).toBe(false)
  const latest = pager.bind(rows, 'A').page(2, 9)
  expect(ids(latest.rows)).toEqual(['3'])
  expect(pager.current(smaller.token)).toBe(false)
  expect(pager.current(late.token)).toBe(false)
  expect(pager.current(latest.token)).toBe(true)
  pager.bind(rows, 'B')
  expect(pager.current(latest.token)).toBe(false)
})

it('recomputes pair filters and saved searches after exchanging archived IDs at equal counts', () => {
  const rows = [route('1'), route('2'), route('3')]
  const filters = [
    saved('duplicates', 'all', { status: 'duplicate' }),
    saved('backlog', 'all', { status: 'suggestion' }),
  ]
  for (const archived of ['3', '1', '2', '3']) {
    const s = {
      inventory: { routes: rows },
      preferences: { home: null, imperial: false },
      pairs: [{ copy: '2', keeper: '1' }],
      organization: {
        assignments: { [archived]: { archived: true, favorite: false, tags: [], folder: null } },
        collections: filters,
      },
    } as unknown as Snapshot
    const lib = project(s, { '1': {}, '2': {} } as unknown as Parameters<typeof project>[1])
    expect(ids(lib.search(blank('archive')))).toEqual([archived])
    expect(ids(lib.search(blank('duplicates')))).toEqual(archived === '3' ? ['1', '2'] : [])
    expect(ids(lib.search({ ...blank(), status: 'duplicate' }))).toEqual(archived === '3' ? ['1', '2'] : [])
    expect(ids(lib.search(blank('backlog')))).toEqual(['1', '2'].filter((id) => id !== archived))
    expect(lib.pairs).toHaveLength(archived === '3' ? 1 : 0)
  }
})
it('shows a protected rider title with independent deferred stop and description decisions across filters', () => {
  const s = {
    inventory: { routes: [route('1'), route('2')] },
    analyzed: [],
    preferences: { home: null, imperial: false },
    pairs: [{ copy: '2', keeper: '1' }],
    organization: { collections: [], assignments: {} },
  } as unknown as Snapshot
  const library = project(s, {
    '1': { description: 'Recorded climb', protection: 'Manual title' },
  } as unknown as Parameters<typeof project>[1])
  for (const status of ['protected', 'suggestion', 'duplicate', 'unanalyzed']) {
    expect(ids(library.search({ ...blank(), status }))).toContain('1')
  }
})
