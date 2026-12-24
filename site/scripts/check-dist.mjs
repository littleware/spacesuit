// Refuses a deploy that would ship a broken page: every media file the home
// page and the launch post show must be in the build, and no file may exceed
// Cloudflare's 25 MiB per-file limit for static assets.
import { existsSync, readdirSync, statSync } from 'node:fs'
import { dirname, join, relative, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import { mediaFiles } from './media-files.mjs'

const site = join(dirname(fileURLToPath(import.meta.url)), '..')
const dist = join(site, '.vitepress', 'dist')
const problems = []

if (!existsSync(join(dist, 'index.html'))) problems.push('the build has no index.html; run npm run build')
for (const path of mediaFiles) {
  if (!existsSync(join(dist, path))) problems.push(`missing ${path}; put the launch media in site/media (see site/README.md)`)
}
for (const file of walk(dist)) {
  const path = '/' + relative(dist, file).split(sep).join('/')
  if (path.startsWith('/media/') && !mediaFiles.has(path)) problems.push(`unexpected media file ${path}`)
  if (statSync(file).size > 25 * 1024 * 1024) problems.push(`${path} is larger than 25 MiB`)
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
