import type { Home } from './types'
import { fold } from './library'

// Rounded city centres are a convenience. Local latitude/longitude entry works
// anywhere, including locations with no name or offline index entry.
const towns: [city: string, region: string, lat: number, lon: number, alias?: string][] = [
  ['Kraków', 'Małopolskie, Poland', 50.061, 19.937],
  ['Warszawa', 'Mazowieckie, Poland', 52.23, 21.012, 'Warsaw'],
  ['Gdańsk', 'Pomorskie, Poland', 54.352, 18.647],
  ['Łódź', 'Łódzkie, Poland', 51.76, 19.456],
  ['Poznań', 'Wielkopolskie, Poland', 52.406, 16.925],
  ['Wrocław', 'Dolnośląskie, Poland', 51.11, 17.032],
  ['Katowice', 'Śląskie, Poland', 50.26, 19.022],
  ['Wieliczka', 'Małopolskie, Poland', 49.982, 20.065],
  ['Zakopane', 'Małopolskie, Poland', 49.299, 19.95],
  ['Berlin', 'Germany', 52.52, 13.405],
  ['Amsterdam', 'Netherlands', 52.37, 4.895],
  ['Vienna', 'Austria', 48.21, 16.373, 'Wien'],
  ['Prague', 'Czechia', 50.076, 14.438, 'Praha'],
  ['Paris', 'Île-de-France, France', 48.857, 2.352],
  ['London', 'England, UK', 51.507, -0.128],
  ['London', 'Ontario, Canada', 42.984, -81.246],
  ['Portland', 'Oregon, USA', 45.515, -122.679],
  ['Portland', 'Maine, USA', 43.66, -70.257],
  ['San Francisco', 'California, USA', 37.775, -122.419],
  ['New York', 'New York, USA', 40.713, -74.006],
  ['Sydney', 'New South Wales, Australia', -33.869, 151.209],
]

export const places = towns.map(([name, region, lat, lon, alias]) => ({
  name,
  label: name + ', ' + region,
  lat,
  lon,
  alias,
}))

export function resolveHome(
  value: string,
  radius: number,
  saved: Home | null,
): { home: Home | null; error: string } {
  const name = value.trim()
  if (!name) return { home: null, error: '' }
  if (name === saved?.name) return { home: { ...saved, radius }, error: '' }
  const typed = fold(name)
  const matches = places.filter((place) =>
    [place.name, place.label, place.alias].some((v) => v && fold(v) === typed),
  )
  if (matches.length > 1) {
    return { home: null, error: 'Choose a region — ' + matches.map((m) => m.label).join(' or ') + '.' }
  }
  if (matches.length === 1) {
    const town = matches[0]
    const distinct = places.filter((t) => t.name === town.name).length === 1
    return {
      home: { name: distinct ? town.name : town.label, lat: town.lat, lon: town.lon, radius },
      error: '',
    }
  }
  if (/^[+-]?\d+(?:\.\d+)?\s*,\s*[+-]?\d+(?:\.\d+)?$/.test(name)) {
    const [lat, lon] = name.split(',').map(Number)
    if (Math.abs(lat) <= 90 && Math.abs(lon) <= 180 && name.length <= 120) {
      return { home: { name, lat, lon, radius }, error: '' }
    }
    return { home: null, error: 'Latitude must be within ±90° and longitude within ±180°.' }
  }
  return { home: null, error: 'Choose a known place or enter latitude, longitude.' }
}
