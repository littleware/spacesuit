<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute } from 'vitepress'

// Opens a screenshot or diagram from the page content larger, over the page.
// Only images that would grow by at least a quarter get the magnifier: a
// diagram may fill the screen, a screenshot stops at its own pixel size, and an
// image the page already shows close to that size gets none.
const IMAGES = '.vp-doc img'
const GAIN = 1.25
// The dialog's padding and caption line, which the enlarged image cannot use.
const ROOM_X = 48
const ROOM_Y = 116

interface Shown {
  src: string
  alt: string
  caption: string
  vector: boolean
}

const route = useRoute()
const dialog = ref<HTMLDialogElement>()
const shown = ref<Shown | null>(null)
let observer: ResizeObserver | undefined

const isVector = (img: HTMLImageElement) => /\.svg(?:[?#]|$)|^data:image\/svg/i.test(img.currentSrc)

function update(img: HTMLImageElement) {
  const host = (img.closest('picture') ?? img).parentElement
  if (!host) return
  const full = isVector(img) ? Infinity : img.naturalWidth
  const larger = Math.min(full, window.innerWidth - ROOM_X, ((window.innerHeight - ROOM_Y) * img.clientWidth) / img.clientHeight)
  if (img.complete && img.clientHeight > 0 && !img.closest('a') && larger >= img.clientWidth * GAIN) {
    host.classList.add('ss-zoom-host')
    host.style.setProperty('--ss-zoom-x', `${img.offsetLeft + img.offsetWidth}px`)
    host.style.setProperty('--ss-zoom-y', `${img.offsetTop}px`)
    img.classList.add('ss-zoomable')
    img.tabIndex = 0
    img.setAttribute('role', 'button')
    img.setAttribute('aria-label', `Enlarge image: ${img.alt}`)
  } else if (img.classList.contains('ss-zoomable')) {
    host.classList.remove('ss-zoom-host')
    img.classList.remove('ss-zoomable')
    img.removeAttribute('tabindex')
    img.removeAttribute('role')
    img.removeAttribute('aria-label')
  }
}

function scan() {
  observer?.disconnect()
  document.querySelectorAll<HTMLImageElement>(IMAGES).forEach((img) => observer?.observe(img))
}

function onLoad(event: Event) {
  if (event.target instanceof HTMLImageElement && event.target.matches(IMAGES)) update(event.target)
}

function onResize() {
  document.querySelectorAll<HTMLImageElement>(IMAGES).forEach(update)
}

function onActivate(event: MouseEvent | KeyboardEvent) {
  const img = event.target
  if (!(img instanceof HTMLImageElement) || !img.classList.contains('ss-zoomable')) return
  if (event instanceof KeyboardEvent && event.key !== 'Enter' && event.key !== ' ') return
  event.preventDefault()
  shown.value = {
    src: img.currentSrc,
    alt: img.alt,
    caption: img.closest('figure')?.querySelector('figcaption')?.textContent?.trim() ?? '',
    vector: isVector(img),
  }
  document.documentElement.classList.add('ss-dialog-open')
  dialog.value?.showModal()
}

function onClose() {
  shown.value = null
  document.documentElement.classList.remove('ss-dialog-open')
}

onMounted(() => {
  observer = new ResizeObserver((entries) => entries.forEach((entry) => update(entry.target as HTMLImageElement)))
  document.addEventListener('load', onLoad, true)
  document.addEventListener('click', onActivate)
  document.addEventListener('keydown', onActivate)
  window.addEventListener('resize', onResize)
  scan()
})

onBeforeUnmount(() => {
  observer?.disconnect()
  document.removeEventListener('load', onLoad, true)
  document.removeEventListener('click', onActivate)
  document.removeEventListener('keydown', onActivate)
  window.removeEventListener('resize', onResize)
})

watch(
  () => route.path,
  () => {
    dialog.value?.close()
    nextTick(scan)
  },
)
</script>

<template>
  <dialog ref="dialog" class="ss-zoom" :aria-label="shown?.caption || 'Enlarged image'" @click="dialog?.close()" @close="onClose">
    <template v-if="shown">
      <button class="ss-zoom-close" type="button" aria-label="Close">
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" /></svg>
      </button>
      <img :class="{ vector: shown.vector }" :src="shown.src" :alt="shown.alt" />
      <p v-if="shown.caption">{{ shown.caption }}</p>
    </template>
  </dialog>
</template>

<style>
/* Unscoped on purpose: the magnifier marks images in the page content, which
   this component does not render. A click anywhere closes the enlarged view. */
.ss-zoomable {
  cursor: zoom-in;
}
.ss-zoomable:focus-visible {
  outline: 2px solid var(--ss-focus);
  outline-offset: 3px;
}
.ss-zoom-host {
  position: relative;
}
.ss-zoom-host::after {
  content: '';
  position: absolute;
  top: calc(var(--ss-zoom-y) + 10px);
  left: calc(var(--ss-zoom-x) - 46px);
  width: 36px;
  height: 36px;
  border-radius: 50%;
  background: rgba(31, 32, 34, 0.78)
    url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='%23f4f1ea' stroke-width='2' stroke-linecap='round'%3E%3Ccircle cx='10.5' cy='10.5' r='6.5'/%3E%3Cpath d='M15.5 15.5l5 5M10.5 7.5v6M7.5 10.5h6'/%3E%3C/svg%3E")
    center / 20px no-repeat;
  box-shadow: 0 0 0 1px rgba(244, 241, 234, 0.18);
  pointer-events: none;
}
.ss-zoom {
  width: 100%;
  height: 100%;
  max-width: none;
  max-height: none;
  margin: 0;
  padding: 56px 24px 24px;
  border: 0;
  background: transparent;
  cursor: zoom-out;
}
.ss-zoom[open] {
  display: grid;
  grid-template-rows: minmax(0, 1fr);
  gap: 12px;
}
.ss-zoom::backdrop {
  background: rgba(12, 17, 26, 0.9);
}
.ss-zoom img {
  width: 100%;
  height: 100%;
  object-fit: scale-down;
}
.ss-zoom img.vector {
  object-fit: contain;
}
.ss-zoom p {
  margin: 0;
  font-size: 0.9375rem;
  text-align: center;
  color: var(--ss-cloud);
}
.ss-zoom-close {
  position: absolute;
  top: 10px;
  right: 12px;
  display: grid;
  place-items: center;
  width: 36px;
  height: 36px;
  border-radius: 9px;
  color: var(--ss-slate);
  cursor: pointer;
}
.ss-zoom-close:hover {
  background: rgba(161, 184, 255, 0.12);
  color: var(--ss-cloud);
}
.ss-zoom-close svg {
  width: 16px;
  height: 16px;
}
</style>
