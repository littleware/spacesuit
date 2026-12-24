<script setup lang="ts">
defineProps<{ cluster?: boolean }>()
</script>

<template>
  <div class="ss-narrow-diagram">
    <div class="flow-node">
      <strong>On your device</strong>
      Codex Desktop, the CLI or VS Code
    </div>
    <div class="host">
      <strong>{{ cluster ? 'Your Kubernetes cluster' : 'Docker on your computer' }}</strong>
      <span>{{ cluster ? 'Linux ARM64 or AMD64. Your computer can be off.' : 'Local SSH on loopback. Your computer stays on.' }}</span>
      <div class="flow-node">
        <strong>Runtime Controller</strong>
        Starts and recovers environments.
        The optional Radio Hub connects to Slack.
      </div>
      <div class="flow-node environment">
        <strong>Codex and your tools</strong>
        {{ cluster ? 'One Pod with its own disk' : 'One Linux container' }} per environment
      </div>
      <div class="flow-node">
        <strong>Access rules outside the environment</strong>
        In strong mode, {{ cluster ? 'a policy Pod' : 'the host controller' }} allows only the servers, ports and protocols you choose.
      </div>
    </div>
  </div>
</template>

<style scoped>
.ss-narrow-diagram {
  display: none;
}
@media (max-width: 760px) {
  .ss-narrow-diagram {
    display: grid;
    gap: 20px;
    padding: 16px;
    border-radius: 18px;
    background: var(--ss-bg-soft);
    color: var(--ss-fg-muted);
    font-size: .9375rem;
    line-height: 1.45;
    text-align: center;
  }
  .host, .flow-node {
    position: relative;
    padding: 12px;
    border: 1px solid var(--ss-line-strong);
    border-radius: 12px;
    background: var(--ss-card);
  }
  .host {
    border: 1px dashed var(--ss-wire);
    background: var(--ss-bg);
  }
  .host .flow-node {
    margin-top: 20px;
  }
  .host::before, .host .flow-node::before {
    content: '';
    position: absolute;
    bottom: 100%;
    left: calc(50% - 1px);
    height: 20px;
    border-left: 2px solid var(--ss-wire);
  }
  .environment {
    border: 2px solid var(--ss-gate-stroke);
    background: var(--ss-gate-fill);
    color: var(--ss-fg);
  }
  .ss-narrow-diagram strong {
    display: block;
    margin-bottom: 2px;
    font-size: 1rem;
    font-weight: 650;
    color: var(--ss-fg);
  }
}
</style>
