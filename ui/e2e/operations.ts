import type { Entry, Snapshot, Suggestion, Change } from '../src/types'
import type { Plan } from '../src/bridge'

declare global {
  interface Window {
    testOperation: (
      snapshot: Snapshot,
      action: Record<string, any>,
      progress: (event: unknown) => void,
    ) => Promise<unknown>
    testRequests: Record<string, any>[]
    testOutcome?: 'paused' | 'unresolved' | 'hold' | 'empty' | 'failed' | 'stale' | 'changed' | 'limited'
  }
}

// Installed only in the isolated Playwright context. The tests exercise the
// renderer's command protocol against an in-memory implementation of the host.
export function installOperations() {
  window.testRequests = []
  let sequence = 1
  let pending: { token: string; action: Plan } | null = null
  window.testOperation = async (s, a, progress) => {
    window.testRequests.push(structuredClone(a))
    const { routes } = s.inventory
    const config = s.preferences
    if (a.type === 'map') return '/private/maps/local.mbtiles'
    if (a.type === 'schedule') {
      s.schedule = {
        available: true,
        enabled: a.enabled,
        state: a.enabled ? 'on' : 'off',
        time: config.time,
        message: a.enabled ? 'Registered' : 'No job requested',
        next: a.enabled ? '2026-12-17 ' + config.time : null,
        latest: null,
        revision: '2',
        account: s.account,
      }
      return
    }
    if (a.type === 'stop') {
      window.dispatchEvent(new Event('finish-test-operation'))
      return
    }
    if (a.type === 'cancel') {
      pending = null
      return
    }
    if (['apply', 'remove', 'restore'].includes(a.type)) {
      const token = 'preview-' + sequence++
      pending = { token, action: a as Plan }
      return {
        token,
        message:
          'Account ' +
          s.account +
          ' · ' +
          (a.type === 'remove'
            ? 'Keep ' +
              a.keeper +
              ' and permanently remove ' +
              routes.find((r) => r.id === a.copy)?.title +
              ' (' +
              a.copy +
              ')'
            : a.fields.join(', ')),
      }
    }
    const outcome = window.testOutcome
    window.testOutcome = undefined
    const run: Entry = {
      id: 'run-' + sequence++,
      at: 1700000000000 + sequence * 1000,
      source: 'Full Auto',
      checked: 9,
      archived: 2,
      pairs: s.pairs.length,
      status: 'completed',
      updated: 0,
      deleted: 0,
      changes: [],
      parent: null,
      requests: 0,
      cost: null,
      deferred: 0,
      proposed: 0,
      message: '',
      input_tokens: 0,
      output_tokens: 0,
    }
    const records = (s.suggestions ??= {})
    if (a.type === 'analyze' || a.type === 'auto') {
      run.source = a.type === 'analyze' ? 'Analysis' : 'Full Auto'
      if (outcome === 'hold') {
        progress({
          payload: [
            a.nonce,
            {
              job: 'current',
              account: s.account,
              sequence: 1,
              phase: 'Checking tracks',
              completed: 3,
              total: 9,
              verified: 1,
              finished: false,
            },
          ],
        })
        await new Promise<void>((resolve) =>
          window.addEventListener('finish-test-operation', () => resolve(), { once: true }),
        )
        run.status = 'stopped'
        run.checked = 3
      } else if (outcome === 'failed') {
        run.status = 'failed'
        run.message = 'Provider unavailable'
        run.deferred = 4
        run.requests = 2
      } else if (outcome === 'limited') {
        run.deferred = 1
        run.gaps = { '1000': ['Title · missing landmarks', 'Stops · insufficient map coverage'] }
        run.requests = 3
        run.cost = 0.005
        run.input_tokens = 525
        run.output_tokens = 176
      } else if (outcome === 'empty') {
        s.pairs = []
        run.status = 'unchanged'
        run.pairs = 0
      } else if (a.type === 'analyze') {
        let active = 0
        for (const route of routes.slice(0, 8)) {
          if (route.id === '994' || s.organization.assignments[route.id]?.archived) continue
          const protection = active === 5 ? 'Manual title' : active === 6 ? 'Restored title' : null
          active++
          const peak = route.segments[0].reduce((x, y) => ((x.ele ?? 0) >= (y.ele ?? 0) ? x : y))
          const height = (m: number) =>
            config.imperial ? Math.round(m / 0.3048) + ' ft' : Math.round(m) + ' m'
          const length = config.imperial
            ? (route.distance / 1.609344).toFixed(1) + ' mi'
            : route.distance + ' km'
          const label = 'High point · ' + height(peak.ele ?? 0)
          records[route.id] = {
            title: protection ? null : route.place + ' · ' + route.title,
            alternate: protection ? null : route.title + ' via ' + route.place,
            description: protection ? null : length + ' with ' + height(route.ascent) + ' of climbing.',
            stop: protection ? null : label,
            protection,
            waypoint: protection ? null : { ...peak, name: label },
            reason: 'Generated from recorded tracks.',
          } satisfies Suggestion
        }
        run.proposed = 5
        s.analyzed = routes.slice(0, 9).map((r) => r.id)
      } else {
        run.status = 'unchanged'
      }
    } else if (a.type === 'confirm') {
      if (!pending || pending.token !== a.token) throw 'Missing single-use confirmation.'
      const plan = pending.action
      pending = null
      if (outcome === 'stale') throw 'This proposal changed. Review it again.'
      if (plan.type === 'apply') {
        const route = routes.find((item) => item.id === plan.id)!
        const item = records[route.id]
        run.source = 'Review'
        run.checked = 1
        run.updated = 1
        if (outcome === 'unresolved') {
          run.status = 'unresolved'
          run.updated = 0
          run.changes = plan.fields.map((field) => ({
            id: route.id,
            title: route.title,
            field,
            before: route.title,
            after: '',
            status: 'pending',
            restorable: false,
          }))
          s.history.unshift(run)
          return structuredClone(run)
        }
        for (const field of plan.fields) {
          const key = field === 'stops' ? 'stop' : field
          const value = field === 'title' && plan.alternate ? item.alternate : item[key]
          if (!value) throw 'Repeat submission'
          const before = field === 'stops' ? route.stops.map((stop) => stop.name).join(', ') : route[field]
          run.changes.push({
            id: route.id,
            title: route.title,
            field,
            before,
            after: value,
            status: 'applied',
            restorable: true,
          })
          if (field === 'stops') route.stops.push(item.waypoint!)
          else route[field] = value
          item[key] = null
        }
        if (outcome === 'changed') item.description = 'Revised summary for ' + route.title
        if (!item.title && !item.description && !item.stop) delete records[route.id]
        route.revision = run.id
      } else if (plan.type === 'remove') {
        run.source = 'Duplicates'
        run.checked = 2
        run.deleted = 1
        const removed = routes.find((r) => r.id === plan.copy)!
        run.changes = [
          {
            id: plan.copy,
            title: removed.title,
            field: 'deletion',
            before: removed.title,
            after: 'Deleted',
            status: 'applied',
            restorable: false,
          },
        ]
        s.inventory.routes = routes.filter((r) => r.id !== plan.copy)
        s.pairs = s.pairs.filter((p) => p.copy !== plan.copy)
      } else {
        const source = s.history.find((r) => r.id === plan.run)!
        run.source = 'Restore'
        run.parent = source.parent || source.id
        const affected = source.changes.filter(
          (change) =>
            change.field !== 'deletion' && plan.fields.includes(change.field) && plan.ids.includes(change.id),
        )
        run.changes = affected.map((c): Change => ({
          ...c,
          before: c.after,
          after: c.before,
          restorable: false,
          status: outcome === 'unresolved' ? 'pending' : outcome === 'paused' ? 'prepared' : 'applied',
        }))
        if (outcome === 'paused' || outcome === 'unresolved') run.status = outcome
        else {
          run.updated = new Set(affected.map((item) => item.id)).size
          for (const row of affected) {
            row.restorable = false
            row.status = 'restored'
          }
        }
        if (plan.resume) source.status = 'completed'
      }
    } else if (a.type === 'resolve') {
      const target = s.history.find((r) => r.id === a.run)!
      target.status = a.end ? 'stopped' : 'paused'
      for (const row of target.changes) {
        row.status = a.end ? 'skipped' : 'prepared'
        if (a.end) row.after = ''
      }
      return structuredClone(target)
    } else throw 'Unexpected operation ' + a.type
    s.history.unshift(run)
    return structuredClone(run)
  }
}
