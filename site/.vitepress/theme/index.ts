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
import FigureCarousel from './components/FigureCarousel.vue'
import './brand.css'

export default {
  extends: DefaultTheme,
  Layout: () =>
    h(DefaultTheme.Layout, null, {
      'nav-bar-title-before': () => h(BrandMark),
      'nav-bar-content-after': () => h(NavCta),
      'layout-bottom': () => [h(SiteFooter), h(ImageZoom)],
    }),
  enhanceApp({ app }) {
    app.component('HomePage', HomePage)
    app.component('FigureCarousel', FigureCarousel)
  },
} satisfies Theme
