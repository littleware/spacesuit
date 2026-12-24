// Stages the VitePress source tree in site/.src before every dev or build run:
// the site's own pages, the docs/ handbook copied byte for byte, the diagrams
// and launch media from site/media, and the brand files served at fixed URLs.
import { copyFileSync, cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join, relative, sep } from 'node:path'
import { fileURLToPath } from 'node:url'

const site = join(dirname(fileURLToPath(import.meta.url)), '..')
const repo = join(site, '..')
const src = join(site, '.src')
const MAX_ASSET_BYTES = 25 * 1024 * 1024 // Cloudflare Workers static asset limit per file

rmSync(src, { recursive: true, force: true })
cpSync(join(site, 'pages'), src, { recursive: true })
cpSync(join(repo, 'docs'), join(src, 'docs'), { recursive: true })

const publicDir = join(src, 'public')
mkdirSync(publicDir, { recursive: true })
const brand = {
  'favicon.svg': 'docs/assets/logo/favicon/favicon.svg',
  'favicon.ico': 'docs/assets/logo/favicon/favicon.ico',
  'apple-touch-icon.png': 'docs/assets/logo/favicon/apple-touch-icon.png',
  'icon-192.png': 'docs/assets/logo/favicon/icon-192.png',
  'icon-512.png': 'docs/assets/logo/favicon/icon-512.png',
  'og.png': 'docs/assets/logo/social/spacesuit-open-graph-1200x630.png',
}
for (const [target, source] of Object.entries(brand)) {
  copyFileSync(join(repo, source), join(publicDir, target))
}

// Launch media is kept out of Git (it shows other products' screens), so a
// checkout without it still builds; the deploy check refuses to ship without it.
// worker.js needs the length of each media file to answer requests for part of
// one, and reads it from media-sizes.json.
const media = join(site, 'media')
const sizes = {}
if (existsSync(media)) {
  const target = join(publicDir, 'media')
  for (const file of walk(media)) {
    let out = join(target, relative(media, file))
    mkdirSync(dirname(out), { recursive: true })
    if (file.endsWith('.srt')) {
      out = out.replace(/\.srt$/, '.vtt')
      writeFileSync(out, srtToVtt(readFileSync(file, 'utf8')))
    } else {
      if (statSync(file).size > MAX_ASSET_BYTES) {
        throw new Error(`${relative(site, file)} is larger than 25 MiB, the per-file limit for Cloudflare static assets`)
      }
      copyFileSync(file, out)
    }
    sizes[`/${relative(publicDir, out).split(sep).join('/')}`] = statSync(out).size
  }
}
writeFileSync(join(src, 'media-sizes.json'), `${JSON.stringify(sizes, null, 2)}\n`)

function* walk(dir) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name)
    if (entry.isDirectory()) yield* walk(path)
    else yield path
  }
}

function srtToVtt(srt) {
  const body = srt
    .replace(/^﻿/, '')
    .replace(/\r\n?/g, '\n')
    .replace(/(\d{2}:\d{2}:\d{2}),(\d{3})/g, '$1.$2')
  return `WEBVTT\n\n${body.trim()}\n`
}
