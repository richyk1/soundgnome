#!/usr/bin/env node
// Draws the logo and the README banner from the pixel mark in src/lib/brand-mark.js,
// for light and dark pages. Everything is pixels, so no font has to load on GitHub.

import fs from 'node:fs/promises'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { MARK_HEIGHT, MARK_ROWS, MARK_WIDTH } from '../src/lib/brand-mark.js'

const out = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../../.github/assets')

const THEMES = {
  dark: { h: '#a86af4', b: '#fafafa', n: '#f4644a', ground: '#0a0a0a', edge: '#262626' },
  light: { h: '#7a35d6', b: '#171717', n: '#c93a22', ground: '#fafafa', edge: '#e4e4e4' },
}

// Two pixels per stroke. Baseline at row 10; "g" goes below it.
const LETTERS = {
  s: ['......', '.#####', '##....', '##....', '.####.', '....##', '....##', '#####.'],
  o: ['......', '.####.', '##..##', '##..##', '##..##', '##..##', '##..##', '.####.'],
  u: ['......', '##..##', '##..##', '##..##', '##..##', '##..##', '##..##', '.#####'],
  n: ['......', '#####.', '##..##', '##..##', '##..##', '##..##', '##..##', '##..##'],
  d: ['....##', '....##', '....##', '.#####', '##..##', '##..##', '##..##', '##..##', '##..##', '.#####'],
  g: ['......', '.#####', '##..##', '##..##', '##..##', '##..##', '##..##', '.#####', '....##', '#####.'],
  m: ['..........', '#########.', '##..##..##', '##..##..##', '##..##..##', '##..##..##', '##..##..##', '##..##..##'],
  e: ['......', '.####.', '##..##', '##..##', '######', '##....', '##....', '.#####'],
}

/** Pixels as [x, y, colour]; `y` is the row of the baseline. */
function word(text, x, y, colour) {
  const pixels = []
  for (const letter of text) {
    const rows = LETTERS[letter]
    // "d" starts higher and "g" ends lower than the rest.
    const top = y - (letter === 'd' ? 9 : 7)
    rows.forEach((row, r) => [...row].forEach((c, i) => c === '#' && pixels.push([x + i, top + r, colour])))
    x += rows[0].length + 2
  }
  return { pixels, end: x - 2 }
}

const mark = (x, y) =>
  MARK_ROWS.flatMap((row, r) => [...row].flatMap((c, i) => (c === '.' ? [] : [[x + i, y + r, c]])))

/** One path per colour, horizontal runs merged. */
function paths(pixels, theme) {
  const byColour = Map.groupBy(pixels, ([, , colour]) => colour)
  return [...byColour]
    .map(([colour, list]) => {
      list.sort((a, b) => a[1] - b[1] || a[0] - b[0])
      let d = ''
      for (let i = 0; i < list.length; ) {
        let j = i + 1
        while (j < list.length && list[j][1] === list[i][1] && list[j][0] === list[j - 1][0] + 1) j++
        d += `M${list[i][0]} ${list[i][1]}h${j - i}v1h-${j - i}z`
        i = j
      }
      return `<path fill="${theme[colour]}" d="${d}"/>`
    })
    .join('\n  ')
}

const svg = (width, height, scale, body) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="${width * scale}" height="${height * scale}" viewBox="0 0 ${width} ${height}" shape-rendering="crispEdges" role="img" aria-label="Soundgnome">
  ${body}
</svg>
`

function logo(theme) {
  const name = word('soundgnome', MARK_WIDTH + 4, 11, 'b')
  return svg(name.end + 1, MARK_HEIGHT, 6, paths([...mark(0, 0), ...name.pixels], theme))
}

/** The gnome is where a waveform peaks: his brim is its zero line, and it runs on to
 *  both edges of the banner. */
function banner(theme) {
  // Half as many, twice as large: his beard is then as thick as the letters.
  const [width, height] = [198, 62]
  const across = width / 2
  const left = (across - MARK_WIDTH) / 2
  const top = 3
  const zero = top + 7
  const wave = []
  for (let away = MARK_WIDTH + 3; away < across - 3; away += 4) {
    // Loud next to him, quieter towards the edges.
    const fade = Math.max(0, 1 - (away - MARK_WIDTH) / (across - MARK_WIDTH - 8))
    for (const side of [-1, 1]) {
      const x = (across - 1 + side * away) / 2
      const beat = 0.5 + 0.3 * Math.sin(x * 0.9) + 0.2 * Math.sin(x * 2.3 + 1)
      const up = Math.round(6 * fade ** 0.7 * beat)
      const down = Math.round(4 * fade ** 0.7 * (1.1 - beat * 0.7))
      const bar = Array.from({ length: up }, (_, i) => [x, zero - 1 - i, 'h'])
      for (let i = 0; i <= down; i++) bar.push([x, zero + i, 'b'])
      wave.push({ bar, away })
    }
  }
  const measured = word('soundgnome', 0, 0, 'b').end
  const name = word('soundgnome', Math.floor((width - measured) / 2), 51, 'b')
  // The wave spreads out from him once, when the page opens.
  const bars = wave
    .map(({ bar, away }) => `<g class="w" style="animation-delay:${Math.round((away - MARK_WIDTH) * 9)}ms">${paths(bar, theme)}</g>`)
    .join('\n  ')
  return svg(
    width,
    height,
    6,
    `<style>
    .w { transform-origin: 0 ${zero + 0.5}px; animation: rise .5s cubic-bezier(.34, 1.56, .64, 1) backwards; }
    @keyframes rise { from { transform: scaleY(0); } }
    @media (prefers-reduced-motion: reduce) { .w { animation: none; } }
  </style>
  <rect width="${width}" height="${height}" rx="3" fill="${theme.ground}" shape-rendering="auto"/>
  <g transform="scale(2)">
  ${bars}
  ${paths(mark(left, top), theme)}
  </g>
  ${paths(name.pixels, theme)}`,
  )
}

await fs.mkdir(out, { recursive: true })
for (const [name, theme] of Object.entries(THEMES)) {
  await fs.writeFile(path.join(out, `logo-${name}.svg`), logo(theme))
  await fs.writeFile(path.join(out, `banner-${name}.svg`), banner(theme))
}
console.log(`✓ Generated the logo and banner in ${path.relative(process.cwd(), out)}`)
