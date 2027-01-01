import { defineConfig } from 'vitepress'
import { readFileSync } from 'node:fs'
import { resolve, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'

const __dirname = dirname(fileURLToPath(import.meta.url))
const veyGrammar = JSON.parse(
  readFileSync(resolve(__dirname, 'theme/vey.tmLanguage.json'), 'utf-8')
)

export default defineConfig({
  title: 'Veysh',
  description:
    'One shell. One workspace. Every OS. Fast, secure, English-like native shell in pure Rust for Windows, Linux, macOS, and Termux.',
  base: '/veysh/',
  lang: 'en-US',
  cleanUrls: true,
  lastUpdated: true,
  appearance: true,

  head: [
    ['link', { rel: 'icon', type: 'image/png', href: '/veysh/assets/veysh-symbol.png' }],
    ['link', { rel: 'preconnect', href: 'https://fonts.googleapis.com' }],
    ['link', { rel: 'preconnect', href: 'https://fonts.gstatic.com', crossorigin: '' }],
    [
      'link',
      {
        rel: 'stylesheet',
        href: 'https://fonts.googleapis.com/css2?family=IBM+Plex+Sans:wght@400;500;600;700&family=JetBrains+Mono:wght@400;500;600&display=swap',
      },
    ],
    ['meta', { name: 'theme-color', content: '#181b1f' }],
    ['meta', { name: 'viewport', content: 'width=device-width, initial-scale=1.0' }],
  ],

  markdown: {
    lineNumbers: false,
    languages: [veyGrammar],
    theme: {
      light: 'github-light',
      dark: 'github-dark-dimmed',
    },
  },

  themeConfig: {
    logo: {
      light: '/assets/veysh-wordmark.png',
      dark: '/assets/veysh-wordmark-dark.png',
      alt: 'Veysh',
    },
    siteTitle: false,

    nav: [
      {
        text: 'Guide',
        activeMatch: '^/guide/',
        items: [
          { text: 'Installation', link: '/guide/installation' },
          { text: 'Getting Started', link: '/guide/getting-started' },
          { text: 'Command Reference', link: '/guide/commands' },
          { text: 'Language Specification', link: '/guide/language' },
          { text: 'Universal Workspace', link: '/guide/workspace' },
          { text: 'Developer Workflows', link: '/guide/workflows' },
          { text: 'Migration Guide', link: '/guide/migration' },
          { text: 'Performance & Benchmarks', link: '/guide/performance' },
          { text: 'Security', link: '/guide/security' },
          { text: 'Architecture', link: '/guide/architecture' },
          { text: 'Contributing', link: '/guide/contributing' },
          { text: 'FAQ & Troubleshooting', link: '/guide/troubleshooting' },
          { text: 'Roadmap', link: '/guide/roadmap' },
        ],
      },
      {
        text: 'Learn Veysh',
        activeMatch: '^/learn/',
        items: [
          { text: 'Course Overview', link: '/learn/' },
          { text: 'Lesson 1: First Command', link: '/learn/lesson-1' },
          { text: 'Lesson 2: Variables & Types', link: '/learn/lesson-2' },
          { text: 'Lesson 3: Arithmetic & Operators', link: '/learn/lesson-3' },
          { text: 'Lesson 4: Conditions & Loops', link: '/learn/lesson-4' },
          { text: 'Lesson 5: Functions & Scripts', link: '/learn/lesson-5' },
          { text: 'Lesson 6: File Automation', link: '/learn/lesson-6' },
          { text: 'Lesson 7: Pipelines, Run & Env', link: '/learn/lesson-7' },
          { text: 'Lesson 8: Universal Workspace', link: '/learn/lesson-8' },
          { text: 'Capstone Project', link: '/learn/capstone' },
        ],
      },
      { text: 'Playground', link: '/playground' },
      { text: 'Releases', link: 'https://github.com/kershell/veysh/releases' },
    ],

    search: {
      provider: 'local',
      options: {
        detailedView: true,
      },
    },

    sidebar: {
      '/guide/': [
        {
          text: 'Start Here',
          items: [
            { text: 'Installation', link: '/guide/installation' },
            { text: 'Getting Started', link: '/guide/getting-started' },
            { text: 'Developer Workflows', link: '/guide/workflows' },
          ],
        },
        {
          text: 'Reference',
          items: [
            { text: 'Complete Command Reference', link: '/guide/commands' },
            { text: 'Language Specification', link: '/guide/language' },
            { text: 'Universal Workspace', link: '/guide/workspace' },
            { text: 'Migration Guide', link: '/guide/migration' },
          ],
        },
        {
          text: 'Engineering',
          items: [
            { text: 'Security', link: '/guide/security' },
            { text: 'Performance & Benchmarks', link: '/guide/performance' },
            { text: 'Architecture', link: '/guide/architecture' },
          ],
        },
        {
          text: 'Project',
          items: [
            { text: 'Contributing', link: '/guide/contributing' },
            { text: 'FAQ & Troubleshooting', link: '/guide/troubleshooting' },
            { text: 'Roadmap', link: '/guide/roadmap' },
          ],
        },
      ],
      '/learn/': [
        {
          text: 'Learn Veysh Mini-Course',
          items: [
            { text: 'Course Overview', link: '/learn/' },
            { text: 'Lesson 1: First Command', link: '/learn/lesson-1' },
            { text: 'Lesson 2: Variables & Types', link: '/learn/lesson-2' },
            { text: 'Lesson 3: Arithmetic & Operators', link: '/learn/lesson-3' },
            { text: 'Lesson 4: Conditions & Loops', link: '/learn/lesson-4' },
            { text: 'Lesson 5: Functions & Scripts', link: '/learn/lesson-5' },
            { text: 'Lesson 6: File Automation', link: '/learn/lesson-6' },
            { text: 'Lesson 7: Pipelines, Run & Env', link: '/learn/lesson-7' },
            { text: 'Lesson 8: Universal Workspace', link: '/learn/lesson-8' },
            { text: 'Capstone Project', link: '/learn/capstone' },
          ],
        },
      ],
    },

    socialLinks: [
      { icon: 'github', link: 'https://github.com/kershell/veysh' },
    ],

    editLink: {
      pattern: 'https://github.com/kershell/veysh/edit/main/website/:path',
      text: 'Edit this page on GitHub',
    },

    docFooter: {
      prev: 'Previous',
      next: 'Next',
    },

    outline: {
      level: [2, 3],
      label: 'On this page',
    },
  },
})
