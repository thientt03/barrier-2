<script setup>
import { ref, reactive, onMounted } from 'vue'
import { api } from '../../api'
import { CARD_STATUS_LABEL, VEHICLE_LABEL } from '../../utils/format'
import ConfirmButton from '../../components/ConfirmButton.vue'

const customers = ref([])
const error = ref('')
const ok = ref('')
const query = ref('')

// Form khách: editingId = null -> tạo mới.
const editingId = ref(null)
const blank = () => ({ name: '', phone: '', address: '', contract_to: '', notes: '' })
const form = reactive(blank())

// Form gắn thẻ, mở theo từng khách.
const assignFor = ref(null)
const assign = reactive({ card_code: '', plate: '', vehicle_type: 'motorbike' })

const today = new Date().toISOString().slice(0, 10)
const expired = (c) => c.contract_to && c.contract_to.slice(0, 10) < today

const matches = (c) => {
  const q = query.value.trim().toLowerCase()
  if (!q) return true
  return [c.name, c.phone, c.address, ...c.cards.flatMap((k) => [k.display_code, k.vehicle_plate])]
    .some((v) => v && v.toLowerCase().includes(q))
}

async function run(fn, message) {
  error.value = ''
  ok.value = ''
  try {
    await fn()
    ok.value = message
    customers.value = await api.listCustomers()
  } catch (e) {
    error.value = e.message
  }
}

function edit(c) {
  editingId.value = c.id
  Object.assign(form, {
    name: c.name,
    phone: c.phone || '',
    address: c.address || '',
    contract_to: c.contract_to?.slice(0, 10) || '',
    notes: c.notes || '',
  })
  window.scrollTo({ top: 0 })
}

function cancelEdit() {
  editingId.value = null
  Object.assign(form, blank())
}

function save() {
  const name = form.name.trim()
  run(async () => {
    await api.saveCustomer(editingId.value, { ...form })
    cancelEdit()
  }, editingId.value ? `Đã cập nhật khách ${name}` : `Đã thêm khách ${name}`)
}

function openAssign(c) {
  assignFor.value = c.id
  Object.assign(assign, { card_code: '', plate: '', vehicle_type: 'motorbike' })
}

function doAssign(c) {
  run(async () => {
    await api.assignCard(c.id, assign.card_code, assign.plate, assign.vehicle_type)
    assignFor.value = null
  }, `Đã gắn thẻ cho ${c.name}`)
}

function setBlocked(card, blocked) {
  run(() => api.setCardBlocked(card.id, blocked), `Đã ${blocked ? 'khóa' : 'mở khóa'} thẻ ${card.display_code}`)
}

function unassign(c, card) {
  run(() => api.unassignCard(card.id), `Đã gỡ thẻ ${card.display_code} khỏi ${c.name}`)
}

onMounted(() => run(() => {}, ''))
</script>

<template>
  <h1>Khách hợp đồng</h1>

  <form class="panel" style="margin-bottom: 20px" @submit.prevent="save">
    <h2 class="panel-title">{{ editingId ? 'Sửa / gia hạn khách' : 'Thêm khách mới' }}</h2>
    <div v-if="error" class="alert alert-error">{{ error }}</div>
    <div v-if="ok" class="alert alert-success">{{ ok }}</div>

    <div class="form-grid">
      <div class="field">
        <label for="cu-name">Tên khách</label>
        <input id="cu-name" v-model="form.name" required />
      </div>
      <div class="field">
        <label for="cu-phone">SĐT</label>
        <input id="cu-phone" v-model="form.phone" />
      </div>
      <div class="field">
        <label for="cu-address">Căn hộ / Địa chỉ</label>
        <input id="cu-address" v-model="form.address" placeholder="VD: A-1203" />
      </div>
      <div class="field">
        <label for="cu-to">Hạn hợp đồng</label>
        <input id="cu-to" v-model="form.contract_to" type="date" />
      </div>
      <div class="field">
        <label for="cu-notes">Ghi chú</label>
        <input id="cu-notes" v-model="form.notes" />
      </div>
    </div>
    <p class="form-hint">Để trống hạn hợp đồng = không thời hạn. Gia hạn: bấm "Sửa / Gia hạn" ở khách tương ứng.</p>
    <div class="form-actions">
      <button class="btn">{{ editingId ? 'Lưu thay đổi' : 'Thêm khách' }}</button>
      <button v-if="editingId" type="button" class="btn btn-secondary" @click="cancelEdit">Hủy</button>
    </div>
  </form>

  <div class="field">
    <label for="cu-search">Tìm khách</label>
    <input id="cu-search" v-model="query" type="search" placeholder="Tên, SĐT, căn hộ, mã thẻ, biển số..." />
  </div>

  <p v-if="!customers.length" class="hint">Chưa có khách hợp đồng nào.</p>

  <div v-for="c in customers.filter(matches)" :key="c.id" class="panel" style="margin-bottom: 12px">
    <div style="display: flex; justify-content: space-between; gap: 12px; flex-wrap: wrap">
      <div>
        <strong style="font-size: 18px">{{ c.name }}</strong>
        <span v-if="c.phone"> — {{ c.phone }}</span>
        <span v-if="c.address"> — {{ c.address }}</span>
        <div :style="{ color: expired(c) ? 'var(--danger)' : 'var(--muted)', fontWeight: 600 }">
          Hạn HĐ: {{ c.contract_to ? c.contract_to.slice(0, 10) : 'không thời hạn' }}{{ expired(c) ? ' (ĐÃ HẾT HẠN)' : '' }}
        </div>
        <div v-if="c.notes" class="hint" style="margin-top: 2px">{{ c.notes }}</div>
      </div>
      <div style="display: flex; gap: 8px; align-items: start">
        <button type="button" class="btn btn-sm btn-secondary" @click="edit(c)">Sửa / Gia hạn</button>
        <button type="button" class="btn btn-sm" @click="openAssign(c)">+ Gắn thẻ</button>
      </div>
    </div>

    <form v-if="assignFor === c.id" class="form-grid assign-row" @submit.prevent="doAssign(c)">
      <div class="field">
        <label :for="`as-code-${c.id}`">Mã thẻ</label>
        <input :id="`as-code-${c.id}`" v-model="assign.card_code" required autofocus autocomplete="off" placeholder="Quẹt thẻ hoặc gõ mã in" />
      </div>
      <div class="field">
        <label :for="`as-plate-${c.id}`">Biển số</label>
        <input :id="`as-plate-${c.id}`" v-model="assign.plate" autocomplete="off" />
      </div>
      <div class="field">
        <label :for="`as-type-${c.id}`">Loại xe</label>
        <select :id="`as-type-${c.id}`" v-model="assign.vehicle_type">
          <option v-for="(label, k) in VEHICLE_LABEL" :key="k" :value="k">{{ label }}</option>
        </select>
      </div>
      <div class="form-actions" style="margin: 0">
        <button class="btn">Gắn</button>
        <button type="button" class="btn btn-secondary" @click="assignFor = null">Hủy</button>
      </div>
    </form>

    <table v-if="c.cards.length" style="margin-top: 10px">
      <thead>
        <tr><th>Mã in</th><th>Mã hex</th><th>Biển số</th><th>Loại xe</th><th>Trạng thái</th><th class="cell-actions">Thao tác</th></tr>
      </thead>
      <tbody>
        <tr v-for="k in c.cards" :key="k.id">
          <td>{{ k.display_code }}</td>
          <td>{{ k.id }}</td>
          <td>{{ k.vehicle_plate }}</td>
          <td>{{ VEHICLE_LABEL[k.vehicle_type] }}</td>
          <td><span class="status" :class="`status-${k.status}`">{{ CARD_STATUS_LABEL[k.status] || k.status }}</span></td>
          <td class="cell-actions">
            <ConfirmButton v-if="k.status === 'active'" label="Khóa thẻ" confirm-label="Bấm lần nữa để khóa" @confirm="setBlocked(k, true)" />
            <button v-else-if="k.status === 'blocked'" type="button" class="btn btn-sm btn-secondary" @click="setBlocked(k, false)">Mở khóa</button>
            <button type="button" class="btn btn-sm btn-secondary" @click="unassign(c, k)">Gỡ thẻ</button>
          </td>
        </tr>
      </tbody>
    </table>
    <p v-else class="hint" style="margin-top: 8px">Chưa gắn thẻ nào.</p>
  </div>
</template>
