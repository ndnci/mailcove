import DefaultTheme from 'vitepress/theme'
import type { Theme } from 'vitepress'
import { h } from 'vue'
import Icon from './components/Icon.vue'
import UiPath from './components/UiPath.vue'
import Flow from './components/Flow.vue'
import Yes from './components/Yes.vue'
import No from './components/No.vue'
import HeroActions from './components/HeroActions.vue'
import HomeFeatures from './components/HomeFeatures.vue'
import Screenshot from './components/Screenshot.vue'
import './style.css'
import './callout-icons.css'

export default {
  extends: DefaultTheme,
  Layout: () =>
    h(DefaultTheme.Layout, null, {
      'home-hero-actions-after': () => h(HeroActions),
      'home-features-after': () => h(HomeFeatures),
    }),
  enhanceApp({ app }) {
    app.component('Icon', Icon)
    app.component('UiPath', UiPath)
    app.component('Flow', Flow)
    app.component('Yes', Yes)
    app.component('No', No)
    app.component('Screenshot', Screenshot)
  },
} satisfies Theme
