<script setup lang="ts">
import { ref, computed } from 'vue'

interface TabItem {
  id: string
  label: string
  copyText: string
  lines: Array<{ kind: 'cmd' | 'out' | 'ok' | 'comment'; prompt?: string; path?: string; text: string }>
}

const tabs: TabItem[] = [
  {
    id: 'workspace',
    label: 'Workspace (veysh.toml)',
    copyText: 'veysh setup --apply\nveysh task verify --preview\nveysh doctor',
    lines: [
      { kind: 'cmd', prompt: 'veysh', path: '~/my-app', text: 'setup --apply' },
      { kind: 'out', text: 'Folders:  [CREATE] src, docs, tests' },
      { kind: 'out', text: 'Env:      [SET]    APP_ENV=development' },
      { kind: 'ok', text: 'Workspace setup complete (idempotent).' },
      { kind: 'cmd', prompt: 'veysh', path: '~/my-app', text: 'task verify --preview' },
      { kind: 'out', text: "Preview task 'verify' (order: check-files -> verify):" },
      { kind: 'out', text: '  [check-files]  $ list files in src' },
      { kind: 'out', text: '  [verify]       $ doctor' },
      { kind: 'cmd', prompt: 'veysh', path: '~/my-app', text: 'doctor' },
      { kind: 'ok', text: 'Status: workspace healthy.' },
    ],
  },
  {
    id: 'script',
    label: 'Readable Script',
    copyText: 'set files_rs to files in "src" ending with ".rs"\nprint "Rust files:", length of files_rs\nprint "Running on $os ($arch)"',
    lines: [
      { kind: 'comment', text: '# check_repo.vey: identical on Linux, macOS, Windows & Termux' },
      { kind: 'cmd', prompt: 'veysh', path: '~/veysh', text: 'set files_rs to files in "src" ending with ".rs"' },
      { kind: 'cmd', prompt: 'veysh', path: '~/veysh', text: 'print "Rust files:", length of files_rs' },
      { kind: 'out', text: 'Rust files: 23' },
      { kind: 'cmd', prompt: 'veysh', path: '~/veysh', text: 'print "Running on $os ($arch)"' },
      { kind: 'out', text: 'Running on android (aarch64)' },
      { kind: 'cmd', prompt: 'veysh', path: '~/veysh', text: 'hash Cargo.toml' },
      { kind: 'ok', text: '460b2613c0490013...  Cargo.toml  (pure-Rust SHA-256)' },
    ],
  },
  {
    id: 'install',
    label: 'Install (Zero Elevation)',
    copyText: 'sh scripts/install.sh --release-dir ./downloads\n# Windows PowerShell:\n.\\scripts\\install.ps1 -ReleaseDir .\\downloads',
    lines: [
      { kind: 'comment', text: '# Linux / macOS / native Termux (no sudo)' },
      { kind: 'cmd', prompt: '$', text: 'sh scripts/install.sh --release-dir ./downloads' },
      { kind: 'ok', text: 'Installed veysh 0.4.0-beta.1 (SHA-256 verified)' },
      { kind: 'comment', text: '# Windows PowerShell (User PATH only, no admin)' },
      { kind: 'cmd', prompt: 'PS>', text: '.\\scripts\\install.ps1 -ReleaseDir .\\downloads' },
      { kind: 'ok', text: 'Installed veysh 0.4.0-beta.1 to %LOCALAPPDATA%\\Programs\\veysh\\bin' },
      { kind: 'comment', text: '# Open any terminal and launch immediately' },
      { kind: 'cmd', prompt: '$', text: 'veysh --version' },
      { kind: 'out', text: 'veysh 0.4.0-beta.1 (linux/x86_64)' },
    ],
  },
]

const activeId = ref('workspace')
const copied = ref(false)
const activeTab = computed(() => tabs.find((t) => t.id === activeId.value) ?? tabs[0])

async function copyCommands() {
  try {
    await navigator.clipboard.writeText(activeTab.value.copyText)
    copied.value = true
    setTimeout(() => {
      copied.value = false
    }, 1500)
  } catch {
    copied.value = false
  }
}
</script>

<template>
  <div class="veysh-term" role="region" aria-label="Interactive Veysh command preview">
    <div class="veysh-term-bar">
      <div class="veysh-term-tabs" role="tablist">
        <button
          v-for="tab in tabs"
          :key="tab.id"
          role="tab"
          :aria-selected="tab.id === activeId"
          class="veysh-term-tab"
          :class="{ active: tab.id === activeId }"
          @click="activeId = tab.id"
        >
          {{ tab.label }}
        </button>
      </div>
      <button type="button" class="veysh-term-copy" @click="copyCommands">
        {{ copied ? 'Copied' : 'Copy' }}
      </button>
    </div>
    <pre class="veysh-term-body"><code><template v-for="(line, i) in activeTab.lines" :key="i"><template v-if="line.kind === 'comment'"><span class="p-comment">{{ line.text }}</span></template><template v-else-if="line.kind === 'cmd'"><span class="p-brand">{{ line.prompt }}</span> <template v-if="line.path"><span class="p-path">{{ line.path }}</span> </template><span class="p-arrow">&gt;</span> {{ line.text }}</template><template v-else-if="line.kind === 'ok'"><span class="p-ok">{{ line.text }}</span></template><template v-else><span class="p-out">{{ line.text }}</span></template>{{ '\n' }}</template></code></pre>
  </div>
</template>
