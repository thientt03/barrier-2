<script setup>
import { reactive, computed, onMounted, onUnmounted } from 'vue'
import { machine, lanesOf } from '../utils/layout'
import { listen } from '@tauri-apps/api/event'
import { api } from '../api'
import EntryPanel from '../components/EntryPanel.vue'
import ExitPanel from '../components/ExitPanel.vue'

const readers = reactive({})
const lanes = computed(() => lanesOf(machine))

// F5 / F2 ngoài các làn: chặn tải lại trang (mất thao tác đang chờ).
function onKeydown(e) {
  if (e.key === 'F5' || e.key === 'F2') e.preventDefault()
}

let unlisten
onMounted(async () => {
  window.addEventListener('keydown', onKeydown)
  Object.assign(readers, await api.readerStatus().catch(() => ({})))
  unlisten = await listen('reader-status', (e) => {
    readers[e.payload.lane] = e.payload.connected
  })
})
onUnmounted(() => {
  window.removeEventListener('keydown', onKeydown)
  unlisten?.()
})
</script>

<template>
  <!-- 1 làn: 1 cột; 2 làn: 2 cột; 4 làn: lưới 2×2 (hàng trên làn vào, hàng dưới làn ra). -->
  <div class="booth" :class="{ single: lanes.length === 1, quad: lanes.length === 4 }">
    <template v-for="l in lanes" :key="l">
      <EntryPanel v-if="l.startsWith('entry')" :lane="l" :reader="readers[l] ?? null" />
      <ExitPanel v-else :lane="l" :reader="readers[l] ?? null" />
    </template>
  </div>
</template>
