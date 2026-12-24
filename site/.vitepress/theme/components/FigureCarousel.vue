<script setup lang="ts">
import { ref } from 'vue'

// Figures side by side with one in view: swipe between them on a touch screen,
// or pick one by name with the buttons above them.
const props = defineProps<{ labels: string[] }>()

const track = ref<HTMLElement>()
const current = ref(0)

function show(index: number) {
  if (!track.value || index < 0 || index >= props.labels.length) return
  track.value.scrollTo({ left: index * track.value.clientWidth })
}

function onScroll() {
  if (track.value) current.value = Math.round(track.value.scrollLeft / track.value.clientWidth)
}
</script>

<template>
  <div class="ss-carousel">
    <div class="ss-carousel-nav">
      <button v-for="(label, index) in labels" :key="label" type="button" :aria-current="index === current" @click="show(index)">{{ label }}</button>
    </div>
    <div
      ref="track"
      class="ss-carousel-track"
      role="region"
      aria-label="Hosting diagrams"
      tabindex="0"
      @scroll.passive="onScroll"
      @keydown.left.self.prevent="show(current - 1)"
      @keydown.right.self.prevent="show(current + 1)"
      @keydown.home.self.prevent="show(0)"
      @keydown.end.self.prevent="show(labels.length - 1)"
    >
      <slot />
    </div>
  </div>
</template>

<style>
/* Unscoped on purpose: the slides are the page's own figures. */
.ss-carousel-nav {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-bottom: 14px;
}
.ss-carousel-nav button {
  padding: 6px 16px;
  border: 1px solid var(--vp-c-border);
  border-radius: 999px;
  font-size: 0.875rem;
  font-weight: 600;
  line-height: 1.4;
  color: var(--vp-c-text-2);
  cursor: pointer;
}
.ss-carousel-nav button:hover {
  color: var(--vp-c-text-1);
}
.ss-carousel-nav button[aria-current='true'] {
  border-color: transparent;
  background: var(--vp-c-text-1);
  color: var(--vp-c-bg);
}
.ss-carousel-track:focus-visible,
.ss-carousel-nav button:focus-visible {
  outline: 2px solid var(--ss-focus);
  outline-offset: 2px;
}
.ss-carousel-track {
  display: flex;
  align-items: flex-start;
  overflow-x: auto;
  overscroll-behavior-x: contain;
  scroll-snap-type: x mandatory;
  scroll-behavior: smooth;
  scrollbar-width: none;
}
.ss-carousel-track::-webkit-scrollbar {
  display: none;
}
.ss-carousel-track > * {
  flex: 0 0 100%;
  min-width: 0;
  margin: 0;
  scroll-snap-align: start;
}
@media (prefers-reduced-motion: reduce) {
  .ss-carousel-track {
    scroll-behavior: auto;
  }
}
</style>
