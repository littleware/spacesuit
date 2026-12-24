<script setup lang="ts">
import { withBase } from 'vitepress'
</script>

<template>
  <a class="nav-cta" :href="withBase('/install')">Get started</a>
</template>

<style scoped>
.nav-cta {
  display: inline-flex;
  align-items: center;
  height: 36px;
  margin-left: 16px;
  padding: 0 14px;
  border-radius: 9px;
  background: var(--ss-yellow);
  color: var(--ss-graphite);
  font: 600 14px/1 var(--vp-font-family-base);
  text-decoration: none;
  white-space: nowrap;
  transition: background-color 0.16s ease;
}
.nav-cta:hover {
  background: #ffd457;
}
@media (max-width: 767px) {
  .nav-cta {
    display: none;
  }
}
</style>
