<script setup lang="ts">
import { IconChevronRight } from '@tabler/icons-vue'

/** A path through the Mailcove UI, e.g. Settings, then API tokens. */
defineProps<{ items: string[] }>()
</script>

<template>
  <span class="mc-ui-path">
    <template v-for="(item, index) in items" :key="item">
      <IconChevronRight v-if="index > 0" :size="14" stroke-width="2" aria-hidden="true" />
      <span class="mc-ui-path-item">{{ item }}</span>
    </template>
  </span>
</template>
