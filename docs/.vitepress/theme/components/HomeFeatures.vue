<script setup lang="ts">
import { useData, withBase } from 'vitepress'
import { IconArrowRight } from '@tabler/icons-vue'
import { ICONS } from '../icons'

interface Feature { icon: string; title: string; details: string; link?: string }
const { frontmatter } = useData()
const features = (frontmatter.value.featureCards ?? []) as Feature[]
</script>

<template>
  <div class="mc-features">
    <component :is="f.link ? 'a' : 'div'" v-for="f in features" :key="f.title" class="mc-feature" :href="f.link ? withBase(f.link) : undefined">
      <span class="mc-feature-icon"><component :is="ICONS[f.icon]" :size="22" stroke-width="1.75" aria-hidden="true" /></span>
      <h3>{{ f.title }}</h3>
      <p>{{ f.details }}</p>
      <span v-if="f.link" class="mc-feature-more">Read more <IconArrowRight :size="14" stroke-width="2" aria-hidden="true" /></span>
    </component>
  </div>
</template>
