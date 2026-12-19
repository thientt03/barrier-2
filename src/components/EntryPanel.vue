<script setup>
import { ref, onMounted, onUnmounted, nextTick } from 'vue'
import { listen } from '@tauri-apps/api/event'
import { api } from '../api'
import PhotoCard from './PhotoCard.vue'
import ReaderBar from './ReaderBar.vue'
import { laneLabel } from '../utils/layout'
import { CARD_TYPE_LABEL, VEHICLE_LABEL, isVip, timeOnly } from '../utils/format'

const props = defineProps({ lane: { type: String, required: true }, reader: { type: Boolean, default: null } })
const lane = props.lane
const title = laneLabel(lane)

const codeInput = ref(null)
const plateInput = ref(null)
const code = ref('')
const plate = ref('')
const vehicle = ref('') // khách vãng lai: bảo vệ chọn loại xe
const preview = ref(null)
const error = ref('')
const done = ref('')
const busy = ref(false)

const focusCode = () => nextTick(() => codeInput.value?.focus())

async function scan() {
  const value = code.value.trim()
  code.value = ''
  if (!value || busy.value) return
  error.value = ''
  done.value = ''
  busy.value = true
  try {
    preview.value = await api.prepareEntry(value, lane)
    plate.value = preview.value.plate_text || preview.value.card.vehicle_plate || ''
    vehicle.value = ''
    nextTick(() => plateInput.value?.select())
  } catch (e) {
    preview.value = null
    error.value = e.message
    focusCode()
  } finally {
    busy.value = false
  }
}

async function confirm() {
  if (!preview.value || busy.value) return
  if (preview.value.card.card_type === 'guest' && !vehicle.value) {
    error.value = 'Chọn loại xe cho khách vãng lai'
    return
  }
  error.value = ''
  busy.value = true
  try {
    await api.confirmEntry(lane, plate.value, vehicle.value || null)
    done.value = `MỜI XE QUA — thẻ ${preview.value.card.display_code}. Bấm nút mở barrier.`
  } catch (e) {
    error.value = e.message
  } finally {
    preview.value = null
    plate.value = ''
    busy.value = false
    focusCode()
  }
}

async function reject() {
  if (preview.value) await api.cancelPending(lane).catch(() => {})
  preview.value = null
  plate.value = ''
  error.value = ''
  focusCode()
}

async function recapture() {
  if (!preview.value || busy.value) return
  try {
    let text
    ;[preview.value.photo, preview.value.driver_photo, text] = await api.recapture(lane)
    if (text) plate.value = text
  } catch (e) {
    error.value = e.message
  }
}

// Phím tắt chỉ áp dụng cho làn đang được chọn (focus nằm trong làn).
function onKeydown(e) {
  if (e.key === 'Enter') {
    e.preventDefault()
    if (code.value.trim()) scan()
    else if (preview.value) confirm()
  } else if (e.key === 'Escape') {
    reject()
  } else if (e.key === 'F2') {
    e.preventDefault()
    codeInput.value?.focus()
  } else if (e.key === 'F5') {
    e.preventDefault()
    recapture()
  }
}

// Bấm vào chỗ trống trong làn = chọn làn này (đầu đọc USB HID gõ vào ô của làn đang chọn).
function onClick(e) {
  if (!e.target.closest('input, button, select, textarea')) focusCode()
}

let unlisten
onMounted(async () => {
  focusCode()
  // Đầu đọc cổng serial gửi mã thẻ kèm hướng -> luôn vào đúng làn.
  unlisten = await listen('card-tapped', (e) => {
    if (e.payload.lane !== lane) return
    code.value = e.payload.card_id
    scan()
  })
})
onUnmounted(() => {
  unlisten?.()
  if (preview.value) api.cancelPending(lane).catch(() => {})
})
</script>

<template>
  <section class="lane" :aria-label="title" @keydown="onKeydown" @click="onClick">
    <header class="lane-head">
      <span>{{ title.toUpperCase() }}</span>
      <span class="lane-kind" aria-label="Loại thẻ vừa quẹt">
        <span :class="{ on: preview?.card.card_type === 'guest' }">KHÁCH</span>
        <span :class="{ on: preview?.card.card_type === 'monthly' }">HĐ</span>
      </span>
    </header>

    <div class="lane-body">
      <div class="lane-banner" :class="error ? 'bad' : preview ? 'wait' : done ? 'good' : ''">
        <template v-if="error">⚠️ {{ error }}</template>
        <template v-else-if="preview">KIỂM TRA ẢNH — Enter để xác nhận</template>
        <template v-else-if="done">{{ done }}</template>
        <template v-else>Đang chờ quẹt thẻ...</template>
      </div>

      <input
        ref="codeInput"
        v-model="code"
        class="lane-code"
        placeholder="Quẹt thẻ hoặc nhập mã thẻ (F2)"
        :aria-label="`Mã thẻ ${title}`"
        autocomplete="off"
        spellcheck="false"
      />

      <div class="lane-photos">
        <PhotoCard :src="preview?.photo" caption="Camera biển số" />
        <PhotoCard :src="preview?.driver_photo" caption="Camera người lái" />
      </div>

      <div v-if="preview?.card.card_type === 'guest'">
        <span class="label">Loại xe (khách vãng lai)</span>
        <div class="vehicle-pick" role="radiogroup" aria-label="Loại xe">
          <button
            v-for="(label, k) in VEHICLE_LABEL"
            :key="k"
            type="button"
            role="radio"
            :aria-checked="vehicle === k"
            :class="{ on: vehicle === k }"
            @click="vehicle = k"
          >{{ label }}</button>
        </div>
      </div>

      <div v-if="preview" class="actions">
        <button type="button" class="btn btn-secondary" @click="recapture">📸 Chụp lại (F5)</button>
        <button type="button" class="btn btn-danger" @click="reject">❌ Hủy (Esc)</button>
        <button type="button" class="btn btn-success" :disabled="busy" @click="confirm">✅ XÁC NHẬN VÀO (Enter)</button>
      </div>

      <!-- Khung cố định ở chân làn; các ô trống khi đang chờ quẹt thẻ. -->
      <div class="customer-box">
        <div class="customer-box-head">THÔNG TIN KHÁCH HÀNG</div>
        <div class="ticket">
          <div class="ticket-field"><span>Vé xe</span><output>{{ preview?.card.display_code }}</output></div>
          <div class="ticket-field"><span>Loại vé</span><output>{{ CARD_TYPE_LABEL[preview?.card.card_type] }}</output></div>
          <div class="ticket-field"><span>Giờ vào</span><output>{{ timeOnly(preview?.entry_time) }}</output></div>
          <div class="ticket-field">
            <span>Tên KH</span>
            <output>
              <template v-if="preview?.card.card_type === 'monthly'">
                {{ preview.card.owner_name }}
                <span v-if="isVip(preview.card)" class="badge badge-vip">⭐ VIP</span>
              </template>
            </output>
          </div>
          <div class="ticket-field wide">
            <label :for="`${lane}-plate`">Biển số</label>
            <input
              :id="`${lane}-plate`"
              ref="plateInput"
              v-model="plate"
              class="plate-input"
              :disabled="!preview"
              placeholder="Nhập tay, VD: 29-Z5 4603"
              autocomplete="off"
              spellcheck="false"
            />
          </div>
        </div>
      </div>
    </div>

    <ReaderBar :label="`ĐẦU ĐỌC THẺ ${title.toUpperCase()}`" :connected="reader" />
  </section>
</template>
