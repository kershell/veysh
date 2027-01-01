import DefaultTheme from 'vitepress/theme'
import type { Theme } from 'vitepress'
import { h } from 'vue'
import TerminalHero from './TerminalHero.vue'
import KershellFooter from './KershellFooter.vue'
import './custom.css'

export default {
  extends: DefaultTheme,
  Layout() {
    return h(DefaultTheme.Layout, null, {
      'home-hero-after': () => h('div', { class: 'veysh-home-terminal-slot' }, [h(TerminalHero)]),
      'layout-bottom': () => h(KershellFooter),
    })
  },
  enhanceApp({ app }) {
    app.component('TerminalHero', TerminalHero)
  },
} satisfies Theme
