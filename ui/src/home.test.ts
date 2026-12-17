import { expect, test } from 'vitest'
import { resolveHome } from './home'

test('offline places fold Polish accents and keep the original spelling', () => {
  expect(resolveHome('KRakow', 20, null).home).toMatchObject({ name: 'Kraków', radius: 20 })
  expect(resolveHome('Lodz', 30, null).home?.name).toBe('Łódź')
  expect(resolveHome('Warsaw', 10, null).home?.name).toBe('Warszawa')
})

test('require an explicit region and reject unknown places', () => {
  expect(resolveHome('London', 50, null).error).toMatch(/England.*Ontario/)
  expect(resolveHome('London, Ontario, Canada', 5, null).home?.lat).toBeCloseTo(42.984)
  expect(resolveHome('Unknown', 50, null).home).toBeNull()
})

test('manual coordinates are private and clearing home is independent of the radius', () => {
  const saved = resolveHome('-33.25, 151.21', 5, null).home
  expect(saved).toMatchObject({ lat: -33.25, lon: 151.21, radius: 5 })
  expect(resolveHome(saved!.name, 50, saved).home?.radius).toBe(50)
  expect(resolveHome('', 10, saved)).toEqual({ home: null, error: '' })
  expect(resolveHome('0, 181', 20, null).error).toBeTruthy()
})
