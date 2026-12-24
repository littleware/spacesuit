import '@fontsource-variable/big-shoulders/opsz.css'
import '@fontsource-variable/jetbrains-mono/wght.css'
import DefaultTheme from 'vitepress/theme'
import type { Theme } from 'vitepress'
import { h } from 'vue'
import BrandMark from './components/BrandMark.vue'
import NavCta from './components/NavCta.vue'
import SiteFooter from './components/SiteFooter.vue'
import ImageZoom from './components/ImageZoom.vue'
import HomePage from './components/HomePage.vue'
import NarrowDiagram from './components/NarrowDiagram.vue'
import FigureCarousel from './components/FigureCarousel.vue'
import './brand.css'

// VitePress handles Enter on the sidebar's disclosure controls.
function onSidebarKey(event: KeyboardEvent) {
  const target = event.target
  if (event.key !== ' ' || !(target instanceof HTMLElement) || !target.matches('.VPSidebar .caret[role="button"]')) return
  event.preventDefault()
  if (!event.repeat) target.click()
}

export default {
  extends: DefaultTheme,
  Layout: () =>
    h(DefaultTheme.Layout, { onKeydown: onSidebarKey }, {
      'nav-bar-title-before': () => h(BrandMark),
      'nav-bar-content-after': () => h(NavCta),
      'layout-bottom': () => [h(SiteFooter), h(ImageZoom)],
    }),
  enhanceApp({ app }) {
    app.component('HomePage', HomePage)
    app.component('FigureCarousel', FigureCarousel)
    app.component('NarrowDiagram', NarrowDiagram)
  },
} satisfies Theme
