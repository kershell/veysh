<script setup lang="ts">
import { withBase } from 'vitepress'

const columns = [
  {
    title: 'Documentation',
    items: [
      { label: 'Installation', href: '/guide/installation' },
      { label: 'Getting Started', href: '/guide/getting-started' },
      { label: 'Command Reference', href: '/guide/commands' },
      { label: 'Language Specification', href: '/guide/language' },
      { label: 'Universal Workspace', href: '/guide/workspace' },
      { label: 'Developer Workflows', href: '/guide/workflows' },
    ],
  },
  {
    title: 'Learn Veysh',
    items: [
      { label: 'Course Overview', href: '/learn/' },
      { label: 'Lesson 1: First Command', href: '/learn/lesson-1' },
      { label: 'Lesson 4: Conditions & Loops', href: '/learn/lesson-4' },
      { label: 'Lesson 6: File Automation', href: '/learn/lesson-6' },
      { label: 'Lesson 8: Workspace', href: '/learn/lesson-8' },
      { label: 'Capstone Project', href: '/learn/capstone' },
    ],
  },
  {
    title: 'Engineering',
    items: [
      { label: 'Migration Guide', href: '/guide/migration' },
      { label: 'Security', href: '/guide/security' },
      { label: 'Performance & Benchmarks', href: '/guide/performance' },
      { label: 'Architecture', href: '/guide/architecture' },
      { label: 'FAQ & Troubleshooting', href: '/guide/troubleshooting' },
      { label: 'Roadmap', href: '/guide/roadmap' },
    ],
  },
  {
    title: 'Community',
    items: [
      { label: 'Contributing', href: '/guide/contributing' },
      { label: 'Releases (v0.4.0-beta.1)', href: 'https://github.com/kershell/veysh/releases', external: true },
      { label: 'GitHub Repository', href: 'https://github.com/kershell/veysh', external: true },
      { label: 'GitHub Wiki', href: 'https://github.com/kershell/veysh/wiki', external: true },
      { label: 'Issues', href: 'https://github.com/kershell/veysh/issues', external: true },
      { label: 'Discussions', href: 'https://github.com/kershell/veysh/discussions', external: true },
      { label: 'Security Advisories', href: 'https://github.com/kershell/veysh/security/advisories/new', external: true },
    ],
  },
]
</script>

<template>
  <footer class="veysh-footer">
    <div class="veysh-footer-inner">
      <a class="veysh-footer-wordmark" :href="withBase('/')" aria-label="Veysh home">
        <img
          class="veysh-logo-light"
          :src="withBase('/assets/veysh-wordmark.png')"
          alt="Veysh"
          width="150"
          height="50"
        />
        <img
          class="veysh-logo-dark"
          :src="withBase('/assets/veysh-wordmark-dark.png')"
          alt="Veysh"
          width="150"
          height="50"
        />
      </a>
      <div class="veysh-footer-grid">
        <div v-for="col in columns" :key="col.title" class="veysh-footer-col">
          <h3 class="veysh-footer-heading">{{ col.title }}</h3>
          <ul>
            <li v-for="item in col.items" :key="item.label">
              <a
                :href="item.external ? item.href : withBase(item.href)"
                :target="item.external ? '_blank' : undefined"
                :rel="item.external ? 'noreferrer' : undefined"
              >
                {{ item.label }}
              </a>
            </li>
          </ul>
        </div>
      </div>

      <div class="veysh-footer-bottom">
        <div class="veysh-footer-meta">
          Veysh <code>v0.4.0-beta.1</code> ·
          <a href="https://github.com/kershell/veysh/blob/main/LICENSE" target="_blank" rel="noreferrer">MIT License</a> ·
          <a href="https://github.com/kershell/veysh/blob/main/CODE_OF_CONDUCT.md" target="_blank" rel="noreferrer">Code of Conduct</a> ·
          <a href="https://github.com/kershell/veysh/blob/main/SECURITY.md" target="_blank" rel="noreferrer">Security Policy</a>
        </div>
        <div class="veysh-footer-brand">
          <span class="veysh-footer-by">by</span>
          <a class="veysh-footer-logo" href="https://github.com/kershell" target="_blank" rel="noreferrer" aria-label="Kershell on GitHub">
            <img
              class="veysh-logo-light"
              :src="withBase('/assets/kershell-logo.png')"
              alt="Kershell"
              width="162"
              height="36"
            />
            <img
              class="veysh-logo-dark"
              :src="withBase('/assets/kershell-logo-dark.png')"
              alt="Kershell"
              width="144"
              height="36"
            />
          </a>
        </div>
      </div>
    </div>
  </footer>
</template>
