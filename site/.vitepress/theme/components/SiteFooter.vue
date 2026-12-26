<script setup lang="ts">
import { computed } from 'vue'
import { useData, withBase } from 'vitepress'
import lockup from '../../../../docs/assets/logo/svg/spacesuit-lockup-horizontal-color-reversed.svg?url'

// The handbook keeps VitePress's sidebar layout, which has no room for a
// full-width footer; every other page ends with it.
const { page } = useData()
const shown = computed(() => !page.value.relativePath.startsWith('docs/'))

const columns = [
  {
    title: 'Product',
    links: [
      { text: 'Install', href: '/install' },
      { text: 'Docs', href: '/docs/' },
      { text: 'Security', href: '/security' },
    ],
  },
  {
    title: 'Project',
    links: [
      { text: 'GitHub', href: 'https://github.com/spacesuitdev/spacesuit' },
      { text: 'News', href: '/news/' },
      { text: 'License', href: 'https://github.com/spacesuitdev/spacesuit/blob/main/LICENSE' },
    ],
  },
  {
    title: 'Read',
    links: [
      { text: 'How it works', href: '/docs/concepts/how-it-works' },
      { text: 'Known limitations', href: '/docs/security/limitations' },
      { text: 'Brand', href: '/docs/assets/visual-brief' },
    ],
  },
]
const link = (href: string) => (href.startsWith('http') ? href : withBase(href))
</script>

<template>
  <footer v-if="shown" class="site-footer">
    <div class="ss-wrap">
      <div class="foot-top">
        <div class="foot-brand">
          <img :src="lockup" width="170" height="53" alt="Spacesuit" />
          <p>Equip your agents.<br />Set the rules.<br />Pick up anywhere.</p>
        </div>
        <nav class="foot-cols" aria-label="Footer">
          <div v-for="column in columns" :key="column.title">
            <h2 class="ss-label">{{ column.title }}</h2>
            <ul>
              <li v-for="item in column.links" :key="item.text">
                <a :href="link(item.href)">{{ item.text }}</a>
              </li>
            </ul>
          </div>
        </nav>
      </div>
      <div class="foot-base">
        <span>Spacesuit is open source under the Apache License 2.0.</span>
        <span>Runs on your machine or your cluster.</span>
      </div>
    </div>
  </footer>
</template>

<style scoped>
.site-footer {
  position: relative;
  background: var(--ss-graphite);
  color: var(--ss-chalk);
  padding-block: 72px 36px;
}
.foot-top {
  display: grid;
  grid-template-columns: repeat(12, minmax(0, 1fr));
  column-gap: var(--ss-col-gap);
  row-gap: 40px;
}
.foot-brand {
  grid-column: 1 / span 5;
  display: grid;
  gap: 22px;
  align-content: start;
}
.foot-brand img {
  width: 170px;
  height: auto;
}
.foot-brand p {
  font: 700 1.5rem/1.02 var(--ss-font-display);
  text-transform: uppercase;
  letter-spacing: 0.01em;
}
.foot-cols {
  grid-column: 7 / -1;
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 24px;
}
.foot-cols h2 {
  margin-bottom: 14px;
  color: #adaba5;
}
.foot-cols ul {
  list-style: none;
  margin: 0;
  padding: 0;
  display: grid;
  gap: 10px;
}
.foot-cols a {
  color: #c4c1b9;
  font-size: 0.9375rem;
  text-decoration: none;
}
.foot-cols a:hover {
  color: var(--ss-chalk);
}
.foot-base {
  margin-top: 64px;
  padding-top: 22px;
  border-top: 1px solid rgba(244, 241, 234, 0.11);
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 12px 24px;
  font-size: 0.8125rem;
  color: #adaba5;
}
@media (max-width: 900px) {
  .foot-brand,
  .foot-cols {
    grid-column: 1 / -1;
  }
}
@media (max-width: 600px) {
  .foot-cols {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
</style>
