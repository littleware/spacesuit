import { readFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import type MarkdownIt from 'markdown-it'
import { defineConfig, type DefaultTheme } from 'vitepress'

const repoRoot = fileURLToPath(new URL('../../', import.meta.url))
const GITHUB = 'https://github.com/spacesuitdev/spacesuit'
const SITE = 'https://spacesuit.dev'
const HEADLINE = 'Equip your agents. Set the rules. Pick up anywhere.'
const DESCRIPTION =
  'Spacesuit gives your coding agents a complete, reproducible workstation for a real project, with exactly the access you allow.'

export default defineConfig({
  lang: 'en-US',
  title: 'Spacesuit',
  titleTemplate: ':title · Spacesuit',
  description: `${HEADLINE} ${DESCRIPTION}`,
  srcDir: '.src',
  cleanUrls: true,
  lastUpdated: false,
  // docs/README.md is the handbook's index page.
  rewrites: { 'docs/README.md': 'docs/index.md' },
  sitemap: { hostname: SITE },

  head: [
    ['link', { rel: 'icon', href: '/favicon.svg', type: 'image/svg+xml' }],
    ['link', { rel: 'icon', href: '/favicon.ico', sizes: '48x48' }],
    ['link', { rel: 'apple-touch-icon', href: '/apple-touch-icon.png' }],
    ['meta', { name: 'theme-color', content: '#1F2022' }],
    ['meta', { property: 'og:type', content: 'website' }],
    ['meta', { property: 'og:site_name', content: 'Spacesuit' }],
    ['meta', { property: 'og:image', content: `${SITE}/og.png` }],
    ['meta', { property: 'og:image:width', content: '1200' }],
    ['meta', { property: 'og:image:height', content: '630' }],
    ['meta', { name: 'twitter:card', content: 'summary_large_image' }],
  ],

  transformHead({ pageData, title, description }) {
    const route = pageData.relativePath.replace(/(^|\/)index\.md$/, '$1').replace(/\.md$/, '')
    const url = `${SITE}/${route}`
    return [
      ['link', { rel: 'canonical', href: url }],
      ['meta', { property: 'og:url', content: url }],
      ['meta', { property: 'og:title', content: title }],
      ['meta', { property: 'og:description', content: description }],
    ]
  },

  markdown: {
    theme: { light: 'github-dark', dark: 'github-dark' },
    // Both themes use a dark code panel. Lift the comment color above 4.5:1.
    codeTransformers: [{
      preprocess(_code, options) {
        options.colorReplacements = { '#6a737d': '#98a3b3' }
      },
    }],
    config(md) {
      md.use(commonMarkHtmlBlocksInDocs).use(repositoryLinks)
    },
  },

  themeConfig: {
    siteTitle: false,
    nav: [
      { text: 'Docs', link: '/docs/', activeMatch: '^/docs/' },
      { text: 'Install', link: '/install' },
      { text: 'Security', link: '/security' },
      { text: 'News', link: '/news/', activeMatch: '^/news/' },
    ],
    sidebar: { '/docs/': docsSidebar() },
    socialLinks: [{ icon: 'github', link: GITHUB, ariaLabel: 'Spacesuit on GitHub' }],
    search: { provider: 'local' },
    outline: { level: [2, 3], label: 'On this page' },
    docFooter: { prev: 'Previous', next: 'Next' },
    darkModeSwitchLabel: 'Theme',
    returnToTopLabel: 'Back to top',
  },

  // The launch media has fixed addresses under /media/. Leaving them alone lets a
  // checkout without the media build.
  vue: { template: { transformAssetUrls: { includeAbsolute: false } } },

  vite: {
    // The footer imports the logo straight from docs/assets.
    server: { fs: { allow: [repoRoot] } },
  },
})

// The docs sidebar follows the sections and links of docs/README.md, so the
// handbook's own index decides the reading order.
function docsSidebar(): DefaultTheme.SidebarItem[] {
  const index = readFileSync(path.join(repoRoot, 'docs', 'README.md'), 'utf8')
  const groups: DefaultTheme.SidebarItem[] = [{ text: 'Overview', link: '/docs/' }]
  let group: DefaultTheme.SidebarItem | undefined
  for (const line of index.split(/\r?\n/)) {
    const heading = line.match(/^## (.+)$/)
    if (heading) {
      // The heading links to the index. Only the adjacent caret toggles the group.
      const anchor = heading[1].toLowerCase().replace(/\s+/g, '-')
      group = { text: heading[1], link: `/docs/#${anchor}`, collapsed: false, items: [] }
      groups.push(group)
      continue
    }
    const item = line.match(/^- \[([^\]]+)\]\(([^)#]+\.md)\)\s*$/)
    if (item && group) group.items!.push({ text: item[1], link: `/docs/${item[2].replace(/\.md$/, '')}` })
  }
  return groups.filter((entry) => !entry.items || entry.items.length > 0)
}

// VitePress lets any unknown tag at the start of a line open an HTML block, so
// Vue components can sit in Markdown. docs/ is written for GitHub, where a
// placeholder such as `<path>` wrapped onto a new line stays inside its code
// span. In docs/ only the HTML block tags of CommonMark start a block.
const COMMONMARK_BLOCK_TAGS = new Set(
  ('address article aside base basefont blockquote body caption center col colgroup dd details dialog dir div dl dt ' +
    'fieldset figcaption figure footer form frame frameset h1 h2 h3 h4 h5 h6 head header hr html iframe legend li ' +
    'link main menu menuitem nav noframes ol optgroup option p param pre script search section style summary table ' +
    'tbody td textarea tfoot th thead title tr track ul').split(' '),
)
function commonMarkHtmlBlocksInDocs(md: MarkdownIt) {
  type Rule = { name: string; fn: (...args: any[]) => boolean; alt: string[] }
  const htmlBlock = (md.block.ruler as unknown as { __rules__: Rule[] }).__rules__.find((rule) => rule.name === 'html_block')!
  const vitepressRule = htmlBlock.fn
  md.block.ruler.at(
    'html_block',
    (state, startLine, endLine, silent) => {
      if (state.env?.relativePath?.startsWith('docs/')) {
        const start = state.bMarks[startLine] + state.tShift[startLine]
        const tag = state.src.slice(start, state.eMarks[startLine]).match(/^<\/?([A-Za-z][A-Za-z0-9-]*)/)
        if (tag && !COMMONMARK_BLOCK_TAGS.has(tag[1].toLowerCase())) return false
      }
      return vitepressRule(state, startLine, endLine, silent)
    },
    { alt: htmlBlock.alt },
  )
}

// docs/ links to files outside the handbook (the README, example
// configuration, logo files) with repository-relative paths. Those open on
// GitHub; links to README.md inside docs/ open the folder's index page.
function repositoryLinks(md: MarkdownIt) {
  md.core.ruler.after('inline', 'spacesuit-repository-links', (state) => {
    const page: string | undefined = state.env.relativePath
    if (!page?.startsWith('docs/')) return
    const pageDir = path.posix.dirname(page)
    for (const block of state.tokens) {
      for (const token of block.children ?? []) {
        if (token.type !== 'link_open') continue
        const href = token.attrGet('href')
        if (!href || href.startsWith('#') || href.startsWith('/') || /^[a-z][a-z0-9+.-]*:/i.test(href)) continue
        const [target, hash] = href.split('#')
        const resolved = path.posix.normalize(path.posix.join(pageDir, target))
        const anchor = hash ? `#${hash}` : ''
        if (!resolved.startsWith('docs/') || !resolved.endsWith('.md')) {
          token.attrSet('href', `${GITHUB}/blob/main/${resolved}${anchor}`)
        } else if (path.posix.basename(resolved) === 'README.md') {
          token.attrSet('href', `${target.slice(0, -'README.md'.length)}index.md${anchor}`)
        }
      }
    }
  })
}
