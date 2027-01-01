<script setup lang="ts">
import { withBase } from 'vitepress'
</script>

<template>
  <footer class="veysh-footer">
    <div class="veysh-footer-meta">
      Veysh <code>v0.4.0-beta.1</code> ·
      <a href="https://github.com/kershell/veysh/blob/main/LICENSE">MIT License</a> ·
      <a href="https://github.com/kershell/veysh">GitHub</a> ·
      <a href="https://github.com/kershell/veysh/releases">Releases</a> ·
      <a href="https://github.com/kershell/veysh/issues">Issues</a> ·
      <a href="https://github.com/kershell/veysh/discussions">Discussions</a>
    </div>
    <span class="veysh-footer-by">by</span>
    <a class="veysh-footer-logo" href="https://github.com/kershell" aria-label="Kershell on GitHub">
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
  </footer>
</template>
