<script setup>
import { ref, computed, onMounted, onUnmounted, nextTick } from 'vue'
import { listen } from '@tauri-apps/api/event'
import { api } from '../api'
import PhotoCard from './PhotoCard.vue'
import ReaderBar from './ReaderBar.vue'
import { laneLabel } from '../utils/layout'
import { CARD_TYPE_LABEL, formatDuration, formatMoney, isVip, samePlate, timeOnly } from '../utils/format'

const props = defineProps({ lane: { type: String, required: true }, reader: { type: Boolean, default: null } })
const lane = props.lane
const title = laneLabel(lane)

const codeInput = ref(null)
const code = ref('')
const plate = ref('')
const preview = ref(null)
const error = ref('')
const done = ref('')
const busy = ref(false)

const focusCode = () => nextTick(() => codeInput.value?.focus())

// null = chưa đủ dữ liệu để so; true/false = biển số ra khớp/không khớp biển số lúc vào.
const plateMatch = computed(() =>
  preview.value?.entry_plate && plate.value.trim() ? samePlate(preview.value.entry_plate, plate.value) : null,
)

function reset() {
  preview.value = null
  plate.value = ''
}

async function scan() {
  const value = code.value.trim()
  code.value = ''
  if (!value || busy.value) return
  error.value = ''
  done.value = ''
  busy.value = true
  try {
    reset()
    preview.value = await api.prepareExit(value, lane)
    plate.value = preview.value.plate_text || ''
  } catch (e) {
    error.value = e.message
  } finally {
    busy.value = false
    focusCode()
  }
}

async function confirm() {
  if (!preview.value || busy.value) return
  busy.value = true
  try {
    const fee = await api.confirmExit(lane, plate.value)
    done.value = fee > 0 ? `ĐÃ THU ${formatMoney(fee)} — bấm nút mở barrier.` : 'MỜI XE QUA (miễn phí) — bấm nút mở barrier.'
  } catch (e) {
    error.value = e.message
  } finally {
    reset()
    busy.value = false
    focusCode()
  }
}

// Từ chối cho xe ra: phiên vẫn đang đỗ, ghi audit refuse_exit.
async function refuse() {
  if (!preview.value || busy.value) return
  busy.value = true
  try {
    await api.refuseExit(lane)
    done.value = 'ĐÃ TỪ CHỐI — KHÔNG mở barrier.'
    reset()
  } catch (e) {
    error.value = e.message
  } finally {
    busy.value = false
    focusCode()
  }
}

async function recapture() {
  if (!preview.value || busy.value) return
  try {
    let text
    ;[preview.value.exit_photo, preview.value.exit_driver_photo, text] = await api.recapture(lane)
    if (text) plate.value = text
  } catch (e) {
    error.value = e.message
  }
}

function onKeydown(e) {
  if (e.key === 'Enter') {
    e.preventDefault()
    if (code.value.trim()) scan()
    else if (preview.value) confirm()
  } else if (e.key === 'Escape') {
    refuse()
  } else if (e.key === 'F2') {
    e.preventDefault()
    codeInput.value?.focus()
  } else if (e.key === 'F5') {
    e.preventDefault()
    recapture()
  }
}

function onClick(e) {
  if (!e.target.closest('input, button, select, textarea')) focusCode()
}

let unlisten
onMounted(async () => {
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
      <div class="lane-banner" :class="error ? 'bad' : preview ? (plateMatch === false ? 'bad' : 'wait') : done ? 'good' : ''">
        <template v-if="error">⚠️ {{ error }}</template>
        <template v-else-if="preview && plateMatch === false">⚠️ BIỂN SỐ KHÁC LÚC VÀO</template>
        <template v-else-if="preview && plateMatch">✔ BIỂN SỐ GIỐNG — so 2 ảnh rồi xác nhận</template>
        <template v-else-if="preview">SO 2 ẢNH — CÓ PHẢI CÙNG 1 XE?</template>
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

      <div class="lane-photos quad">
        <PhotoCard :src="preview?.entry_photo" :caption="`Biển số lúc vào ${timeOnly(preview?.entry_time)}`" />
        <PhotoCard :src="preview?.exit_photo" :caption="`Biển số lúc ra ${timeOnly(preview?.exit_time)}`" />
        <PhotoCard :src="preview?.entry_driver_photo" caption="Người lái lúc vào" />
        <PhotoCard :src="preview?.exit_driver_photo" caption="Người lái lúc ra" />
      </div>

      <div v-if="preview" class="actions">
        <button type="button" class="btn btn-secondary" @click="recapture">📸 Chụp lại (F5)</button>
        <button type="button" class="btn btn-danger" :disabled="busy" @click="refuse">❌ TỪ CHỐI (Esc)</button>
        <button type="button" class="btn btn-success" :disabled="busy" @click="confirm">
          ✅ {{ preview.is_free ? 'XÁC NHẬN RA' : 'ĐÃ THU TIỀN' }} (Enter)
        </button>
      </div>

      <!-- Khung cố định ở chân làn; các ô trống khi đang chờ quẹt thẻ. -->
      <div class="customer-box">
        <div class="customer-box-head">THÔNG TIN KHÁCH HÀNG</div>
        <div class="ticket">
          <div class="ticket-field"><span>Vé xe</span><output>{{ preview?.card.display_code }}</output></div>
          <div class="ticket-field"><span>Loại vé</span><output>{{ CARD_TYPE_LABEL[preview?.card.card_type] }}</output></div>
          <div class="ticket-field"><span>Giờ vào</span><output>{{ preview?.entry_time }}</output></div>
          <div class="ticket-field">
            <span>Thời gian gửi</span><output>{{ preview && formatDuration(preview.duration_minutes) }}</output>
          </div>
          <div class="ticket-field wide">
            <span>Tên KH</span>
            <output>
              <template v-if="preview?.card.card_type === 'monthly'">
                {{ preview.card.owner_name }}
                <span v-if="isVip(preview.card)" class="badge badge-vip">⭐ VIP</span>
              </template>
            </output>
          </div>
          <div class="ticket-field">
            <span>Biển số vào</span>
            <output class="plate-input">{{ preview && (preview.entry_plate || '—') }}</output>
          </div>
          <div class="ticket-field">
            <label :for="`${lane}-plate`">Biển số ra</label>
            <input
              :id="`${lane}-plate`"
              v-model="plate"
              class="plate-input"
              :class="{ match: plateMatch === true, mismatch: plateMatch === false }"
              :disabled="!preview"
              placeholder="Nhập tay"
              autocomplete="off"
              spellcheck="false"
            />
          </div>
          <div class="ticket-field wide">
            <span>Số tiền</span>
            <output class="fee-box" :class="{ free: preview?.is_free }">
              {{ preview ? (preview.is_free ? 'Miễn phí' : formatMoney(preview.fee)) : '' }}
            </output>
          </div>
        </div>
      </div>
    </div>

    <ReaderBar :label="`ĐẦU ĐỌC THẺ ${title.toUpperCase()}`" :connected="reader" />
  </section>
</template>
