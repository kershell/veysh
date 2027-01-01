import DefaultTheme from 'vitepress/theme'
import type { Theme } from 'vitepress'
import { h } from 'vue'
import HomeQuickNav from './HomeQuickNav.vue'
import TerminalHero from './TerminalHero.vue'
import HomeContent from './HomeContent.vue'
import KershellFooter from './KershellFooter.vue'
import './custom.css'

export default {
  extends: DefaultTheme,
  Layout() {
    return h(DefaultTheme.Layout, null, {
      'home-hero-before': () => h(HomeQuickNav),
      'home-hero-after': () => [
        h('div', { class: 'veysh-home-terminal-slot' }, [h(TerminalHero)]),
        h(HomeContent),
      ],
      'layout-bottom': () => h(KershellFooter),
    })
  },
  enhanceApp({ app }) {
    app.component('TerminalHero', TerminalHero)
    app.component('HomeQuickNav', HomeQuickNav)
    app.component('HomeContent', HomeContent)
  },
} satisfies Theme
