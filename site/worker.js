// Static assets always answer with the whole file. A browser asks for part of
// a video to start it part way through, and Safari plays no video without such
// answers, so wrangler.jsonc runs this Worker for /media/ only. Every other
// path is served straight from the static assets.
//
// The asset server does not tell the Worker how long a file is, so
// scripts/stage.mjs records the length of every media file at build time.
import sizes from './.src/media-sizes.json'

export default {
  async fetch(request, env) {
    // The asset server ignores Range, and skips its cache when it is present.
    const headers = new Headers(request.headers)
    headers.delete('Range')
    const asset = await env.ASSETS.fetch(new Request(request, { headers }))
    const size = sizes[new URL(request.url).pathname]
    if (asset.status !== 200 || !asset.body || !size) return asset

    const range = byteRange(request, asset.headers.get('ETag'), size)
    if (range && range[0] >= size) {
      return new Response(null, {
        status: 416,
        headers: { 'Accept-Ranges': 'bytes', 'Content-Range': `bytes */${size}` },
      })
    }
    const [start, end] = range ?? [0, size - 1]
    const whole = start === 0 && end === size - 1
    const response = new Response(whole ? asset.body : slice(asset.body, start, end), {
      status: range ? 206 : 200,
      headers: asset.headers,
    })
    response.headers.set('Accept-Ranges', 'bytes')
    if (range) response.headers.set('Content-Range', `bytes ${start}-${end}/${size}`)
    return response
  },
}

// The one byte range a request asks for, as [start, end], or null for the
// whole file. A request for several ranges, or for part of a file that has
// changed since the browser got its first part, gets the whole file.
function byteRange(request, etag, size) {
  const ifRange = request.headers.get('If-Range')
  if (ifRange && ifRange !== etag) return null
  const match = /^bytes=(\d*)-(\d*)$/.exec(request.headers.get('Range') ?? '')
  if (!match || match[1] + match[2] === '') return null
  const [, first, last] = match
  if (first === '') return [Math.max(size - Number(last), 0), size - 1]
  const start = Number(first)
  const end = last === '' ? Infinity : Number(last)
  return end < start ? null : [start, Math.min(end, size - 1)]
}

// Bytes start to end, inclusive, of a stream. The stream arrives in 4 KiB
// pieces; reading it in 1 MiB blocks keeps the work for a late start within
// the Workers CPU limit. The fixed length gives the response its
// Content-Length.
const BLOCK = 1024 * 1024
function slice(body, start, end) {
  const reader = body.getReader({ mode: 'byob' })
  let offset = 0
  return new ReadableStream({
    async pull(controller) {
      while (offset <= end) {
        const { done, value } = await reader.readAtLeast(BLOCK, new Uint8Array(BLOCK))
        if (done) break
        const from = Math.max(start - offset, 0)
        const to = Math.min(end + 1 - offset, value.byteLength)
        offset += value.byteLength
        if (from < to) {
          controller.enqueue(value.subarray(from, to))
          return
        }
      }
      reader.cancel()
      controller.close()
    },
  }).pipeThrough(new FixedLengthStream(end - start + 1))
}
