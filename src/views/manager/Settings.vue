<script setup>
import { ref, reactive, computed, onMounted, onUnmounted } from 'vue'
import { listen } from '@tauri-apps/api/event'
import { api } from '../../api'
import MachineForm from '../../components/MachineForm.vue'
import { machine, lanesOf, allLanesOf, laneLabel, isClient } from '../../utils/layout'

const BAUDS = [2400, 4800, 9600, 19200, 38400, 115200]
const CAMS = ['Camera biển số', 'Camera người lái']

// ---- Camera (lưu ở máy chủ, dùng chung) ----
const cameras = ref(null)
const camLanes = computed(() => allLanesOf(machine.kind))
const shots = reactive({}) // `${lane}-${i}` -> ảnh chụp thử | { error }
const camMsg = reactive({ error: '', ok: '' })

async function testCam(lane, i) {
  const key = `${lane}-${i}`
  shots[key] = { busy: true }
  try {
    shots[key] = { src: await api.testCamera(cameras.value[lane][i]) }
  } catch (e) {
    shots[key] = { error: e.message }
  }
}

async function saveCameras() {
  Object.assign(camMsg, { error: '', ok: '' })
  try {
    await api.setCameraConfig(cameras.value)
    camMsg.ok = 'Đã lưu cấu hình camera.'
  } catch (e) {
    camMsg.error = e.message
  }
}

// ---- Đầu đọc thẻ (lưu ở máy này) ----
const ports = ref([])
const cfg = reactive({ ports: {}, baud: 9600 })
const status = reactive({})
const readerLanes = computed(() => lanesOf(machine))
const rdMsg = reactive({ error: '', ok: '' })

async function loadPorts() {
  try {
    ports.value = await api.listSerialPorts()
  } catch (e) {
    rdMsg.error = e.message
  }
}

async function saveReaders() {
  Object.assign(rdMsg, { error: '', ok: '' })
  try {
    // Làn máy này không phụ trách thì bỏ cổng, tránh đầu đọc quẹt vào làn không hiển thị.
    const p = Object.fromEntries(Object.keys(cfg.ports).map((l) => [l, readerLanes.value.includes(l) ? cfg.ports[l] : '']))
    await api.setReaderConfig({ ports: p, baud: cfg.baud })
    rdMsg.ok = 'Đã lưu. Đầu đọc sẽ được mở lại.'
  } catch (e) {
    rdMsg.error = e.message
  }
}

let unlisten
onMounted(async () => {
  api.getCameraConfig().then((c) => (cameras.value = c), (e) => (camMsg.error = e.message))
  try {
    Object.assign(cfg, await api.getReaderConfig())
    Object.assign(status, await api.readerStatus())
  } catch (e) {
    rdMsg.error = e.message
  }
  await loadPorts()
  unlisten = await listen('reader-status', (e) => {
    status[e.payload.lane] = e.payload.connected
  })
})
onUnmounted(() => unlisten?.())

const statusLabel = (s) => (s == null ? '' : s ? '🟢 đã kết nối' : '🔴 mất kết nối')
</script>

<template>
  <h1>Cài đặt</h1>

  <section class="panel settings-section">
    <h2 class="panel-title">Bố cục &amp; kết nối (máy này)</h2>
    <p class="form-hint">
      Chọn kiểu bãi và làn mà máy tính này phụ trách. Khi các làn nằm ở nhiều máy, chọn 1 máy làm
      <b>máy chủ</b> (giữ dữ liệu); các máy khác là <b>máy con</b> và nhập IP máy chủ.
    </p>
    <MachineForm />
  </section>

  <section class="panel settings-section">
    <h2 class="panel-title">Camera</h2>
    <p class="form-hint">
      Camera Dahua, chụp ảnh qua mạng LAN. Để trống IP thì làn đó dùng ảnh giả lập.
      <template v-if="isClient()">Cấu hình này lưu ở máy chủ và dùng chung cho mọi máy.</template>
    </p>
    <div v-if="camMsg.error" class="alert alert-error">{{ camMsg.error }}</div>
    <div v-if="camMsg.ok" class="alert alert-success">{{ camMsg.ok }}</div>
    <form v-if="cameras" @submit.prevent="saveCameras">
      <div v-for="lane in camLanes" :key="lane" class="cam-lane">
        <h3>{{ laneLabel(lane) }}</h3>
        <div v-for="(name, i) in CAMS" :key="i" class="cam-row">
          <span class="cam-name">{{ name }}</span>
          <input v-model="cameras[lane][i].ip" :aria-label="`${laneLabel(lane)} — ${name}: IP`" placeholder="IP, VD 192.168.1.64" spellcheck="false" />
          <input v-model="cameras[lane][i].user" :aria-label="`${name}: tài khoản`" placeholder="Tài khoản" autocomplete="off" />
          <input v-model="cameras[lane][i].password" type="password" :aria-label="`${name}: mật khẩu`" placeholder="Mật khẩu" autocomplete="new-password" />
          <button type="button" class="btn btn-secondary btn-sm" :disabled="shots[`${lane}-${i}`]?.busy" @click="testCam(lane, i)">
            {{ shots[`${lane}-${i}`]?.busy ? 'Đang chụp…' : 'Chụp thử' }}
          </button>
          <div v-if="shots[`${lane}-${i}`]?.src" class="cam-shot"><img :src="shots[`${lane}-${i}`].src" :alt="`Ảnh chụp thử ${name}`" /></div>
          <div v-else-if="shots[`${lane}-${i}`]?.error" class="cam-shot alert alert-error">{{ shots[`${lane}-${i}`].error }}</div>
        </div>
      </div>
      <div class="form-actions"><button class="btn">Lưu camera</button></div>
    </form>
  </section>

  <section class="panel settings-section">
    <h2 class="panel-title">Đầu đọc thẻ (máy này)</h2>
    <p class="form-hint">
      Đầu đọc cổng COM / USB-serial: chọn cổng cho từng làn (bắt buộc khi 1 máy có nhiều làn).
      Đầu đọc USB HID (giả lập bàn phím) để "(không dùng)" — bảo vệ bấm vào làn rồi quẹt thẻ.
    </p>
    <div v-if="rdMsg.error" class="alert alert-error">{{ rdMsg.error }}</div>
    <div v-if="rdMsg.ok" class="alert alert-success">{{ rdMsg.ok }}</div>
    <form @submit.prevent="saveReaders">
      <div class="form-grid">
        <div v-for="lane in readerLanes" :key="lane" class="field">
          <label :for="`p-${lane}`">{{ laneLabel(lane) }} {{ statusLabel(status[lane]) }}</label>
          <select :id="`p-${lane}`" v-model="cfg.ports[lane]">
            <option value="">(không dùng)</option>
            <option v-for="p in ports" :key="p" :value="p">{{ p }}</option>
          </select>
        </div>
        <div class="field">
          <label for="p-baud">Tốc độ (baud)</label>
          <select id="p-baud" v-model.number="cfg.baud">
            <option v-for="b in BAUDS" :key="b" :value="b">{{ b }}</option>
          </select>
        </div>
      </div>
      <div class="form-actions">
        <button type="button" class="btn btn-secondary" @click="loadPorts">Quét lại cổng</button>
        <button class="btn">Lưu đầu đọc</button>
      </div>
    </form>
  </section>
</template>
