import type { Component } from 'vue'
import {
  IconAdjustmentsHorizontal, IconAlertTriangle, IconApi, IconArrowsDiff, IconBolt, IconBook, IconBrandDocker, IconBrandGithub, IconBuildingWarehouse,
  IconCheck, IconClock, IconCloudUpload, IconCode, IconDatabase, IconDeviceDesktop, IconDownload, IconFolders, IconInbox, IconKey, IconLayoutSidebar,
  IconLock, IconMail, IconRobot, IconRocket, IconSearch, IconServer2, IconSettings, IconShare, IconShieldLock, IconTerminal2, IconUsers, IconWebhook,
  IconZoomExclamation, IconFeather, IconLanguage, IconHistory,
} from '@tabler/icons-vue'

/** Tabler icons available to Markdown pages through `<Icon name="…" />` and home feature cards. */
export const ICONS: Record<string, Component> = {
  adjustments: IconAdjustmentsHorizontal, 'alert-triangle': IconAlertTriangle, api: IconApi, diff: IconArrowsDiff, bolt: IconBolt, book: IconBook,
  docker: IconBrandDocker, github: IconBrandGithub, inboxes: IconBuildingWarehouse, check: IconCheck, clock: IconClock, 'cloud-upload': IconCloudUpload,
  code: IconCode, database: IconDatabase, desktop: IconDeviceDesktop, download: IconDownload, folders: IconFolders, inbox: IconInbox, key: IconKey,
  sidebar: IconLayoutSidebar, lock: IconLock, mail: IconMail, robot: IconRobot, rocket: IconRocket, search: IconSearch, server: IconServer2,
  settings: IconSettings, share: IconShare, 'shield-lock': IconShieldLock, terminal: IconTerminal2, users: IconUsers, webhook: IconWebhook,
  simulate: IconZoomExclamation, feather: IconFeather, language: IconLanguage, history: IconHistory,
}
