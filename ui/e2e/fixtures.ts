import { installOperations } from './operations'
import { expect, type Page } from '@playwright/test'
import path from 'node:path'
import { readFileSync } from 'node:fs'
// Exercise the built, offline webview. Mock only host IPC, never a service endpoint.
type Track = { lat: number; lon: number; ele: number }[]
export async function start(page: Page, welcome = false, mode = '', tracks: Track[] = []) {
  const unexpected: string[] = []
  page.on('pageerror', (e) => unexpected.push(e.message))
  await page.route('**/*', async (r) => {
    const url = new URL(r.request().url())
    if (url.origin !== 'http://desktop.local') {
      unexpected.push(url.origin)
      return r.abort()
    }
    const filename = url.pathname === '/' ? 'index.html' : url.pathname.slice(1)
    return r.fulfill({ path: path.resolve(process.env.ROUTESMITH_DIST || 'dist', filename) })
  })
  await page.addInitScript(installOperations)
  await page.addInitScript(
    ({ welcome, mode, tile, tracks }) => {
      const titles = [
        'River meadows',
        'Limestone valley',
        'Forest lanes',
        'Lakeside gravel',
        'Southern hills',
        'Quarry circuit',
        'Meadows copy',
        'Woodland ridge',
        'Orchard roads',
        'Old town loop',
        'Mountain pass',
      ]
      const routes = titles.map((title, i) => ({
        id: String(1000 - i),
        title,
        revision: '1',
        distance: [43.7, 58.5, 62.6, 32.1, 48.6, 19.8, 43.7, 36.1, 81.2, 14.7, 18.1][i],
        ascent: [319, 716, 192, 259, 641, 129, 319, 498, 1019, 101, 940][i],
        sport: [2, 3, 7].includes(i) ? 'Gravel' : 'Road cycling',
        place: [
          'Tyniec',
          'Ojców',
          'Niepołomice',
          'Kryspinów',
          'Wieliczka',
          'Zakrzówek',
          'Tyniec',
          'Bielany',
          'Lanckorona',
          'Kraków',
          'Tatry',
        ][i],
        description: '',
        visibility: 'Private',
        stops: [],
        segments: [
          Array.from({ length: 61 }, (_, p) => {
            const k = i === 6 ? 0 : i,
              t = (p / 60) * 2 * Math.PI
            return {
              lat: 50.05 + 0.05 * Math.cos(t) + 0.01 * Math.sin((3 + k) * t) + k * 0.021,
              lon: 19.92 + 0.1 * Math.sin(t) + 0.02 * Math.cos(4 * t + k),
              ele: 150 + 80 * Math.sin(5 * t + k) + 15 * Math.cos(9 * t),
            }
          }),
        ],
      }))
      const assignments = Object.fromEntries(
        routes.map((r, i) => [
          r.id,
          {
            favorite: [0, 2, 5].includes(i),
            archived: i >= 9,
            folder: [0, 3, 5, 7].includes(i) ? 'city' : [1, 2, 4].includes(i) ? 'day' : null,
            tags: [0, 2].includes(i)
              ? ['scenic']
              : [3, 5].includes(i)
                ? ['cafe']
                : [1, 4, 7].includes(i)
                  ? ['train']
                  : [],
          },
        ]),
      )
      const collections = [
        ['city', 'Kraków', 'folder'],
        ['day', 'Day trips', 'folder'],
        ['scenic', 'Scenic', 'tag'],
        ['train', 'Training', 'tag'],
        ['cafe', 'Café stop', 'tag'],
      ].map(([id, name, kind]) => ({ id, name, kind, query: null }))
      const snapshot = {
        account: '990001',
        version: 'a',
        synthetic: false,
        inventory: { refreshed: 1700000000000, routes },
        organization: { collections, assignments },
        preferences: {
          view: 'list',
          imperial: false,
          home: null,
          titles: true,
          descriptions: true,
          stops: true,
          notifications: true,
          time: '08:00',
          ai: 'https://example.org/v1',
          model: 'test',
          analyst: '',
          input_rate: null,
          output_rate: null,
          overpass: 'https://example.org/o',
          wikidata: 'https://example.org/w',
          agent: 'App',
        },
        policy: { enabled: false, revision: 0 },
        history: [],
        data: 'private',
        cache: 'downloads',
        bytes: 4096,
        pairs: [{ keeper: '1000', copy: '994' }],
      }
      if (mode === 'three-copies') {
        Object.assign(routes[7], { ...routes[0], id: '993', title: 'Meadows copy', description: 'Private note' })
        snapshot.pairs.push({ keeper: '1000', copy: '993' })
      }
      if (mode === 'large') {
        const source = routes.slice()
        routes.splice(
          0,
          routes.length,
          ...Array.from({ length: 10000 }, (_, i) => {
            const base = source[i % source.length]
            const id = String(100000 + i)
            assignments[id] = { favorite: false, archived: false, tags: [], folder: null }
            return {
              ...base,
              id,
              title: 'Route ' + String(i).padStart(4, '0'),
              segments: [
                base.segments[0].filter((_, j) => j % 5 === 0).map((p) => ({ ...p, lon: p.lon + i / 5000 })),
              ],
            }
          }),
        )
        snapshot.pairs = []
      }
      if (mode.startsWith('offline-map'))
        Object.assign(snapshot.preferences, { map_path: '/local/atlas.mbtiles' })
      if (mode === 'empty' || mode === 'empty-offline') {
        snapshot.inventory.routes = []
        snapshot.pairs = []
      }
      const failures: Record<string, string> = {
        offline: 'Komoot is unavailable. Check your connection and try again.',
        expired: 'Komoot could not verify your account. Sign in again.',
        unverified: 'Komoot could not verify the track against the GPX export. Refresh and retry.',
      }
      let failure = failures[mode.replace(/^(first|empty)-/, '')]
      let missingInventory = mode.startsWith('first-')
      let missingUndo = mode === 'missing-undo'
      if (missingUndo) {
        const { id, title } = routes[8]
        Object.assign(snapshot, {
          history: [
            {
              id: 'run',
              source: 'Review',
              status: 'completed',
              checked: 1,
              updated: 1,
              archived: 0,
              pairs: 0,
              at: snapshot.inventory.refreshed,
              changes: [
                {
                  id,
                  title,
                  field: 'title',
                  before: 'Old',
                  after: title,
                  status: 'applied',
                  restorable: true,
                },
              ],
            },
          ],
        })
      }
      if (mode === 'long') {
        routes[0].title = 'Long route ' + 'ő'.repeat(170)
        routes[0].segments = []
      }
      const maintenance = mode === 'review' || mode === 'signed-in'
      if (maintenance) {
        snapshot.synthetic = mode === 'review'
        Object.assign(snapshot, {
          schedule: {
            available: true,
            enabled: false,
            state: 'off',
            time: '08:00',
            message: 'No job requested',
          },
        })
        // Use the fixture's geometry for both the profile and proposed text.
        for (const [i, track] of tracks.entries()) routes[i].segments = [track]
        const rad = Math.PI / 180
        for (const r of routes) {
          const track = r.segments[0]
          let length = 0,
            gain = 0
          for (let index = 1; index < track.length; index++) {
            const a = track[index - 1],
              b = track[index]
            const h =
              Math.sin(((b.lat - a.lat) * rad) / 2) ** 2 +
              Math.cos(a.lat * rad) * Math.cos(b.lat * rad) * Math.sin(((b.lon - a.lon) * rad) / 2) ** 2
            length += 12742.0176 * Math.asin(Math.sqrt(h))
            gain += Math.max(0, b.ele - a.ele)
          }
          r.distance = Number(length.toFixed(1))
          r.ascent = Math.round(gain)
        }
      }
      if (mode === 'maps') {
        const r = routes[0]
        ;(r.stops as any[]).push({ ...r.segments[0][15], name: 'Abbey' })
        ;(r.segments[0][2] as any).ele = null
        routes[8].segments = []
      }
      const providers = new Set<string>()
      if (mode === 'signed-in') providers.add(snapshot.preferences.ai)
      if (mode === 'settings' && sessionStorage.prefs) snapshot.preferences = JSON.parse(sessionStorage.prefs)
      let progressHandler: (event: unknown) => void = () => {}
      const state = {
        account: snapshot.account,
        job: 'inflight',
        sequence: 1,
        completed: 3,
        total: 9,
        finished: false,
        failed: false,
      }
      Object.assign(window, {
        __TAURI_INTERNALS__: {
          metadata: { currentWindow: { label: 'main' } },
          transformCallback: (cb: typeof progressHandler) => {
            progressHandler = cb
            return 1
          },
          invoke: async (cmd: string, { action: a, event }: any) => {
            if (cmd === 'plugin:event|listen' && event === 'tauri://close-requested') {
              const close = progressHandler
              window.addEventListener('test-close', () => close({ event, payload: null, id: 1 }))
            }
            if (cmd === 'plugin:window|destroy') {
              document.body.dataset.closed = 'true'
              return
            }
            if (cmd.startsWith('plugin:event|')) return 1
            if (cmd !== 'request') throw new Error('unexpected command')
            if (a.type === 'tiles') {
              document.body.dataset.tiles = String(a.keys.length)
              if (
                !mode.startsWith('offline-map') ||
                a.scope.account !== snapshot.account ||
                a.scope.version !== snapshot.version
              )
                throw 'wrong map scope'
              if (mode === 'offline-map-corrupt') throw 'Invalid package'
              return {
                credit: '© Local atlas',
                images: a.keys.map((_: unknown, i: number) =>
                  i || mode === 'offline-map-empty' ? null : 'data:image/png;base64,' + tile,
                ),
              }
            }
            if (a.type === 'stamp') return document.body?.dataset.switchAccount || 'local-A'
            if (a.type === 'connect' && welcome && mode === 'signed-in') {
              window.testRequests.push({ type: a.type, previous: a.previous })
              welcome = false
              return
            }
            if (a.type === 'announceCounts') {
              window.testRequests.push(structuredClone(a))
              if (mode === 'native-counts-failed') throw 'Announcement unavailable'
              return
            }
            if (a.type === 'open') {
              if (mode === 'another-window' && document.body?.dataset.switchAccount === 'signed-out')
                return { snapshot: null, synthetic: false }
              if (mode === 'another-window') Object.assign(snapshot, { stamp: 'local-A' })
              const s = structuredClone(snapshot)
              if (missingUndo) s.inventory.routes[8].segments = []
              if (missingInventory) {
                Object.assign(s.inventory, { refreshed: null, routes: [] })
                s.pairs = []
              }
              s.pairs = s.pairs.filter(
                (p) => !assignments[p.keeper]?.archived && !assignments[p.copy]?.archived,
              )
              return {
                snapshot: welcome ? null : s,
                synthetic: s.synthetic,
                ...(mode.startsWith('native-counts') && { nativeCounts: true }),
              }
            }
            if (
              a.type === 'map' ||
              (maintenance &&
                [
                  'analyze',
                  'auto',
                  'apply',
                  'remove',
                  'restore',
                  'resolve',
                  'schedule',
                  'stop',
                  'cancel',
                  'confirm',
                ].includes(a.type) &&
                a.token !== 'grant-token')
            ) {
              return window.testOperation(
                snapshot as unknown as import('../src/types').Snapshot,
                a,
                progressHandler,
              )
            }
            if (a.type === 'grant')
              return { token: 'grant-token', message: 'Permanent removal for account ' + snapshot.account }
            if (a.type === 'cancel') return
            if (a.type === 'confirm' && a.token === 'grant-token') {
              snapshot.policy.enabled = true
              snapshot.policy.revision++
              return 'Permission saved'
            }
            if (a.type === 'revoke') {
              snapshot.policy.enabled = false
              snapshot.policy.revision++
              return
            }
            if (a.type === 'progress') return mode === 'attach' ? state : null
            if (a.type === 'provider') {
              const target = a.provider === 'ai' ? snapshot.preferences.ai : 'nextgis'
              if (a.change) {
                if (a.key) providers.add(target)
                else providers.delete(target)
              }
              return providers.has(target)
            }
            if (a.type === 'clear') {
              snapshot.bytes = 0
              snapshot.inventory.routes = []
              snapshot.pairs = []
              return
            }
            if (a.type === 'refresh') {
              if (mode === 'signed-in') window.testRequests.push(structuredClone(a))
              if (failure) {
                const reason = failure
                failure = ''
                throw reason
              }
              missingInventory = false
              missingUndo = false
              if (mode === 'stale') {
                progressHandler({ payload: [a.nonce + 1, { ...state, job: 'old', completed: 7 }] })
                progressHandler({ payload: [a.nonce, state] })
                progressHandler({ payload: [a.nonce, { ...state, completed: 1 }] })
                await new Promise<void>((resolve) =>
                  window.addEventListener('test-done', () => resolve(), { once: true }),
                )
              }
              return
            }
            if (a.type === 'preferences') {
              if (mode === 'saving')
                await new Promise<void>((resolve) =>
                  window.addEventListener('preferences-ready', () => resolve(), { once: true }),
                )
              snapshot.preferences = JSON.parse(JSON.stringify(a.prefs))
              if (mode === 'settings') sessionStorage.prefs = JSON.stringify(a.prefs)
              return
            }
            if (a.type === 'edit') {
              const e = a.edit
              if (e.type === 'favorite') assignments[e.id].favorite = e.value
              if (e.type === 'archive') for (const id of e.ids) assignments[id].archived = e.value
              if (e.type === 'move') for (const id of e.ids) assignments[id].folder = e.folder
              if (e.type === 'tag')
                for (const id of e.ids) {
                  const set = new Set(assignments[id].tags)
                  if (e.add) set.add(e.tag)
                  else set.delete(e.tag)
                  assignments[id].tags = [...set]
                }
              if (e.type === 'create')
                collections.push({ ...JSON.parse(JSON.stringify(e)), id: 'item-' + collections.length })
              if (e.type === 'change')
                Object.assign(
                  collections.find((c) => c.id === e.id)!,
                  JSON.parse(JSON.stringify(e)),
                )
              if (e.type === 'delete')
                collections.splice(
                  collections.findIndex((c) => c.id === e.id),
                  1,
                )
              return
            }
            throw new Error('unexpected request ' + a.type)
          },
        },
      })
    },
    { welcome, mode, tracks, tile: readFileSync('src-tauri/icons/32x32.png').toString('base64') },
  )
  await page.goto('http://desktop.local/')
  await page.evaluate(() => document.fonts.ready)
  expect(unexpected).toEqual([])
}
