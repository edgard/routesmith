import { describe, expect, it } from 'vitest'
import type { Point, Route } from './types'
import {
  altitude,
  comparison,
  crosses,
  difference,
  distance,
  elevation,
  hasTrack,
  intersects,
  kmBetween,
  measure,
  moveArea,
  projection,
  rasterTiles,
  rectangle,
  sampleIndex,
  stopSamples,
  trace,
} from './geo'

const sample = (lon: number, lat = 0, ele: number | null = 10): Point => ({ lon, lat, ele })
const track = (...segments: Point[][]) => ({ segments })
const route = (id: string, km: number, ascent: number): Route => ({
  id,
  distance: km,
  ascent,
  title: id,
  segments: [[sample(0), sample(0.1)]],
  revision: '1',
  visibility: 'Private',
  description: '',
  place: '',
  sport: 'Gravel',
  stops: [],
  favorite: false,
  folder: null,
  tags: [],
  archived: false,
  status: '',
})

describe('Shared track projection', () => {
  it('aligns raster cells to tracks on both sides of the date line and caps each batch', () => {
    for (const [w, h] of [
      [1440, 412],
      [7680, 4320],
    ]) {
      const rides = [track([sample(179.99, 51), sample(-179.99, 51.01)])]
      const layout = projection(rides, w, h, 34)
      const cells = rasterTiles(layout, w, h)
      expect(cells.length).toBeLessThanOrEqual(64)
      for (const p of rides[0].segments[0]) {
        const v = layout.project(p)
        const tile = cells.find((c) => v.x >= c.x && v.x < c.x + c.size && v.y >= c.y && v.y < c.y + c.size)!
        const [z, x, y] = tile.key
        expect(x + (v.x - tile.x) / tile.size).toBeCloseTo(((p.lon + 180) / 360) * 2 ** z)
        expect(y + (v.y - tile.y) / tile.size).toBeCloseTo(
          ((1 - Math.asinh(Math.tan((p.lat * Math.PI) / 180)) / Math.PI) / 2) * 2 ** z,
        )
      }
    }
  })
  it('scales both axes equally and keeps the same geographic point under the overlay when resized', () => {
    const a = sample(-0.2, 0),
      b = sample(0, 0.2),
      c = sample(0, -0.2)
    for (const [width, height] of [
      [1120, 412],
      [1024, 295],
      [1512, 920],
    ]) {
      const { project } = projection([track([a, b]), track([b, c])], width, height, 24)
      expect(project(a).y).toBeCloseTo(height / 2)
      expect(project(b).y).toBeCloseTo(24)
      expect(project(c).y).toBeCloseTo(height - 24)
      expect(project(b).x - project(a).x).toBeCloseTo(project(a).y - project(b).y)
    }
  })

  it('uses the short span for a track through the date line', () => {
    const a = sample(179.99),
      b = sample(-179.99)
    const { project } = projection([track([a, b])], 800, 400, 24)
    expect(kmBetween(a, b)).toBeCloseTo(2.224, 3)
    expect(project(a).x).toBeCloseTo(24)
    expect(project(b).x).toBeCloseTo(776)
  })

  it('keeps a disconnected single point out of the viewport, distance cursor and annotations', () => {
    const start = sample(0),
      isolated = sample(10),
      end = sample(0.1)
    const source = track([isolated], [start, end])
    const layout = projection([source], 800, 400, 24)
    expect(layout.project(start).x).toBeCloseTo(24)
    expect(layout.project(end).x).toBeCloseTo(776)
    const { samples } = measure(source)
    expect(samples.map((s) => s.point)).toEqual([start, end])
    expect(
      stopSamples(samples, [
        { ...isolated, name: 'Outside' },
        { ...end, name: 'Church' },
        { ...end, name: 'Well' },
      ]),
    ).toEqual(new Map([[1, 'Church · Well']]))
  })

  it('does not draw a line for singleton points, between segments or across missing elevation', () => {
    const one = [sample(0), sample(0.1), sample(0.2, 0, null), sample(0.3), sample(0.4)]
    const many = [sample(0.8), sample(0.9)]
    const t = track(one, [sample(0.6)], many)
    expect(hasTrack(track([sample(0)]))).toBe(false)
    expect(trace(t, projection([t], 90, 40, 4).project).match(/M/g)).toHaveLength(2)
    const chart = elevation(measure(t))
    expect(chart.stroke.match(/M/g)).toHaveLength(3)
    expect(chart.fill.match(/Z/g)).toHaveLength(3)
    expect(chart.y(measure(t).samples[2])).toBeNull()
    expect(elevation(measure(track([sample(0), sample(1, 0, null)]))).stroke).toBe('')
    expect(elevation(measure(track([]))).stroke).toBe('')
  })
})

describe('Geographic selection', () => {
  const box = rectangle({ x: 8, y: 8 }, { x: 4, y: 4 })
  const project = (point: Point) => ({ x: point.lon, y: point.lat })

  it('includes horizontal, vertical, reverse, boundary and grazing crossings', () => {
    expect(box).toEqual({ left: 4, top: 4, right: 8, bottom: 8 })
    expect(crosses(track([sample(10, 6), sample(2, 6)]), project, box)).toBe(true)
    expect(crosses(track([sample(8, 0), sample(8, 9)]), project, box)).toBe(true)
    expect(crosses(track([sample(0, 8), sample(8, 0)]), project, box)).toBe(true)
    expect(crosses(track([sample(5, 5), sample(5, 5)]), project, box)).toBe(true)
    expect(intersects({ x: 0, y: 0 }, { x: 9, y: 9 }, box)).toBe(true)
  })

  it('excludes disjoint and near tracks, even when their combined envelope crosses the box', () => {
    expect(crosses(track([sample(0, 7), sample(7, 0)]), project, box)).toBe(false)
    expect(crosses(track([sample(0, 6), sample(2, 6)], [sample(9, 6), sample(12, 6)]), project, box)).toBe(
      false,
    )
  })

  it('bounds keyboard movement and resize within the same coordinate system', () => {
    const current = rectangle({ x: 3, y: 7 }, { x: 25, y: 19 })
    expect(moveArea(current, 30, 30, 'ArrowRight', false)).toEqual({ left: 8, right: 30, top: 7, bottom: 19 })
    expect(moveArea(current, 30, 30, 'ArrowUp', false)).toEqual({ left: 3, right: 25, top: 0, bottom: 12 })
    expect(moveArea(current, 30, 30, 'ArrowUp', true)).toEqual({ left: 3, right: 25, top: 7, bottom: 15 })
  })
})

describe('Inspection and comparison', () => {
  it('measures recorded legs, never the gap, and indexes an exact stop and both endpoints', () => {
    const source = track([sample(0), sample(0.01)], [sample(3), sample(3.02)])
    const { samples, km } = measure(source)
    expect(samples[1].km).toEqual(samples[2].km)
    expect(km).toBeCloseTo(3.336, 3)
    expect(sampleIndex(samples, 0)).toEqual(0)
    expect(sampleIndex(samples, km * 0.9)).toEqual(3)
    expect(sampleIndex(samples, km)).toEqual(3)
    expect(sampleIndex([], 0)).toBe(-1)
    expect(
      stopSamples(samples, [
        { lat: 0, lon: 3, name: 'Summit' },
        { lat: 4, lon: 5, name: 'Off track' },
      ]),
    ).toEqual(new Map([[2, 'Summit']]))
  })

  it('respects the matching order and explicit reference, independent of the hidden set', () => {
    const a = route('a', 12, 200),
      b = route('b', 14, 255),
      c = route('c', 16, 300)
    const ordered = [c, a, b]
    expect(comparison(ordered, new Set(), 'a').visible).toEqual(ordered)
    expect(comparison(ordered, new Set(), 'a').ref).toBe(a)
    expect(comparison(ordered, new Set(['a']), 'a').ref).toBe(c)
    expect(comparison(ordered, new Set(), 'outside').ref).toBe(c)
    expect(comparison(ordered, new Set(['a', 'b', 'c']), null).ref).toBeUndefined()
    expect(comparison([{ ...a, segments: [] }, b], new Set(), 'a').ref).toBe(b)
  })

  it('converts only the final differences and makes ties explicit', () => {
    expect(distance(1.609344, true)).toEqual('1.0 mi')
    expect(altitude(304.8, true)).toEqual('1,000 ft')
    const a = route('a', 15, 24),
      b = route('b', 10, 30)
    expect(difference(a, b, false)).toEqual('5.0 km longer\n−6 m ascent')
    expect(difference(b, a, true)).toEqual('3.1 mi shorter\n+20 ft ascent')
    expect(difference(a, a, false)).toEqual('Same distance\nSame ascent')
  })
})
