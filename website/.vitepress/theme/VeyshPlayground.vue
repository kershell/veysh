<script setup lang="ts">
import { ref, computed, onMounted, nextTick } from 'vue'
import { withBase } from 'vitepress'

interface WasmExports {
  memory: WebAssembly.Memory
  veysh_alloc(len: number): number
  veysh_dealloc(ptr: number, len: number): void
  veysh_out_ptr(): number
  veysh_out_len(): number
  veysh_reset(): void
  veysh_eval(ptr: number, len: number): number
  veysh_check(ptr: number, len: number): number
  veysh_list_vfs(): void
  veysh_read_vfs(ptr: number, len: number): number
  veysh_write_vfs(pPtr: number, pLen: number, bPtr: number, bLen: number): number
}

interface EvalResult {
  ok: boolean
  output: string
  error: string
  cwd: string
}

interface VfsEntry {
  path: string
  dir: boolean
  size: number
}

interface TermEntry {
  kind: 'cmd' | 'out' | 'err' | 'sys'
  prompt?: string
  text: string
}

interface ExampleItem {
  id: string
  group: string
  label: string
  code: string
}

const examples: ExampleItem[] = [
  {
    id: 'hello',
    group: 'Examples',
    label: 'Hello & System Info',
    code: `# Welcome to Veysh Playground!
say Hello from Veysh in WebAssembly!
print "2 + 3 * 4 =", 2 + 3 * 4
print "Platform: $os ($arch)"
print "Location: $location"
`,
  },
  {
    id: 'vars',
    group: 'Examples',
    label: 'Variables, Strings & Lists',
    code: `set name to "Veysh"
set tags to ["fast", "safe"]
append "portable" to tags

print "Welcome to $name (cost $$0)"
print 'Raw single quotes: $name'
print "Windows path: C:\\Users\\Dev\\notes.txt"
print tags[0], tags[-1], length of tags
print type of tags, type of 42, type of true
`,
  },
  {
    id: 'loops',
    group: 'Examples',
    label: 'Conditions & Loops',
    code: `set score to 85
if score >= 90
    print "Grade: A"
elif score >= 80
    print "Grade: B"
else
    print "Grade: C"
end

set total to 0
for i in 1 to 5
    if i == 3
        continue
    end
    set total to total + i
end
print "Sum (skipping 3):", total
`,
  },
  {
    id: 'functions',
    group: 'Examples',
    label: 'Functions & load Module',
    code: `# Reuses /project/src/helpers.vey in the virtual filesystem
load "src/helpers.vey"

fn square(x)
    return x * x
end

print banner_line("demo")
print "square(9) =", square(9)
`,
  },
  {
    id: 'files',
    group: 'Examples',
    label: 'File Automation (Virtual FS)',
    code: `create folder lab
create file lab/log.txt with "alpha"
append "beta" to file lab/log.txt
read lab/log.txt
copy lab/log.txt to lab/backup.txt
rename lab/backup.txt to saved.txt
replace "beta" with "BETA" in lab/log.txt
hash lab/log.txt
remove file lab/saved.txt
`,
  },
  {
    id: 'pipelines',
    group: 'Examples',
    label: 'Pipelines & Workspace Doctor',
    code: `read notes.txt | sort | unique | head 4
find files ending with ".md" | sort
search -i "todo" in notes.txt
doctor
`,
  },
  {
    id: 'lesson1',
    group: 'Course Exercises',
    label: 'Lesson 1: First Command',
    code: `# Exercise: print your greeting, compute 10 * 4, and show $os / $arch
say Welcome to Veysh!
print 10 * 4
print "Platform: $os / $arch"
`,
  },
  {
    id: 'lesson3',
    group: 'Course Exercises',
    label: 'Lesson 3: Operators & Spacing',
    code: `# Remember spaces around '-' and '/' in math!
print 47 % 5
set doc to "README.md"
print (doc ends with ".md") and not (doc starts with "temp")
print 100 - 25 / 5
`,
  },
  {
    id: 'lesson4',
    group: 'Course Exercises',
    label: 'Lesson 4: Even / Odd Loop',
    code: `for i in 1 to 6
    if i % 2 == 0
        print i, "even"
    else
        print i, "odd"
    end
end
`,
  },
  {
    id: 'lesson7',
    group: 'Course Exercises',
    label: 'Lesson 7: Env & Path Helpers',
    code: `set env COURSE_MODE to "practice"
print env "COURSE_MODE"
print path join "src" "main.rs"
print path stem "report.tar.gz"
print path normalize "C:\\Users\\Dev\\Docs\\..\\notes.txt"
`,
  },
  {
    id: 'sandbox',
    group: 'Security Demo',
    label: 'Sandbox Restrictions Test',
    code: `# Browser Wasm sandbox blocks native execution, packages, and network:
run git status
`,
  },
]

const COMPLETIONS = [
  'say', 'print', 'set', 'to', 'append', 'if', 'elif', 'else', 'end',
  'for', 'in', 'while', 'break', 'continue', 'fn', 'return', 'load',
  'list files', 'ls', 'pwd', 'show location', 'cd', 'enter',
  'create folder', 'create file', 'write', 'read', 'cat',
  'copy', 'move', 'rename', 'remove file', 'find files', 'search', 'grep', 'replace',
  'hash', 'doctor', 'env', 'set env', 'unset', 'path join', 'path normalize',
  'path parent', 'path name', 'path stem', 'path ext', 'path exists',
  'where', 'sort', 'reverse', 'unique', 'count', 'head', 'tail', 'upper', 'lower', 'trim',
  'vars', 'functions', 'history', 'help', 'version', 'disk usage',
]

const encoder = new TextEncoder()
const decoder = new TextDecoder()

let wasm: WasmExports | null = null
const status = ref<'loading' | 'ready' | 'error'>('loading')
const statusMessage = ref('Loading Veysh WebAssembly engine…')
const selectedExample = ref('hello')
const editorCode = ref(examples[0].code)
const activeVfsFile = ref<string | null>(null)
const cwd = ref('/project')
const vfsEntries = ref<VfsEntry[]>([])
const termInput = ref('')
const termHistory = ref<string[]>([])
const historyIdx = ref(-1)
const suggestions = ref<string[]>([])
const editorEl = ref<HTMLTextAreaElement | null>(null)
const highlightEl = ref<HTMLPreElement | null>(null)
const termScrollEl = ref<HTMLDivElement | null>(null)

const termEntries = ref<TermEntry[]>([
  {
    kind: 'sys',
    text: 'Veysh v0.4.0-beta.1 WebAssembly Sandbox — type a command below or click Run.',
  },
])

function readOut(): string {
  if (!wasm) return ''
  const ptr = wasm.veysh_out_ptr()
  const len = wasm.veysh_out_len()
  if (len === 0) return ''
  return decoder.decode(new Uint8Array(wasm.memory.buffer, ptr, len))
}

function withUtf8(str: string, fn: (ptr: number, len: number) => void) {
  if (!wasm) return
  const bytes = encoder.encode(str)
  const ptr = bytes.length > 0 ? wasm.veysh_alloc(bytes.length) : 0
  if (bytes.length > 0 && ptr !== 0) {
    new Uint8Array(wasm.memory.buffer, ptr, bytes.length).set(bytes)
  }
  try {
    fn(ptr, bytes.length)
  } finally {
    if (bytes.length > 0 && ptr !== 0) {
      wasm.veysh_dealloc(ptr, bytes.length)
    }
  }
}

function refreshVfs() {
  if (!wasm) return
  wasm.veysh_list_vfs()
  try {
    const data = JSON.parse(readOut()) as { cwd: string; entries: VfsEntry[] }
    cwd.value = data.cwd
    vfsEntries.value = data.entries
  } catch {
    // ignore malformed output
  }
}

function escapeHtml(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
}

const highlightedHtml = computed(() => {
  const tokenRe =
    /(#.*$)|("(?:[^"]|"")*"|'(?:[^']|'')*')|((?:^|\s)--?[A-Za-z][A-Za-z0-9-]*)|(\$[A-Za-z_][A-Za-z0-9_]*)|\b(set|to|if|elif|else|end|for|in|while|fn|return|break|continue|load|and|or|not|is|equals|contains|starts|ends|with|meets|exists|missing|installed|length|type|of|by|where|say|print|append|read|write|create|folder|file|files|copy|move|rename|remove|find|search|replace|hash|doctor|env|unset|path|run|install|download|sort|unique|count|head|tail|upper|lower|trim|true|false|null|ARGS)\b|\b([0-9]+)\b/gm

  return editorCode.value
    .split('\n')
    .map((line) => {
      let out = ''
      let last = 0
      tokenRe.lastIndex = 0
      for (const m of line.matchAll(tokenRe)) {
        const idx = m.index ?? 0
        out += escapeHtml(line.slice(last, idx))
        if (m[1]) out += `<span class="hl-com">${escapeHtml(m[1])}</span>`
        else if (m[2]) out += `<span class="hl-str">${escapeHtml(m[2])}</span>`
        else if (m[3]) out += `<span class="hl-flag">${escapeHtml(m[3])}</span>`
        else if (m[4]) out += `<span class="hl-var">${escapeHtml(m[4])}</span>`
        else if (m[5]) out += `<span class="hl-kw">${escapeHtml(m[5])}</span>`
        else if (m[6]) out += `<span class="hl-num">${escapeHtml(m[6])}</span>`
        else out += escapeHtml(m[0])
        last = idx + m[0].length
      }
      out += escapeHtml(line.slice(last))
      return out || ' '
    })
    .join('\n')
})

const lineNumbers = computed(() =>
  Array.from({ length: Math.max(editorCode.value.split('\n').length, 1) }, (_, i) => i + 1)
)

const groupedExamples = computed(() => {
  const groups = new Map<string, ExampleItem[]>()
  for (const ex of examples) {
    const arr = groups.get(ex.group) ?? []
    arr.push(ex)
    groups.set(ex.group, arr)
  }
  return Array.from(groups.entries())
})

function syncScroll() {
  if (!editorEl.value || !highlightEl.value) return
  highlightEl.value.scrollTop = editorEl.value.scrollTop
  highlightEl.value.scrollLeft = editorEl.value.scrollLeft
}

async function scrollTermBottom() {
  await nextTick()
  if (termScrollEl.value) {
    termScrollEl.value.scrollTop = termScrollEl.value.scrollHeight
  }
}

function evalSource(src: string, label?: string) {
  if (!wasm) return
  if (label) {
    termEntries.value.push({ kind: 'cmd', prompt: `veysh ${cwd.value} >`, text: label })
  }
  let res: EvalResult | null = null
  withUtf8(src, (ptr, len) => {
    wasm!.veysh_eval(ptr, len)
    res = JSON.parse(readOut()) as EvalResult
  })
  if (res) {
    const r = res as EvalResult
    cwd.value = r.cwd
    if (r.output) {
      termEntries.value.push({ kind: 'out', text: r.output.replace(/\n$/, '') })
    }
    if (!r.ok && r.error) {
      termEntries.value.push({ kind: 'err', text: `veysh: ${r.error}` })
    }
  }
  refreshVfs()
  scrollTermBottom()
}

function runEditor() {
  if (!editorCode.value.trim()) return
  evalSource(editorCode.value, activeVfsFile.value ? `run editor (${activeVfsFile.value})` : 'run editor')
}

function checkEditorSyntax() {
  if (!wasm) return
  let res: EvalResult | null = null
  withUtf8(editorCode.value, (ptr, len) => {
    wasm!.veysh_check(ptr, len)
    res = JSON.parse(readOut()) as EvalResult
  })
  if (res) {
    const r = res as EvalResult
    if (r.ok) {
      termEntries.value.push({ kind: 'sys', text: r.output.trim() })
    } else {
      termEntries.value.push({ kind: 'err', text: `veysh: ${r.error}` })
    }
  }
  scrollTermBottom()
}

function saveEditorToVfs() {
  if (!wasm || !activeVfsFile.value) return
  const target = activeVfsFile.value
  withUtf8(target, (pPtr, pLen) => {
    withUtf8(editorCode.value, (bPtr, bLen) => {
      wasm!.veysh_write_vfs(pPtr, pLen, bPtr, bLen)
    })
  })
  const parsed = JSON.parse(readOut()) as { ok: boolean; error?: string }
  if (parsed.ok) {
    termEntries.value.push({ kind: 'sys', text: `Saved ${target} to virtual filesystem.` })
  } else {
    termEntries.value.push({ kind: 'err', text: parsed.error ?? 'Failed to save file' })
  }
  refreshVfs()
  scrollTermBottom()
}

function openVfsFile(entry: VfsEntry) {
  if (!wasm || entry.dir) return
  withUtf8(entry.path, (ptr, len) => {
    wasm!.veysh_read_vfs(ptr, len)
  })
  const parsed = JSON.parse(readOut()) as { ok: boolean; content?: string; error?: string }
  if (parsed.ok && typeof parsed.content === 'string') {
    activeVfsFile.value = entry.path
    editorCode.value = parsed.content
    termEntries.value.push({ kind: 'sys', text: `Opened ${entry.path} in editor.` })
    scrollTermBottom()
  }
}

function loadExample() {
  const found = examples.find((e) => e.id === selectedExample.value)
  if (!found) return
  activeVfsFile.value = null
  editorCode.value = found.code
  suggestions.value = []
}

function resetSandbox() {
  if (!wasm) return
  wasm.veysh_reset()
  activeVfsFile.value = null
  termEntries.value = [{ kind: 'sys', text: 'Sandbox and virtual filesystem reset.' }]
  refreshVfs()
}

function clearTerminal() {
  termEntries.value = []
}

function runTerminalInput() {
  const cmd = termInput.value.trim()
  if (!cmd) return
  termHistory.value.push(cmd)
  historyIdx.value = termHistory.value.length
  termInput.value = ''
  if (cmd === 'clear') {
    clearTerminal()
    return
  }
  evalSource(cmd, cmd)
}

function onTermKeydown(e: KeyboardEvent) {
  if (e.key === 'ArrowUp') {
    if (termHistory.value.length === 0) return
    e.preventDefault()
    historyIdx.value = Math.max(0, historyIdx.value - 1)
    termInput.value = termHistory.value[historyIdx.value] ?? ''
  } else if (e.key === 'ArrowDown') {
    if (termHistory.value.length === 0) return
    e.preventDefault()
    historyIdx.value = Math.min(termHistory.value.length, historyIdx.value + 1)
    termInput.value = termHistory.value[historyIdx.value] ?? ''
  }
}

function onEditorKeydown(e: KeyboardEvent) {
  if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
    e.preventDefault()
    runEditor()
    return
  }
  if (e.key === 'Tab') {
    e.preventDefault()
    const el = e.target as HTMLTextAreaElement
    const pos = el.selectionStart
    const before = editorCode.value.slice(0, pos)
    const match = before.match(/([A-Za-z_][A-Za-z0-9_./-]*)$/)
    const prefix = match ? match[1] : ''
    if (!prefix) {
      editorCode.value =
        editorCode.value.slice(0, pos) + '    ' + editorCode.value.slice(el.selectionEnd)
      nextTick(() => {
        el.selectionStart = el.selectionEnd = pos + 4
      })
      return
    }
    const pool = [
      ...COMPLETIONS,
      ...vfsEntries.value.map((f) => f.path.replace(/^\/project\//, '')),
    ]
    const matches = Array.from(new Set(pool.filter((w) => w.startsWith(prefix) && w !== prefix)))
    if (matches.length === 1) {
      applySuggestion(matches[0], prefix.length)
      suggestions.value = []
    } else if (matches.length > 1) {
      suggestions.value = matches.slice(0, 8)
    }
  } else if (e.key === 'Escape') {
    suggestions.value = []
  }
}

function applySuggestion(word: string, replaceLen?: number) {
  const el = editorEl.value
  if (!el) return
  const pos = el.selectionStart
  const before = editorCode.value.slice(0, pos)
  const len = replaceLen ?? (before.match(/([A-Za-z_][A-Za-z0-9_./-]*)$/)?.[1].length ?? 0)
  editorCode.value =
    editorCode.value.slice(0, pos - len) + word + editorCode.value.slice(el.selectionEnd)
  suggestions.value = []
  nextTick(() => {
    const nextPos = pos - len + word.length
    el.focus()
    el.selectionStart = el.selectionEnd = nextPos
  })
}

onMounted(async () => {
  try {
    const url = withBase('/veysh_playground.wasm')
    let instance: WebAssembly.Instance
    try {
      const streamed = await WebAssembly.instantiateStreaming(fetch(url), {})
      instance = streamed.instance
    } catch {
      const resp = await fetch(url)
      if (!resp.ok) throw new Error(`HTTP ${resp.status} loading WebAssembly module`)
      const buf = await resp.arrayBuffer()
      const mod = await WebAssembly.instantiate(buf, {})
      instance = mod.instance
    }
    wasm = instance.exports as unknown as WasmExports
    status.value = 'ready'
    statusMessage.value = 'Rust WebAssembly ready'
    refreshVfs()
  } catch (err) {
    status.value = 'error'
    statusMessage.value =
      err instanceof Error ? `Wasm failed to load: ${err.message}` : 'Wasm failed to load'
  }
})
</script>

<template>
  <div class="pg-shell">
    <div class="pg-toolbar">
      <div class="pg-toolbar-left">
        <label class="pg-label" for="pg-example-select">Example</label>
        <select
          id="pg-example-select"
          v-model="selectedExample"
          class="pg-select"
          @change="loadExample"
        >
          <optgroup v-for="[group, items] in groupedExamples" :key="group" :label="group">
            <option v-for="item in items" :key="item.id" :value="item.id">
              {{ item.label }}
            </option>
          </optgroup>
        </select>
        <span class="pg-status" :class="status">{{ statusMessage }}</span>
      </div>
      <div class="pg-toolbar-actions">
        <button
          type="button"
          class="pg-btn pg-btn-primary"
          :disabled="status !== 'ready'"
          @click="runEditor"
        >
          Run
        </button>
        <button
          type="button"
          class="pg-btn"
          :disabled="status !== 'ready'"
          @click="checkEditorSyntax"
        >
          Check
        </button>
        <button
          v-if="activeVfsFile"
          type="button"
          class="pg-btn"
          :disabled="status !== 'ready'"
          @click="saveEditorToVfs"
        >
          Save file
        </button>
        <button
          type="button"
          class="pg-btn"
          :disabled="status !== 'ready'"
          @click="resetSandbox"
        >
          Reset FS
        </button>
      </div>
    </div>

    <div v-if="suggestions.length" class="pg-suggestions" role="listbox" aria-label="Autocomplete">
      <button
        v-for="item in suggestions"
        :key="item"
        type="button"
        class="pg-suggestion-chip"
        @click="applySuggestion(item)"
      >
        {{ item }}
      </button>
    </div>

    <div class="pg-panes">
      <section class="pg-pane" aria-label="Veysh script editor">
        <header class="pg-pane-head">
          <span>{{ activeVfsFile ?? 'playground.vey' }}</span>
          <span class="pg-hint">Ctrl+Enter to run · Tab to complete</span>
        </header>
        <div class="pg-editor-wrap">
          <div class="pg-gutter" aria-hidden="true">
            <span v-for="n in lineNumbers" :key="n">{{ n }}</span>
          </div>
          <div class="pg-editor-stack">
            <pre ref="highlightEl" class="pg-highlight" aria-hidden="true"><code v-html="highlightedHtml + '\n'"></code></pre>
            <textarea
              ref="editorEl"
              v-model="editorCode"
              class="pg-textarea"
              spellcheck="false"
              autocapitalize="off"
              autocomplete="off"
              autocorrect="off"
              aria-label="Veysh code editor"
              @scroll="syncScroll"
              @keydown="onEditorKeydown"
            />
          </div>
        </div>
      </section>

      <section class="pg-pane" aria-label="Interactive Veysh terminal">
        <header class="pg-pane-head">
          <span>Terminal ({{ cwd }})</span>
          <button type="button" class="pg-link-btn" @click="clearTerminal">Clear</button>
        </header>
        <div ref="termScrollEl" class="pg-term-out">
          <div
            v-for="(entry, i) in termEntries"
            :key="i"
            class="pg-line"
            :class="`pg-${entry.kind}`"
          >
            <span v-if="entry.kind === 'cmd' && entry.prompt" class="pg-prompt">{{ entry.prompt }}</span>
            <pre class="pg-line-text">{{ entry.text }}</pre>
          </div>
        </div>
        <form class="pg-term-form" @submit.prevent="runTerminalInput">
          <span class="pg-prompt-live">veysh &gt;</span>
          <input
            v-model="termInput"
            type="text"
            class="pg-term-input"
            placeholder="Try: list files, read notes.txt, doctor"
            spellcheck="false"
            autocapitalize="off"
            autocomplete="off"
            :disabled="status !== 'ready'"
            aria-label="Terminal command input"
            @keydown="onTermKeydown"
          />
          <button type="submit" class="pg-btn pg-btn-sm" :disabled="status !== 'ready'">
            Enter
          </button>
        </form>
      </section>
    </div>

    <section class="pg-vfs" aria-label="Virtual filesystem explorer">
      <header class="pg-pane-head">
        <span>Virtual Filesystem (click a file to edit)</span>
        <span class="pg-hint">{{ vfsEntries.filter((e) => !e.dir).length }} files</span>
      </header>
      <div class="pg-vfs-list">
        <button
          v-for="entry in vfsEntries"
          :key="entry.path"
          type="button"
          class="pg-vfs-item"
          :class="{ dir: entry.dir, active: activeVfsFile === entry.path }"
          :disabled="entry.dir"
          @click="openVfsFile(entry)"
        >
          <span>{{ entry.path }}{{ entry.dir ? '/' : '' }}</span>
          <span v-if="!entry.dir" class="pg-vfs-size">{{ entry.size }} B</span>
        </button>
      </div>
    </section>

    <p class="pg-footnote">
      Security note: This playground executes Veysh's real Rust lexer, AST parser, SHA-256, TOML parser,
      and a sandboxed interpreter compiled to WebAssembly. Memory and loop budgets are capped, and
      external OS execution (<code>run</code>), host package managers (<code>install</code>), archives,
      and network downloads are blocked.
    </p>
  </div>
</template>
