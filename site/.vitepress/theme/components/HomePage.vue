<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { withBase } from 'vitepress'
import media from '../media.json'
import NarrowDiagram from './NarrowDiagram.vue'
import FigureCarousel from './FigureCarousel.vue'
import '../home.css'

type MediaKey = keyof typeof media
type MediaItem = { kind: string; src: string; title: string; captions?: string; alt?: string; narrow?: string }
const item = (key: MediaKey) => media[key] as MediaItem
const url = (path?: string) => (path ? withBase(path) : undefined)
const localDiagramAlt =
  'On your computer: Codex Desktop, the Codex CLI and VS Code reach Docker on the same computer through the engine socket and SSH on loopback. A Runtime Controller registers and launches environments and an optional Radio Hub connects to Slack. Each environment is one container in a contained area whose access is set from outside; in strong mode a setup instance installs its rules and the native host controller passes only allowed servers, ports and protocols.'

// One video plays at a time. A closed player is unloaded, not just paused: a
// player removed before its video loaded would otherwise start by itself,
// unseen and unstoppable, once the download caught up.
const home = ref<HTMLElement>()
function unload(video: HTMLVideoElement | null | undefined) {
  if (!video) return
  video.pause()
  video.removeAttribute('src')
  video.load()
}
function startWhenReady(event: Event, at: number) {
  const video = event.target as HTMLVideoElement
  if (!video.isConnected) return unload(video)
  if (at > 0) video.currentTime = at
  video.play().catch(() => {})
}
function pauseOthers(event: Event) {
  for (const video of home.value?.querySelectorAll('video') ?? []) {
    if (video !== event.target) video.pause()
  }
}
onMounted(() => home.value?.addEventListener('play', pauseOthers, true))
onBeforeUnmount(() => home.value?.querySelectorAll('video').forEach(unload))

// The launch film plays in place of its poster, from the start or from a
// chapter. Every play gets a fresh player; closing unloads it and puts the
// poster back at once, as the page first looked.
const chapters = [
  { at: 15, time: '0:15', text: 'Start a task in Codex Desktop, then close the laptop' },
  { at: 23, time: '0:23', text: 'Slack pings your phone' },
  { at: 33, time: '0:33', text: 'Carry on in Codex Remote' },
  { at: 39.7, time: '0:40', text: 'Next morning, the CLI and VS Code' },
  { at: 48.3, time: '0:48', text: 'Your own private cloud' },
]
const filmOn = ref(false)
const filmPlay = ref(0)
const filmVideo = ref<HTMLVideoElement>()
const posterButton = ref<HTMLButtonElement>()
let filmStart = 0
function playFilm(at = 0) {
  filmStart = at
  filmPlay.value++
  filmOn.value = true
}
function closeFilm() {
  unload(filmVideo.value)
  filmOn.value = false
  nextTick(() => posterButton.value?.focus({ preventScroll: true }))
}

// Every other video and screenshot opens in one dialog, each time with a
// fresh player. The browser reports a closed dialog a moment later, so
// closing resets the player at once; Escape and the close event reset it too.
const dialog = ref<HTMLDialogElement>()
const shown = ref<MediaKey | null>(null)
let dialogStart = 0
async function open(key: MediaKey, at = 0) {
  reset()
  await nextTick()
  dialogStart = at
  shown.value = key
  document.documentElement.classList.add('ss-dialog-open')
  await nextTick()
  if (!dialog.value?.open) dialog.value?.showModal()
}
function reset() {
  unload(dialog.value?.querySelector('video'))
  shown.value = null
  document.documentElement.classList.remove('ss-dialog-open')
}
function close() {
  reset()
  dialog.value?.close()
}
function onDialogClick(event: MouseEvent) {
  if (event.target === dialog.value) close()
}

// Illustrative project files for the shopfront example.
const dockerfile = `FROM ghcr.io/littleware/spacesuit@sha256:175e43fccaf8db69f5f5eb46a1057a5285c3fc7b1686051a054a3dc1ed1f5f5d

USER root
RUN apk add --no-cache nodejs-22 npm postgresql-17 chromium

WORKDIR /workspace
USER developer`
const projectYaml = `schema_version: "1"
project:
  name: shopfront
workspace:
  mode: remote
  repository:
    url: git@github.com:orbit-labs/shopfront.git
    ref: branch:main
container:
  compose_build: true
  engine:
    host: deny
network:
  mode: default-allow
radio:
  enabled: true`
const files = {
  dockerfile: { path: '.devcontainer/Dockerfile', text: dockerfile, html: highlightDockerfile(dockerfile) },
  yaml: { path: '.devcontainer/spacesuit.yaml', text: projectYaml, html: highlightYaml(projectYaml) },
}

const copied = ref('')
async function copy(id: string, text: string) {
  try {
    await navigator.clipboard.writeText(text)
    copied.value = id
  } catch {
    copied.value = ''
  }
  setTimeout(() => (copied.value = ''), 1600)
}

function escape(text: string) {
  return text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
}
function highlightDockerfile(text: string) {
  return text
    .split('\n')
    .map((line) => {
      if (line.trimStart().startsWith('#')) return `<span class="t-d">${escape(line)}</span>`
      const match = line.match(/^([A-Z]+)(\s.*)?$/)
      return match ? `<span class="t-k">${match[1]}</span>${escape(match[2] ?? '')}` : escape(line)
    })
    .join('\n')
}
function highlightYaml(text: string) {
  return text
    .split('\n')
    .map((line) => {
      const match = line.match(/^(\s*(?:- )?)([\w.]+:)(.*)$/)
      if (!match) return escape(line)
      const value = escape(match[3]).replace(/(".*?")/g, '<span class="t-s">$1</span>')
      return `${match[1]}<span class="t-k">${match[2]}</span>${value}`
    })
    .join('\n')
}
</script>

<template>
  <div ref="home" class="ss-home">
    <section class="hero on-dark" aria-labelledby="hero-title">
      <div class="ss-wrap">
        <h1 id="hero-title" class="display hero-title">
          <span>Equip your agents.</span>
          <span>Set the rules.</span>
          <span class="hl">Pick up anywhere.</span>
        </h1>
        <div class="grid hero-body">
          <p class="hero-sub">Change your interface, not your workspace.</p>
          <div class="hero-side">
            <p class="hero-lede">
              Spacesuit gives your coding agents a complete, reproducible workstation for a real project, with exactly
              the access you allow. It works alongside the official Codex apps: start a task in Codex Desktop, pick it
              up in the Codex CLI, on your phone with Codex Remote, or in Slack, and open the same workspace in VS Code.
            </p>
            <div class="hero-ctas">
              <a class="btn btn-primary" :href="withBase('/install')">
                Get started
                <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8h9.5M8.5 4l4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" /></svg>
              </a>
              <a class="btn btn-ghost" href="https://github.com/littleware/spacesuit">View on GitHub</a>
            </div>
            <dl class="stamp" aria-label="Project facts">
              <div><dt>License</dt><dd>Apache-2.0</dd></div>
              <div><dt>CLI</dt><dd>Rust</dd></div>
              <div><dt>Runs on</dt><dd>macOS · Windows</dd></div>
            </dl>
          </div>
        </div>

        <div class="poster-wrap">
          <div class="poster" :class="{ playing: filmOn }">
            <template v-if="!filmOn">
              <button ref="posterButton" class="poster-main" type="button" aria-label="Play the launch film, Close the laptop. Keep working." @click="playFilm(0)">
                <span class="poster-kicker"><span class="light" aria-hidden="true"></span>Launch film</span>
                <span class="poster-foot">
                  <span class="display poster-title"><span>Close the laptop.</span> <span>Keep working.</span></span>
                  <span class="poster-cta">
                    <span class="play" aria-hidden="true"><svg viewBox="0 0 10 12"><path d="M0 0v12l10-6z" /></svg></span>
                    Watch the film <span class="poster-len">1:15</span>
                  </span>
                </span>
              </button>
              <ol class="chapters" aria-label="Chapters">
                <li v-for="chapter in chapters" :key="chapter.at">
                  <button type="button" @click="playFilm(chapter.at)">
                    <span class="n">{{ chapter.time }}</span>{{ chapter.text }}
                  </button>
                </li>
              </ol>
            </template>
            <template v-else>
              <video :key="filmPlay" ref="filmVideo" class="poster-video" :src="url(media.film.src)" controls playsinline preload="auto" @loadedmetadata="startWhenReady($event, filmStart)">
                <track kind="captions" srclang="en" label="English" :src="url(media.film.captions)" />
              </video>
              <button class="film-close" type="button" aria-label="Close the film" @click="closeFilm">
                <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" /></svg>
              </button>
            </template>
          </div>
        </div>
      </div>
    </section>

    <section id="anywhere" class="section anywhere" aria-labelledby="anywhere-title">
      <div class="ss-wrap">
        <div class="grid">
          <div class="head">
            <h2 id="anywhere-title" class="display">Pick up anywhere.</h2>
            <p class="lede">
              Every interface opens the same environment. Start in Codex Desktop, answer its question from your phone, and
              carry on in VS Code tomorrow. Slack pings you when the agent needs you, so you never have to keep checking.
            </p>
          </div>
          <div class="anywhere-main">
            <ul class="ifaces">
              <li>
                <span class="light" aria-hidden="true"></span><b>Codex Desktop</b>
                <span class="iface-d">Connects over SSH, or through Codex Remote.</span>
                <button class="see" type="button" @click="open('desktop')">See it</button>
              </li>
              <li>
                <span class="light" aria-hidden="true"></span><b>Codex CLI</b>
                <span class="iface-d">Opens with <code>spacesuit launch --connect</code>.</span>
              </li>
              <li>
                <span class="light" aria-hidden="true"></span><b>Codex Remote</b>
                <span class="iface-d">Pair your phone once. The task comes with you.</span>
                <button class="see" type="button" @click="open('remote')">See it</button>
              </li>
              <li>
                <span class="light" aria-hidden="true"></span><b>VS Code</b>
                <span class="iface-d">Same files, Git state and running services.</span>
                <button class="see" type="button" @click="open('vscode')">See it</button>
              </li>
              <li>
                <span class="light" aria-hidden="true"></span><b>Slack</b>
                <span class="iface-d">Any device. It pings you when the agent needs an answer or an approval.</span>
                <button class="see" type="button" @click="open('slackHome')">See it</button>
              </li>
            </ul>
            <div class="carry">
              <p class="ss-label carry-label">What carries across</p>
              <p><strong>The workspace</strong>The repository, uncommitted changes, tools, services and saved state stay in one environment.</p>
              <p><strong>The conversation</strong>Codex Desktop, the Codex CLI, Codex Remote and Slack resume the same Codex thread. Slack never rebuilds it from chat history.</p>
              <p><strong>One condition</strong>The machine or cluster that runs the environment has to stay on and online.</p>
            </div>
          </div>
          <div class="phone-col">
            <figure class="phone" aria-label="A phone lock screen with Spacesuit notifications from Slack: shopfront needs an answer, and later a reply is ready.">
              <div class="phone-screen">
                <p class="phone-date">Tuesday, October 13</p>
                <p class="phone-time">22:18</p>
                <div class="notes">
                  <div class="note note-later">
                    <span class="note-icon" aria-hidden="true"></span>
                    <div>
                      <p class="note-top"><span>Spacesuit in #shopfront</span><time>now</time></p>
                      <p class="note-title">Project: shopfront · Task: Fix the failing checkout discount test · Reply ready</p>
                      <p class="note-body">Seeded the fixture orders. All 42 checkout tests pass.</p>
                    </div>
                  </div>
                  <div class="note note-first">
                    <span class="note-icon" aria-hidden="true"></span>
                    <div>
                      <p class="note-top"><span>Spacesuit in #shopfront</span><time>4m ago</time></p>
                      <p class="note-title">Project: shopfront · Task: Fix the failing checkout discount test · Answer needed</p>
                      <p class="note-body">Your answer needed: The test database is empty. Seed it with the fixture orders?</p>
                    </div>
                  </div>
                </div>
              </div>
            </figure>
            <div class="media-links">
              <button class="clip" type="button" @click="open('pings')">
                <span class="clip-play" aria-hidden="true"><svg viewBox="0 0 10 12"><path d="M0 0v12l10-6z" /></svg></span>
                <span class="clip-text"><span class="clip-kind">Video · 0:26</span><span class="clip-title">It pings you when it needs you</span></span>
              </button>
              <button class="see see-wide" type="button" @click="open('slackQuestion')">Answer from Slack</button>
            </div>
          </div>
        </div>
      </div>
    </section>

    <section id="cluster" class="night on-night" aria-labelledby="cluster-title">
      <div class="ss-wrap">
        <div class="grid">
          <div class="head">
            <p class="eyebrow"><span class="light" aria-hidden="true"></span>On your Kubernetes cluster</p>
            <h2 id="cluster-title" class="display">Close the laptop.</h2>
          </div>
          <p class="lede side">
            Move your environments to your own cluster and they keep working with every personal machine switched off.
            Start a task from Slack, check in from your phone, and pick it up at your desk in the morning.
          </p>
        </div>

        <figure class="cloud" aria-labelledby="cloud-caption">
          <p class="lane lane-clients">Your devices</p>
          <ul class="clients">
            <li>Codex Desktop</li>
            <li>Codex CLI</li>
            <li>Codex Remote <small>phone</small></li>
            <li>VS Code</li>
            <li>Slack</li>
          </ul>
          <div class="cloud-arrow" aria-hidden="true"><span>Same task</span></div>
          <p class="lane lane-cluster">Your cluster</p>
          <div class="cluster">
            <div class="cluster-sys">
              <div class="node"><span class="light" aria-hidden="true"></span>Runtime Controller</div>
              <div class="node">Radio Hub<small>Optional</small></div>
            </div>
            <div class="envs">
              <div v-for="env in [['shopfront', 'default'], ['shopfront', 'fresh'], ['docs-site', 'default']]" :key="env.join()" class="env">
                <p class="env-top"><span class="light" aria-hidden="true"></span>{{ env[0] }}</p>
                <p class="env-meta">
                  <svg class="disk" viewBox="0 0 16 16" aria-hidden="true"><rect x="1.75" y="3.25" width="12.5" height="9.5" rx="2.5" fill="none" stroke="currentColor" stroke-width="1.5" /><circle cx="11" cy="8" r="1.2" fill="currentColor" /></svg>
                  {{ env[1] }} · own disk
                </p>
              </div>
            </div>
            <p class="cluster-note">Each environment is one Pod with its own disk.</p>
          </div>
          <p class="laptop"><svg class="dash" aria-hidden="true"><rect /></svg>Your laptop <small>Closed</small></p>
          <figcaption id="cloud-caption" class="sr-only">
            Codex Desktop, the Codex CLI, Codex Remote on a phone, VS Code and Slack all reach the same environments on
            your Kubernetes cluster, where a Runtime Controller and an optional Radio Hub run beside one Pod per
            environment, each with its own disk. Your laptop can stay closed.
          </figcaption>
        </figure>

        <div class="see-row">
          <button class="see" type="button" @click="open('newTask')">Start a task from Slack</button>
          <button class="see" type="button" @click="open('projects')">Your projects in Slack</button>
          <button class="see" type="button" @click="open('cloudDiagram')">The full diagram</button>
        </div>

        <div class="grid facts">
          <div class="fact">
            <h3>One command sets it up</h3>
            <code>spacesuit runtime add home-lab</code>
            <p>Connect to an existing Linux ARM64 or AMD64 cluster. Spacesuit prepares the services, storage and network rules.</p>
          </div>
          <div class="fact">
            <h3>Choose a runtime</h3>
            <code>runtime: home-lab</code>
            <p>Name the runtime in your project file and run <code>spacesuit project register</code>. Leave it out to use Docker.</p>
          </div>
          <div class="fact">
            <h3>Your workspace persists</h3>
            <p>Installed tools and project files survive a restart or a move to another node. Removing the environment deletes its disk.</p>
          </div>
        </div>

        <div class="after">
          <button class="clip" type="button" @click="open('cloud')">
            <span class="clip-play" aria-hidden="true"><svg viewBox="0 0 10 12"><path d="M0 0v12l10-6z" /></svg></span>
            <span class="clip-text"><span class="clip-kind">Tutorial · 1:15</span><span class="clip-title">Set up your private cloud</span></span>
          </button>
        </div>
      </div>
    </section>

    <section id="built" class="section built" aria-labelledby="built-title">
      <div class="ss-wrap">
        <div class="grid">
          <div class="head">
            <h2 id="built-title" class="display">Built for the job.</h2>
            <p class="lede">
              Ask your agent to set up the project. A skill that comes with Spacesuit shows it how. It reads what the
              project uses and writes the tools it needs into a Dockerfile and <code>spacesuit.yaml</code>: compilers,
              databases, browsers and test suites.
            </p>
            <ul class="ticks">
              <li><span class="light" aria-hidden="true"></span><span><strong>Set up by your agent.</strong> One request. It works out the tools from the project itself, and you review the change like any other.</span></li>
              <li><span class="light" aria-hidden="true"></span><span><strong>Defined with the project.</strong> Every new environment starts the same way, so the agent's tools match yours.</span></li>
              <li><span class="light" aria-hidden="true"></span><span><strong>Plain files, if you want them.</strong> Edit the Dockerfile and settings yourself any time. An unknown setting stops the launch before anything starts.</span></li>
            </ul>
            <div class="after">
              <button class="clip" type="button" @click="open('built')">
                <span class="clip-play" aria-hidden="true"><svg viewBox="0 0 10 12"><path d="M0 0v12l10-6z" /></svg></span>
                <span class="clip-text"><span class="clip-kind">Tutorial · 1:15</span><span class="clip-title">Built for your project</span></span>
              </button>
            </div>
          </div>

          <div class="plate files-plate">
            <p class="example-note">Example files for Shopfront. Use your repository and the base image digest for your release.</p>
            <div v-for="(file, key) in files" :key="key" class="file">
              <div class="plate-head">
                <span class="plate-name file-name">{{ file.path }}</span>
                <button class="copy" type="button" :aria-label="copied === key ? `Copied ${file.path}` : `Copy ${file.path}`" @click="copy(key, file.text)">{{ copied === key ? 'Copied' : 'Copy' }}</button>
              </div>
              <!-- eslint-disable-next-line vue/no-v-html -->
              <pre tabindex="0" role="region" :aria-label="file.path" :class="{ 'wrap-lines': key === 'dockerfile' }" v-html="file.html"></pre>
            </div>
          </div>
        </div>
      </div>
    </section>

    <section id="rules" class="section rules" aria-labelledby="rules-title">
      <div class="ss-wrap">
        <div class="grid">
          <div class="head">
            <h2 id="rules-title" class="display">Set the rules.</h2>
          </div>
          <p class="lede side">
            An environment reaches only what you allow. <code>spacesuit policy</code> shows exactly what that is, and never
            prints a secret.
          </p>
        </div>
        <div class="grid points">
          <div v-for="point in [
            ['Files', 'Share host folders one path at a time, read-only or read-write. The rest of your computer stays out of reach.'],
            ['Credentials', 'Tokens and keys go only where you declare them. Their values never land in configuration, plans or logs.'],
            ['Network', 'In strong mode every connection is refused unless you allow its destination and port. The agent cannot change the rules from inside.'],
          ]" :key="point[0]" class="point">
            <svg class="gate-glyph" viewBox="0 0 96 32" aria-hidden="true"><path class="wire" d="M2 16H33M63 16H84" /><path class="tip" d="M83 9.5 94 16 83 22.5Z" /><rect class="port" x="34" y="3" width="28" height="26" rx="8" /></svg>
            <h3>{{ point[0] }}</h3>
            <p>{{ point[1] }}</p>
          </div>
        </div>
        <div class="plate">
          <div class="plate-head">
            <span class="plate-name"><span class="light" aria-hidden="true"></span>Terminal</span>
            <span class="plate-note">shopfront · excerpt</span>
            <button class="copy" type="button" @click="copy('policy', 'spacesuit policy')">{{ copied === 'policy' ? 'Copied' : 'Copy' }}</button>
          </div>
<pre tabindex="0" role="region" aria-label="Project policy example"><span class="t-p">$ </span><span class="t-c">spacesuit policy</span>
policy sha256:5f0c9e1d7a42b6c3e8f1a0d94b7c2e65f3a1d8c0b9e4f7a2c6d1e8b3f5a90c7d
capabilities.credentials.authentication <span class="t-d">requested=true effective=true</span> <span class="t-k">realized=granted</span> <span class="t-y">verified=verified</span> <span class="t-d">reason=realization-matched</span>
capabilities.credentials.secrets <span class="t-d">requested=false effective=false realized=denied</span> <span class="t-y">verified=verified</span> <span class="t-d">reason=realization-matched</span>
capabilities.engines.host <span class="t-d">requested=false effective=false realized=denied</span> <span class="t-y">verified=verified</span> <span class="t-d">reason=realization-matched</span>
capabilities.hostInputs.liveReadWrite <span class="t-d">requested=false effective=false realized=denied</span> <span class="t-y">verified=verified</span> <span class="t-d">reason=realization-matched</span>
capabilities.network.egress <span class="t-d">requested=true effective=true</span> <span class="t-k">realized=granted</span> <span class="t-y">verified=verified</span> <span class="t-d">reason=realization-matched</span>
capabilities.network.ingress <span class="t-d">requested=false effective=false realized=denied</span> <span class="t-y">verified=verified</span> <span class="t-d">reason=realization-matched</span>
capabilities.privilege.runtime.privileged <span class="t-d">requested=false effective=false realized=denied</span> <span class="t-y">verified=verified</span> <span class="t-d">reason=realization-matched</span>
<span class="t-y">residual-authority-expansions=0</span></pre>
        </div>
        <p class="after"><a class="text-link" :href="withBase('/security')">How Spacesuit enforces the rules, and where they stop</a></p>
      </div>
    </section>

    <section id="done" class="section done" aria-labelledby="done-title">
      <div class="ss-wrap">
        <div class="grid">
          <div class="plate">
            <div class="plate-head">
              <span class="plate-name"><span class="light" aria-hidden="true"></span>Terminal</span>
              <span class="plate-note">shopfront · preview, nothing removed</span>
              <button class="copy" type="button" @click="copy('remove', 'spacesuit remove --dry-run')">{{ copied === 'remove' ? 'Copied' : 'Copy' }}</button>
            </div>
<pre tabindex="0" role="region" aria-label="Removal preview"><span class="t-p">$ </span><span class="t-c">spacesuit remove --dry-run</span>
<span class="t-b">Remove Spacesuit environment</span>

  <span class="t-d">Project:</span> shopfront
  <span class="t-d">Session:</span> default
  <span class="t-d">Components:</span> compute, workspace, codex-session, engine
  <span class="t-d">Resources to remove:</span>
    - Container: spacesuit-shopfront-default
    - Network: spacesuit-shopfront-default
  <span class="t-d">Resources retained:</span> <span class="t-y">0</span>
  <span class="t-d">Shared services:</span> retained</pre>
          </div>
          <div class="head">
            <h2 id="done-title" class="display">Done? Delete&nbsp;it.</h2>
            <p class="lede">
              Everything the agent installs, downloads, caches and writes inside the environment goes away with
              <code>spacesuit remove</code>. There are no stray files to hunt down on your computer.
            </p>
            <dl class="leftover">
              <div><dt>Goes</dt><dd>The container, its network, the workspace and the Codex history.</dd></div>
              <div><dt>Stays</dt><dd>Your own folders, the project's image and build cache, and Codex Desktop's saved connection.</dd></div>
            </dl>
            <div class="after">
              <button class="clip" type="button" @click="open('delete')">
                <span class="clip-play" aria-hidden="true"><svg viewBox="0 0 10 12"><path d="M0 0v12l10-6z" /></svg></span>
                <span class="clip-text"><span class="clip-kind">Video · 0:26</span><span class="clip-title">Done? Delete it.</span></span>
              </button>
            </div>
          </div>
        </div>
      </div>
    </section>

    <section id="talk" class="section talk" aria-labelledby="talk-title">
      <div class="ss-wrap">
        <div class="grid">
          <div class="head">
            <h2 id="talk-title" class="display">Agents that talk.</h2>
            <p class="lede">
              Turn on collaboration and the agents on a project can ask each other questions in a private Slack
              discussion. Each discussion gets its own thread, and you can read along and step in.
            </p>
            <p class="after aside-note">Off until you turn it on for a project with <code>radio.collaboration.enabled</code>.</p>
            <div class="after">
              <button class="clip" type="button" @click="open('agents')">
                <span class="clip-play" aria-hidden="true"><svg viewBox="0 0 10 12"><path d="M0 0v12l10-6z" /></svg></span>
                <span class="clip-text"><span class="clip-kind">Video · 0:36</span><span class="clip-title">Agents that talk to each other</span></span>
              </button>
            </div>
          </div>
          <figure class="thread" aria-label="A private Slack discussion: the checkout task asks the export task about a field, the owner decides, and both agents confirm.">
            <div class="thread-head">
              <svg class="lock" viewBox="0 0 16 16" aria-hidden="true"><rect x="3" y="7" width="10" height="7" rx="2" fill="none" stroke="currentColor" stroke-width="1.5" /><path d="M5.5 7V5.25a2.5 2.5 0 0 1 5 0V7" fill="none" stroke="currentColor" stroke-width="1.5" /></svg>
              <span class="thread-name">spacesuit-agents-4be1f0c9a2-q7</span>
              <small>4 replies</small>
            </div>
            <div class="msgs">
              <div class="msg">
                <span class="avatar avatar-app" aria-hidden="true"></span>
                <div>
                  <p class="msg-who">Spacesuit <span class="app">App</span> <span>21:31</span></p>
                  <p>Checkout task here. Does the order export read <code>order.discountCents</code>? I am changing how line discounts are applied.</p>
                </div>
              </div>
              <div class="thread-reply">
                <div class="msg">
                  <span class="avatar avatar-app" aria-hidden="true"></span>
                  <div>
                    <p class="msg-who">Spacesuit <span class="app">App</span> <span>21:32</span></p>
                    <p>Export task: yes. <code>exporter.ts</code> writes discountCents to the Discount column. If its meaning changes, the CSV will be wrong.</p>
                  </div>
                </div>
                <div class="msg">
                  <span class="avatar avatar-you" aria-hidden="true">SR</span>
                  <div>
                    <p class="msg-who">Sam Rivera <span>21:34</span></p>
                    <p>Keep discountCents as the total. Add a discountApplied flag instead.</p>
                  </div>
                </div>
                <div class="msg">
                  <span class="avatar avatar-app" aria-hidden="true"></span>
                  <div>
                    <p class="msg-who">Spacesuit <span class="app">App</span> <span>21:41</span></p>
                    <p>Checkout task: done. discountCents is unchanged and discountApplied is added. 42 tests pass.</p>
                  </div>
                </div>
                <div class="msg">
                  <span class="avatar avatar-app" aria-hidden="true"></span>
                  <div>
                    <p class="msg-who">Spacesuit <span class="app">App</span> <span>21:42</span></p>
                    <p>Export task: confirmed on my side. 44 tests pass.</p>
                  </div>
                </div>
              </div>
            </div>
            <button class="see thread-see" type="button" @click="open('discussion')">See it in Slack</button>
          </figure>
        </div>
      </div>
    </section>

    <section id="soon" class="section soon" aria-labelledby="soon-title">
      <div class="ss-wrap">
        <div class="grid">
          <div class="head">
            <h2 id="soon-title" class="display">Coming soon.</h2>
            <p class="lede">Spacesuit launches with Codex and Slack. More agents, and more places to reach them, are on the way.</p>
          </div>
        </div>
        <div class="grid soon-groups">
          <div class="soon-group">
            <p class="ss-label group-label">Agent harnesses</p>
            <div class="cards cards-2">
              <div class="planned">
                <svg class="dash" aria-hidden="true"><rect /></svg>
                <p class="cap">Coming soon</p>
                <h3>Claude</h3>
                <p>A harness built on the Claude Agent SDK. Use it from Claude Code and Claude Desktop.</p>
              </div>
              <div class="planned">
                <svg class="dash" aria-hidden="true"><rect /></svg>
                <p class="cap">Coming soon</p>
                <h3>Pi</h3>
                <p>A Pi harness, with its own Pi clients.</p>
              </div>
              <p class="mix"><strong>Mix and match.</strong> Run a different harness in each environment. Slack works with every one of them.</p>
            </div>
          </div>
          <div class="soon-group">
            <p class="ss-label group-label">Places to reach your agents</p>
            <div class="chips">
              <p v-for="provider in ['Discord', 'Matrix', 'Telegram', 'Teams']" :key="provider" class="chip">
                <svg class="dash" aria-hidden="true"><rect /></svg>{{ provider }} <small>Soon</small>
              </p>
            </div>
            <p class="note-small">Each one connects with its own app and credentials, alongside Slack.</p>
          </div>
        </div>
      </div>
    </section>

    <section id="how" class="section how" aria-labelledby="how-title">
      <div class="ss-wrap">
        <div class="grid">
          <div class="head">
            <h2 id="how-title" class="display">How it works.</h2>
          </div>
        </div>
        <ol class="grid steps">
          <li>
            <span class="num" aria-hidden="true">1</span>
            <h3>Describe the project</h3>
            <p><code>.devcontainer/spacesuit.yaml</code> defines the workspace and outside access. The project's Dockerfile and Dev Containers files define its tools.</p>
          </li>
          <li>
            <span class="num" aria-hidden="true">2</span>
            <h3>Let Spacesuit build it</h3>
            <p>Spacesuit creates the environment, checks that it matches the project settings, and keeps credentials and access within the limits you chose.</p>
          </li>
          <li>
            <span class="num" aria-hidden="true">3</span>
            <h3>Use the interface that fits</h3>
            <p>Open Codex Desktop, the Codex CLI or VS Code, continue from your phone with Codex Remote, or use Slack. Each works with the same environment.</p>
          </li>
        </ol>
        <FigureCarousel class="diagram" :labels="['Docker', 'Kubernetes']">
          <figure>
            <NarrowDiagram />
            <img class="ss-light-only" :src="url('/media/diagrams/spacesuit-on-your-computer-light.svg')" width="1280" height="800" loading="lazy" :alt="localDiagramAlt" />
            <img class="ss-dark-only" :src="url('/media/diagrams/spacesuit-on-your-computer-dark.svg')" width="1280" height="800" loading="lazy" :alt="localDiagramAlt" />
            <figcaption>
              <span>The official Codex apps stay on your devices. The agent's tools run inside the environment.</span>
              <a class="text-link" :href="withBase('/docs/concepts/how-it-works')">How Spacesuit works, in detail</a>
            </figcaption>
          </figure>
          <figure>
            <NarrowDiagram cluster />
            <img class="ss-light-only" :src="url('/media/diagrams/spacesuit-private-cloud-light.svg')" width="1280" height="800" loading="lazy" :alt="item('cloudDiagram').alt" />
            <img class="ss-dark-only" :src="url('/media/diagrams/spacesuit-private-cloud-dark.svg')" width="1280" height="800" loading="lazy" :alt="item('cloudDiagram').alt" />
            <figcaption>
              <span>On your own cluster, each environment is one Pod with its own disk, and your computer can be off.</span>
            </figcaption>
          </figure>
        </FigureCarousel>
      </div>
    </section>

    <section id="open-source" class="band on-yellow" aria-labelledby="oss-title">
      <div class="ss-wrap">
        <div class="grid">
          <svg class="band-mark" viewBox="-13.84 -2 104 104" aria-hidden="true"><path d="M75.45 71.12C78 78.66 74.87 86.96 67.97 90.94L57.72 96.86C46.53 103.32 32.22 99.49 25.76 88.3L4.03 50.67C-4.27 36.28 0.66 17.88 15.05 9.57L26.97 2.69C32.18-0.32 38.45-0.83 44.08 1.29C49.7 3.41 54.07 7.94 56 13.63L43.33 17.91C42.69 16.02 41.23 14.51 39.36 13.8C37.49 13.09 35.39 13.26 33.66 14.27L21.73 21.15C13.74 25.77 11 35.99 15.61 43.98L37.34 81.61C40.11 86.41 46.24 88.05 51.04 85.28L61.29 79.37C62.67 78.57 63.29 76.91 62.78 75.4ZM47.02 21.08L55.44 18.23C56.49 17.87 57.63 18.44 57.98 19.49L73.63 65.73C73.83 66.32 73.64 66.98 73.16 67.38C72.68 67.77 72 67.83 71.46 67.52C55.81 58.63 45.75 42.4 44.75 24.43C44.67 22.93 45.6 21.56 47.02 21.08Z" /></svg>
          <div class="band-body">
            <h2 id="oss-title" class="display">Open source.</h2>
            <p class="lede">Spacesuit runs on your machine or your own cluster. There is no Spacesuit cloud between you and your agents, and nothing to sign up for.</p>
            <div class="band-facts">
              <p><strong>Apache-2.0</strong><span>Read it, change it, run it.</span></p>
              <p><strong>Your hardware</strong><span>Your computer or your Kubernetes cluster.</span></p>
              <p><strong>No middleman</strong><span>No Spacesuit service in the path.</span></p>
            </div>
            <div class="band-ctas">
              <a class="btn btn-primary" :href="withBase('/install')">
                Get started
                <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8h9.5M8.5 4l4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" /></svg>
              </a>
              <a class="btn btn-ghost" href="https://github.com/littleware/spacesuit">View on GitHub</a>
            </div>
          </div>
        </div>
      </div>
    </section>

    <section id="faq" class="section faq-section" aria-labelledby="faq-title">
      <div class="ss-wrap">
        <div class="grid faq">
          <h2 id="faq-title" class="display">Questions.</h2>
          <dl class="faq-list">
            <div>
              <dt>Does my computer need to be on?</dt>
              <dd>With Docker, yes. The environment runs on your computer, so it has to be awake and online. With Kubernetes, no. The environment runs on your cluster, so you can close the laptop.</dd>
            </div>
            <div>
              <dt>Does it replace Codex?</dt>
              <dd>No. The official Codex runs inside the environment, and you keep using the official Codex apps. Spacesuit gives Codex a better place to work.</dd>
            </div>
            <div>
              <dt>Does it help with usage limits?</dt>
              <dd>It helps you use the limits you have. If your plan resets usage every five hours, start the next task from your phone or Slack when the window resets, not when you're back at your desk. On Kubernetes, the agent keeps working while your laptop is closed. Your plan's limits still apply.</dd>
            </div>
            <div>
              <dt>What does Slack see?</dt>
              <dd>The messages, files and notifications that go through it. Slack is not end-to-end encrypted. The environment never receives your Slack tokens, and nothing sent from Slack can change what an environment may reach.</dd>
            </div>
            <div>
              <dt>Which platforms are supported?</dt>
              <dd>
                macOS on Apple silicon or Intel with OrbStack or Docker Desktop, and Windows 10 x64 with Docker Desktop.
                Environments can also run on your own Kubernetes cluster. See the
                <a :href="withBase('/docs/reference/platform-matrix')">platform matrix</a>.
              </dd>
            </div>
          </dl>
        </div>
      </div>
    </section>

    <dialog ref="dialog" class="ss-media" :aria-label="shown ? item(shown).title : 'Media'" @cancel="reset" @close="reset" @click="onDialogClick">
      <div v-if="shown" class="ss-media-frame" :class="item(shown).kind">
        <div class="ss-media-bar">
          <p>{{ item(shown).title }}</p>
          <button class="ss-media-close" type="button" aria-label="Close" @click="close">
            <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" /></svg>
          </button>
        </div>
        <video v-if="item(shown).kind === 'video'" :key="shown" :src="url(item(shown).src)" controls playsinline preload="auto" @loadedmetadata="startWhenReady($event, dialogStart)">
          <track v-if="item(shown).captions" kind="captions" srclang="en" label="English" :src="url(item(shown).captions)" />
        </video>
        <picture v-else :key="shown" :class="{ 'wide-diagram': shown === 'cloudDiagram' }">
          <source v-if="item(shown).narrow" media="(max-width: 760px)" :srcset="url(item(shown).narrow)" />
          <img :src="url(item(shown).src)" :alt="item(shown).alt" />
        </picture>
        <NarrowDiagram v-if="shown === 'cloudDiagram'" cluster tabindex="0" role="region" aria-label="Kubernetes hosting" />
      </div>
    </dialog>
  </div>
</template>
