// Only these public paths belong in a build, even if site/media holds other files.
import { readFileSync } from 'node:fs'

const media = JSON.parse(readFileSync(new URL('../.vitepress/theme/media.json', import.meta.url), 'utf8'))
const cover = '/media/posters/01-close-the-laptop.jpg' // the film's cover in the launch post
const diagrams = ['on-your-computer', 'private-cloud'].flatMap((host) =>
  ['light', 'dark'].map((theme) => `/media/diagrams/spacesuit-${host}-${theme}.svg`),
)
const required = [cover, ...diagrams, ...Object.values(media).flatMap((item) => [item.src, item.captions, item.narrow])]
export const mediaFiles = new Set(required.filter(Boolean))
