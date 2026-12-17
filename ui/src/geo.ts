import type { Point, Route, Stop } from './types'

export type XY = { x: number; y: number }
export type Area = { left: number; top: number; right: number; bottom: number }
export function rectangle(a: XY, b: XY): Area {
  return {
    left: Math.min(a.x, b.x),
    right: Math.max(a.x, b.x),
    top: Math.min(a.y, b.y),
    bottom: Math.max(a.y, b.y),
  }
}

export function moveArea(area: Area, width: number, height: number, key: string, resize: boolean): Area {
  const { left, top, right, bottom } = area
  let dx = key === 'ArrowRight' ? 8 : key === 'ArrowLeft' ? -8 : 0
  let dy = key === 'ArrowDown' ? 8 : key === 'ArrowUp' ? -8 : 0
  dx = Math.min(width - right, Math.max(resize ? 8 - (right - left) : -left, dx))
  dy = Math.min(height - bottom, Math.max(resize ? 8 - (bottom - top) : -top, dy))
  return {
    left: resize ? left : left + dx,
    top: resize ? top : top + dy,
    right: right + dx,
    bottom: bottom + dy,
  }
}
type Coordinate = Pick<Point, 'lat' | 'lon'>
type Track = Pick<Route, 'segments'>
type Measured = { point: Point; km: number; start: boolean }

const rad = Math.PI / 180
const earthKm = 6371.0088
const wrap = (delta: number) => ((delta + 540) % 360) - 180
export const hasTrack = (track: Track) => track.segments.some((segment) => segment.length >= 2)

// Spherical Mercator keeps the track and local raster in the same coordinate
// system. Continue linearly past the tiled poles so polar tracks still render.
const limit = Math.atan(Math.sinh(Math.PI)) / rad
function mercator(lat: number) {
  const clipped = Math.min(limit, Math.max(-limit, lat))
  return Math.asinh(Math.tan(clipped * rad)) / rad + (lat - clipped) / Math.cos(limit * rad)
}

/** A common projection and centre scale for tracks crossing the date line. */
export function projection(tracks: Track[], width: number, height: number, inset: number) {
  let origin: number | undefined
  let south = Infinity,
    north = -Infinity,
    west = Infinity,
    east = -Infinity
  for (const track of tracks) {
    for (const segment of track.segments) {
      if (segment.length < 2) continue
      for (const point of segment) {
        origin ??= point.lon
        const lon = wrap(point.lon - origin)
        west = Math.min(west, lon)
        east = Math.max(east, lon)
        south = Math.min(south, point.lat)
        north = Math.max(north, point.lat)
      }
    }
  }
  const lat = origin === undefined ? 0 : (south + north) / 2
  const lon = origin === undefined ? 0 : origin + (west + east) / 2
  const kmLon = rad * earthKm * Math.cos(Math.min(limit, Math.abs(lat)) * rad)
  const centerY = origin === undefined ? 0 : (mercator(south) + mercator(north)) / 2
  const pxPerKm = Math.min(
    Math.max(1, width - 2 * inset) / Math.max(0.001, (east - west) * kmLon),
    Math.max(1, height - 2 * inset) / Math.max(0.001, (mercator(north) - mercator(south)) * kmLon),
  )
  function project(p: Coordinate): XY {
    return {
      x: width / 2 + wrap(p.lon - lon) * kmLon * pxPerKm,
      y: height / 2 - (mercator(p.lat) - centerY) * kmLon * pxPerKm,
    }
  }
  return { project, pxPerKm, lat, lon: wrap(lon), centerY, world: pxPerKm * kmLon * 360 }
}

export function rasterTiles(layout: ReturnType<typeof projection>, width: number, height: number) {
  const { world, lon, centerY } = layout
  const left = width / 2 - world * (0.5 + lon / 360)
  const top = height / 2 - world * (0.5 - centerY / 360)
  const tiles: { key: [number, number, number]; x: number; y: number; size: number }[] = []
  if (width <= 0 || height <= 0 || world <= 0) return tiles
  let zoom = Math.max(0, Math.min(24, Math.round(Math.log2(world / 256))))
  // A large display must not turn a resize into an unbounded IPC request.
  while (
    zoom > 0 &&
    (1 + Math.ceil((width / world) * 2 ** zoom)) * (1 + Math.ceil((height / world) * 2 ** zoom)) > 64
  )
    zoom--
  const n = 2 ** zoom
  const size = world / n
  for (let y = Math.max(0, Math.floor(-top / size)); y < Math.min(n, (height - top) / size); y++) {
    for (let x = Math.floor(-left / size); x < (width - left) / size; x++) {
      if (tiles.length >= 64) return tiles
      tiles.push({ key: [zoom, ((x % n) + n) % n, y], x: left + x * size, y: top + y * size, size })
    }
  }
  return tiles
}

export function trace(track: Track, project: (p: Coordinate) => XY) {
  let d = ''
  for (const segment of track.segments) {
    if (segment.length < 2) continue
    for (let i = 0; i < segment.length; i++) {
      const { x, y } = project(segment[i])
      d += (i ? 'L' : 'M') + x.toFixed(2) + ' ' + y.toFixed(2)
    }
  }
  return d
}

// Clip against both axes. Testing vertices alone misses rides that pass through the box.
export function intersects(a: XY, b: XY, area: Area) {
  let enter = 0,
    leave = 1
  for (const axis of ['x', 'y'] as const) {
    const min = axis === 'x' ? area.left : area.top
    const max = axis === 'x' ? area.right : area.bottom
    const delta = b[axis] - a[axis]
    if (!delta) {
      if (a[axis] < min || a[axis] > max) return false
      continue
    }
    const t0 = (min - a[axis]) / delta
    const t1 = (max - a[axis]) / delta
    enter = Math.max(enter, Math.min(t0, t1))
    leave = Math.min(leave, Math.max(t0, t1))
    if (enter > leave) return false
  }
  return true
}

export function crosses(track: Track, project: (p: Point) => XY, area: Area) {
  for (const segment of track.segments) {
    let prev: XY | undefined
    for (const point of segment) {
      const next = project(point)
      if (prev && intersects(prev, next, area)) return true
      prev = next
    }
  }
  return false
}

export function kmBetween(a: Coordinate, b: Coordinate) {
  const h =
    Math.sin(((b.lat - a.lat) * rad) / 2) ** 2 +
    Math.cos(a.lat * rad) * Math.cos(b.lat * rad) * Math.sin(((b.lon - a.lon) * rad) / 2) ** 2
  return 2 * earthKm * Math.asin(Math.sqrt(Math.min(1, h)))
}

/** Segment breaks carry no distance. Keyboard navigation can visit either end at a break. */
export function measure(track: Track) {
  const samples: Measured[] = []
  let km = 0
  for (const segment of track.segments) {
    if (segment.length < 2) continue
    for (let i = 0; i < segment.length; i++) {
      if (i) km += kmBetween(segment[i - 1], segment[i])
      samples.push({ point: segment[i], km, start: i === 0 })
    }
  }
  return { samples, km }
}

export function sampleIndex(samples: Measured[], km: number) {
  let left = 0,
    right = samples.length - 1
  if (right < 0) return -1
  if (km >= samples[right].km) return right
  while (left < right) {
    const mid = Math.floor((left + right) / 2)
    if (samples[mid].km < km) left = mid + 1
    else right = mid
  }
  return left > 0 && km - samples[left - 1].km < samples[left].km - km ? left - 1 : left
}

export function stopSamples(samples: Measured[], stops: Stop[]) {
  const result = new Map<number, string>()
  for (const stop of stops) {
    let index = -1,
      distance = Infinity
    samples.forEach(({ point }, i) => {
      const km = kmBetween(point, stop)
      if (km < distance) {
        index = i
        distance = km
      }
    })
    if (distance <= 0.01 && stop.name) {
      const previous = result.get(index)
      result.set(index, previous ? previous + ' · ' + stop.name : stop.name)
    }
  }
  return result
}

/** Both charts and the interactive cursor use these same normalized coordinates. */
export function elevation({ samples, km }: ReturnType<typeof measure>) {
  let low = Infinity,
    high = -Infinity
  for (const { point } of samples) {
    if (point.ele == null) continue
    low = Math.min(low, point.ele)
    high = Math.max(high, point.ele)
  }
  const x = (sample: Measured) => (km ? (sample.km / km) * 100 : 0)
  const y = ({ point }: Measured) =>
    point.ele == null ? null : low === high ? 50 : 95 - ((point.ele - low) * 90) / (high - low)
  const strokes: string[] = [],
    fills: string[] = []
  let path = '',
    first = '',
    last = ''
  function finish() {
    if (first !== last) {
      strokes.push(path)
      fills.push(path + 'L' + last + ' 100H' + first + 'Z')
    }
    first = last = path = ''
  }
  for (const sample of samples) {
    const altitude = y(sample)
    if (sample.start || altitude == null) finish()
    if (altitude == null) continue
    last = x(sample).toFixed(4)
    if (!path) first = last
    path += (path ? 'L' : 'M') + last + ' ' + altitude.toFixed(2)
  }
  finish()
  return { stroke: strokes.join(''), fill: fills.join(''), x, y }
}

export function distance(km: number, imperial: boolean) {
  return (imperial ? km / 1.609344 : km).toFixed(1) + (imperial ? ' mi' : ' km')
}

export function altitude(m: number, imperial: boolean) {
  return Math.round(imperial ? m / 0.3048 : m).toLocaleString('en-US') + (imperial ? ' ft' : ' m')
}

export function difference(route: Route, base: Route, imperial: boolean) {
  const km = route.distance - base.distance
  const m = route.ascent - base.ascent
  const length =
    km === 0 ? 'Same distance' : distance(Math.abs(km), imperial) + (km < 0 ? ' shorter' : ' longer')
  const climb = m === 0 ? 'Same ascent' : (m < 0 ? '−' : '+') + altitude(Math.abs(m), imperial) + ' ascent'
  return length + '\n' + climb
}

export function comparison(routes: Route[], hidden: ReadonlySet<string>, reference: string | null) {
  const visible = routes.filter((r) => hasTrack(r) && !hidden.has(r.id))
  const ref = visible.find((r) => r.id === reference) ?? visible[0]
  return { visible, ref }
}

export function lineStyle(index: number) {
  if (!index) return { color: 'var(--accent)', dash: '' }
  const palette = ['var(--pine)', 'var(--moss)', '#734d3c', '#564271']
  const dashes = ['', '10 9', '2 8', '12 6 2 6', '22 6']
  return { color: palette[(index - 1) % palette.length], dash: dashes[(index - 1) % dashes.length] }
}
