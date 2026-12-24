// Refuses a deploy that would ship a broken page: every media file the home
// page and the launch post show must be in the build, and no file may exceed
// Cloudflare's 25 MiB per-file limit for static assets.
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import { dirname, join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'

const site = join(dirname(fileURLToPath(import.meta.url)), '..')
const dist = join(site, '.vitepress', 'dist')
const media = JSON.parse(readFileSync(join(site, '.vitepress', 'theme', 'media.json'), 'utf8'))
const problems = []

if (!existsSync(join(dist, 'index.html'))) problems.push('the build has no index.html; run npm run build')
const cover = '/media/posters/01-close-the-laptop.jpg' // the film's cover in the launch post
const diagrams = ['on-your-computer', 'private-cloud'].flatMap((host) =>
  ['light', 'dark'].map((theme) => `/media/diagrams/spacesuit-${host}-${theme}.svg`),
)
const required = [cover, ...diagrams, ...Object.values(media).flatMap((item) => [item.src, item.captions, item.narrow])]
for (const path of new Set(required.filter(Boolean))) {
  if (!existsSync(join(dist, path))) problems.push(`missing ${path}; put the launch media in site/media (see site/README.md)`)
}
for (const file of walk(dist)) {
  if (statSync(file).size > 25 * 1024 * 1024) problems.push(`${relative(dist, file)} is larger than 25 MiB`)
}

if (problems.length) {
  console.error(`Not deploying:\n- ${problems.join('\n- ')}`)
  process.exit(1)
}
console.log('Build checked: every media file is present and within the size limit.')

function* walk(dir) {
  if (!existsSync(dir)) return
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name)
    if (entry.isDirectory()) yield* walk(path)
    else yield path
  }
}
