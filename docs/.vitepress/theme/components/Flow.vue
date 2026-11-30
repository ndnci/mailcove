<script setup lang="ts">
import { IconArrowRight } from '@tabler/icons-vue'

/** A short left-to-right sequence, e.g. a message pipeline. */
defineProps<{ steps: string[] }>()
</script>

<template>
  <span class="mc-flow">
    <template v-for="(step, index) in steps" :key="step">
      <IconArrowRight v-if="index > 0" :size="16" stroke-width="2" class="mc-flow-arrow" aria-hidden="true" />
      <span class="mc-flow-step">{{ step }}</span>
    </template>
  </span>
</template>
