import { readFileSync } from 'node:fs'
import { Resvg } from '@resvg/resvg-js'
import { describe, expect, it } from 'vitest'

describe('desktop mark', () => {
  const svg = readFileSync(new URL('../../src-tauri/icon.svg', import.meta.url))
  it.each([16, 24])('keeps the mark and a transparent corner at %i pixels', (width) => {
    // The mark contains only paths and shapes. Skip scanning the host's font library.
    const rendered = new Resvg(svg, {
      font: { loadSystemFonts: false },
      fitTo: { mode: 'width', value: width },
    }).render()
    expect(rendered.width).toEqual(width)
    expect(rendered.height).toEqual(width)
    const pixels = rendered.pixels
    expect(pixels[3]).toBe(0)
    let yellow = 0,
      green = 0
    for (let i = 0; i < pixels.length; i += 4) {
      if (pixels[i] > 150 && pixels[i + 1] > 130 && pixels[i + 2] < 100) yellow++
      if (pixels[i] < 30 && pixels[i + 1] > 40 && pixels[i + 2] > 35) green++
    }
    expect(yellow).toBeGreaterThan(width)
    expect(green).toBeGreaterThan((width * width) / 3)
  })
})
