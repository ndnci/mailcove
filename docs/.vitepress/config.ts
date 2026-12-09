import { defineConfig } from 'vitepress'
import { getMailcoveVersion } from './lib/version'

const version = getMailcoveVersion()
const repo = 'https://github.com/ndnci/mailcove'
const base = process.env.DOCS_BASE ?? '/mailcove/'

export default defineConfig({
  title: 'Mailcove',
  description: 'Lightweight SMTP capture server with a modern web UI, multi-project isolation and a CI-friendly API.',
  lang: 'en-US',
  base,
  cleanUrls: true,
  lastUpdated: true,
  head: [
    ['link', { rel: 'icon', type: 'image/png', href: `${base}favicon.png` }],
    ['meta', { name: 'theme-color', content: '#1565d8' }],
    ['meta', { property: 'og:type', content: 'website' }],
    ['meta', { property: 'og:title', content: 'Mailcove documentation' }],
    ['meta', { property: 'og:description', content: 'Catch, inspect and test every email your apps send.' }],
  ],
  themeConfig: {
    logo: '/logo.png',
    siteTitle: 'Mailcove',
    nav: [
      { text: 'Guide', link: '/guide/introduction', activeMatch: '/guide/' },
      { text: 'Testing & CI', link: '/guide/automation', activeMatch: '/guide/(automation|webhooks)' },
      { text: 'Deploy', link: '/deploy/docker', activeMatch: '/deploy/' },
      { text: 'Reference', link: '/reference/configuration', activeMatch: '/reference/' },
      {
        text: `v${version}`,
        items: [
          { text: 'Changelog', link: `${repo}/blob/main/CHANGELOG.md` },
          { text: 'Contributing', link: '/contributing/' },
          { text: 'Security policy', link: `${repo}/blob/main/SECURITY.md` },
        ],
      },
    ],
    sidebar: [
      {
        text: 'Getting started',
        items: [
          { text: 'Introduction', link: '/guide/introduction' },
          { text: 'Installation', link: '/guide/installation' },
          { text: 'Quick start', link: '/guide/quick-start' },
          { text: 'Simple and advanced modes', link: '/guide/ui-modes' },
        ],
      },
      {
        text: 'Guides',
        items: [
          { text: 'Sending mail to Mailcove', link: '/guide/smtp' },
          { text: 'Reading mail over IMAP', link: '/guide/imap' },
          { text: 'Projects and inboxes', link: '/guide/projects' },
          { text: 'Search', link: '/guide/search' },
          { text: 'Viewing messages', link: '/guide/messages' },
          { text: 'Users, roles and SSO', link: '/guide/authentication' },
          { text: 'Sharing', link: '/guide/sharing' },
          { text: 'Retention', link: '/guide/retention' },
          { text: 'Import and export', link: '/guide/import-export' },
          { text: 'Quick actions', link: '/guide/quick-actions' },
        ],
      },
      {
        text: 'Testing & CI',
        items: [
          { text: 'Automated tests', link: '/guide/automation' },
          { text: 'Webhooks', link: '/guide/webhooks' },
          { text: 'Failure simulation', link: '/guide/simulation' },
          { text: 'Comparing emails', link: '/guide/compare' },
        ],
      },
      {
        text: 'Deploy',
        items: [
          { text: 'Docker', link: '/deploy/docker' },
          { text: 'Staging server', link: '/deploy/staging' },
          { text: 'Coolify and PaaS', link: '/deploy/coolify' },
          { text: 'Binaries', link: '/deploy/binaries' },
          { text: 'Backup and upgrades', link: '/deploy/backup' },
        ],
      },
      {
        text: 'Reference',
        items: [
          { text: 'Configuration', link: '/reference/configuration' },
          { text: 'REST API', link: '/reference/api' },
          { text: 'CLI', link: '/reference/cli' },
          { text: 'Architecture', link: '/reference/architecture' },
          { text: 'Security', link: '/reference/security' },
        ],
      },
      {
        text: 'Contributing',
        collapsed: true,
        items: [
          { text: 'Development', link: '/contributing/' },
          { text: 'Implementation plan', link: '/contributing/plan' },
        ],
      },
    ],
    outline: { level: [2, 3] },
    editLink: { pattern: `${repo}/edit/main/docs/:path`, text: 'Edit this page on GitHub' },
    socialLinks: [{ icon: 'github', link: repo }],
    footer: { message: 'Released under the MIT License.', copyright: 'Copyright © 2026-present Mailcove contributors' },
    search: { provider: 'local' },
  },
  ignoreDeadLinks: [/^https?:\/\/localhost/],
  markdown: {
    theme: { light: 'github-light', dark: 'github-dark' },
  },
})
