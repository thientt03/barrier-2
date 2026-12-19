<script setup>
import { ref, reactive, onMounted } from 'vue'
import { api } from '../../api'
import { CARD_STATUS_LABEL, CARD_TYPE_LABEL } from '../../utils/format'
import ConfirmButton from '../../components/ConfirmButton.vue'

const cards = ref([])
const error = ref('')
const ok = ref('')

const blank = () => ({ id: '', display_code: '', notes: '' })
const form = reactive(blank())

async function load() {
  try {
    cards.value = await api.listCards()
  } catch (e) {
    error.value = e.message
  }
}

async function submit() {
  error.value = ''
  ok.value = ''
  try {
    const c = await api.createCard({ ...form })
    ok.value = `Đã thêm thẻ ${c.display_code}`
    Object.assign(form, blank())
    await load()
  } catch (e) {
    error.value = e.message
  }
}

async function setBlocked(c, blocked) {
  error.value = ''
  ok.value = ''
  try {
    await api.setCardBlocked(c.id, blocked)
    ok.value = `Đã ${blocked ? 'khóa' : 'mở khóa'} thẻ ${c.display_code}`
    await load()
  } catch (e) {
    error.value = e.message
  }
}

onMounted(load)
</script>

<template>
  <h1>Quản lý thẻ</h1>

  <form class="panel" style="margin-bottom: 20px" @submit.prevent="submit">
    <h2 class="panel-title">Đăng ký thẻ mới</h2>
    <p class="form-hint">
      Thẻ mới là thẻ khách vãng lai. Muốn dùng làm thẻ hợp đồng: vào tab <strong>Khách HĐ</strong> → "+ Gắn thẻ".
    </p>
    <div v-if="error" class="alert alert-error">{{ error }}</div>
    <div v-if="ok" class="alert alert-success">{{ ok }}</div>

    <div class="form-grid">
      <div class="field">
        <label for="c-id">Mã thẻ (hex)</label>
        <input id="c-id" v-model="form.id" required />
      </div>
      <div class="field">
        <label for="c-code">Mã in trên thẻ</label>
        <input id="c-code" v-model="form.display_code" required />
      </div>
      <div class="field">
        <label for="c-notes">Ghi chú</label>
        <input id="c-notes" v-model="form.notes" placeholder='Ghi "VIP" để hiện ⭐' />
      </div>
    </div>
    <div class="form-actions"><button class="btn">Thêm thẻ</button></div>
  </form>

  <table>
    <thead>
      <tr><th>Mã in</th><th>Mã hex</th><th>Loại</th><th>Khách HĐ</th><th>Biển số</th><th>Hạn HĐ</th><th>Ghi chú</th><th>Trạng thái</th><th class="cell-actions">Thao tác</th></tr>
    </thead>
    <tbody>
      <tr v-for="c in cards" :key="c.id">
        <td>{{ c.display_code }}</td>
        <td>{{ c.id }}</td>
        <td>{{ CARD_TYPE_LABEL[c.card_type] }}</td>
        <td>{{ c.owner_name }}</td>
        <td>{{ c.vehicle_plate }}</td>
        <td>{{ c.valid_to?.slice(0, 10) }}</td>
        <td>{{ c.notes }}</td>
        <td><span class="status" :class="`status-${c.status}`">{{ CARD_STATUS_LABEL[c.status] || c.status }}</span></td>
        <td class="cell-actions">
          <ConfirmButton v-if="c.status === 'active'" label="Khóa thẻ" confirm-label="Bấm lần nữa để khóa" @confirm="setBlocked(c, true)" />
          <button v-else-if="c.status === 'blocked'" type="button" class="btn btn-sm btn-secondary" @click="setBlocked(c, false)">Mở khóa</button>
        </td>
      </tr>
      <tr v-if="!cards.length"><td colspan="9">Chưa có thẻ nào.</td></tr>
    </tbody>
  </table>
</template>
