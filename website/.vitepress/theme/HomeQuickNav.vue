<script setup lang="ts">
import { withBase } from 'vitepress'

const links = [
  { label: 'Playground', href: '/playground', external: false },
  { label: 'Install', href: '/guide/installation', external: false },
  { label: 'Commands', href: '/guide/commands', external: false },
  { label: 'Language', href: '/guide/language', external: false },
  { label: 'Workspace', href: '/guide/workspace', external: false },
  { label: 'Learn Veysh', href: '/learn/', external: false },
  { label: 'Benchmarks', href: '/guide/performance', external: false },
  { label: 'Security', href: '/guide/security', external: false },
]
</script>

<template>
  <nav class="veysh-quick-nav" aria-label="Quick documentation links">
    <div class="veysh-quick-nav-inner">
      <a
        v-for="item in links"
        :key="item.label"
        :href="item.external ? item.href : withBase(item.href)"
        :target="item.external ? '_blank' : undefined"
        :rel="item.external ? 'noreferrer' : undefined"
        class="veysh-quick-link"
      >
        {{ item.label }}
      </a>
    </div>
  </nav>
</template>
