<script setup lang="ts">
import { withBase } from 'vitepress'
</script>

<template>
  <div class="veysh-home-wrap">
    <img
      class="veysh-wordmark-banner veysh-logo-light"
      :src="withBase('/assets/veysh-wordmark.png')"
      alt="Veysh: One shell. Every OS."
      width="560"
      height="187"
    />
    <img
      class="veysh-wordmark-banner veysh-logo-dark"
      :src="withBase('/assets/veysh-wordmark-dark.png')"
      alt="Veysh: One shell. Every OS."
      width="560"
      height="187"
    />

    <div class="veysh-beta-note">
      <strong>Public Beta (<code>v0.4.0-beta.1</code>):</strong> Veysh is actively developed under
      the MIT License and is <strong>not</strong> yet 1.0 production-ready. It is a portable command
      interpreter and workspace manager, not a kernel, full Bash clone, or OS sandbox.
    </div>

    <div class="veysh-home-grid">
      <section>
        <h2>Readable native commands</h2>
        <p>
          Write everyday automation that stays clear months later across Linux, macOS, Windows, and
          Termux without WSL, virtual machines, or AI services.
        </p>
        <p>
          Built-ins handle files, literal search/replace, pure-Rust <code>.tar.gz</code> and
          <code>.zip</code> archives, SHA-256 hashing, HTTP/HTTPS downloads, system inspection, and
          pipelines in-process.
        </p>
        <div class="veysh-cta-row">
          <a :href="withBase('/guide/commands')">Command reference</a>
          <a :href="withBase('/guide/language')">Language spec</a>
        </div>
      </section>

      <section>
        <h2>One manifest for every OS</h2>
        <p>
          Declare folders, environment variables, required tools, minimum versions, and
          dependency-ordered tasks in a single <code>veysh.toml</code>.
        </p>
        <p>
          Manifests stay untrusted until pinned by SHA-256 (<code>veysh trust</code>). Preview mode
          is default; destructive commands and package installs require explicit <code>--apply</code>.
        </p>
        <div class="veysh-cta-row">
          <a :href="withBase('/guide/workspace')">Universal workspace guide</a>
          <a :href="withBase('/guide/security')">Security model</a>
        </div>
      </section>

      <section>
        <h2>Measured performance (Termux aarch64)</h2>
        <p>
          Real median timings recorded with <code>benchmarks/bench.py</code> against GNU Bash 5.3.20
          on Android 13 (<code>v0.3.0</code> binary, 2.20 MiB). Nushell and desktop OSes are not yet
          measured.
        </p>
        <div class="veysh-table-scroll">
          <table class="veysh-bench-table">
            <thead>
              <tr>
                <th>Workload</th>
                <th class="num">Veysh</th>
                <th class="num">Bash</th>
              </tr>
            </thead>
            <tbody>
              <tr class="win">
                <td>Cold startup</td>
                <td class="num veysh-val">10.38 ms</td>
                <td class="num">12.44 ms</td>
              </tr>
              <tr class="win">
                <td>Loop 1..1000</td>
                <td class="num veysh-val">11.70 ms</td>
                <td class="num">19.92 ms</td>
              </tr>
              <tr class="win">
                <td>50x file ops</td>
                <td class="num veysh-val">34.40 ms</td>
                <td class="num">1399.03 ms</td>
              </tr>
              <tr class="win">
                <td>Search + count (5k lines)</td>
                <td class="num veysh-val">11.66 ms</td>
                <td class="num">19.20 ms</td>
              </tr>
              <tr class="win">
                <td>Peak RSS (<code>VmHWM</code>)</td>
                <td class="num veysh-val">2,948 kB</td>
                <td class="num">3,360 kB</td>
              </tr>
            </tbody>
          </table>
        </div>
        <div class="veysh-cta-row">
          <a :href="withBase('/guide/performance')">Methodology and caveats</a>
        </div>
      </section>

      <section>
        <h2>Learn Veysh in 8 hands-on lessons</h2>
        <p>
          Go from your first <code>say</code> command to automating a complete cross-platform
          <code>starter-kit</code> workspace with reusable <code>.vey</code> scripts and
          <code>veysh.toml</code>.
        </p>
        <p>
          Every lesson includes real verified outputs, practice exercises, collapsible solutions, and
          common mistakes, plus migration tables for Bash, PowerShell, and Nushell users.
        </p>
        <div class="veysh-cta-row">
          <a :href="withBase('/learn/')">Start Lesson 1</a>
          <a :href="withBase('/guide/migration')">Migration guide</a>
        </div>
      </section>
    </div>
  </div>
</template>
