<script setup>
import { reactive, ref, computed } from 'vue'
import { api } from '../api'
import { machine, roleAtBoot, KINDS, PARTS } from '../utils/layout'

// clientOnly: dùng ở màn thiết lập lần đầu của máy con (chỉ các kiểu chia máy, vai trò máy con).
const props = defineProps({ clientOnly: Boolean })

const form = reactive({ kind: machine.kind, part: machine.part, role: machine.role, server: machine.server })
if (props.clientOnly) {
  if (!PARTS[form.kind]) Object.assign(form, { kind: 'one_split', part: '' })
  form.role = 'client'
}
const kinds = computed(() =>
  props.clientOnly ? Object.fromEntries(Object.entries(KINDS).filter(([k]) => PARTS[k])) : KINDS,
)
const parts = computed(() => PARTS[form.kind])
const error = ref('')
const ok = ref('')

function onKind() {
  form.part = ''
  if (!parts.value) form.role = 'standalone'
  else if (form.role === 'standalone') form.role = 'server'
}

async function save() {
  error.value = ''
  ok.value = ''
  try {
    await api.setMachineConfig({ ...form })
    Object.assign(machine, form)
    if (!parts.value) machine.role = 'standalone'
    ok.value = machine.role !== roleAtBoot() ? 'Đã lưu. Tắt và mở lại phần mềm để áp dụng vai trò mạng.' : 'Đã lưu.'
  } catch (e) {
    error.value = e.message
  }
}
</script>

<template>
  <form @submit.prevent="save">
    <div v-if="error" class="alert alert-error">{{ error }}</div>
    <div v-if="ok" class="alert alert-success">{{ ok }}</div>
    <div class="form-grid">
      <div class="field">
        <label for="m-kind">Kiểu bãi</label>
        <select id="m-kind" v-model="form.kind" @change="onKind">
          <option v-for="(label, k) in kinds" :key="k" :value="k">{{ label }}</option>
        </select>
      </div>
      <div v-if="parts" class="field">
        <label for="m-part">Máy này phụ trách</label>
        <select id="m-part" v-model="form.part">
          <option value="" disabled>— chọn —</option>
          <option v-for="(label, k) in parts" :key="k" :value="k">{{ label }}</option>
        </select>
      </div>
      <div v-if="parts && !clientOnly" class="field">
        <label for="m-role">Vai trò trong mạng LAN</label>
        <select id="m-role" v-model="form.role">
          <option value="server">Máy chủ (giữ dữ liệu)</option>
          <option value="client">Máy con (kết nối máy chủ)</option>
        </select>
      </div>
      <div v-if="parts && form.role === 'client'" class="field">
        <label for="m-server">IP máy chủ</label>
        <input id="m-server" v-model="form.server" placeholder="VD: 192.168.1.10" autocomplete="off" spellcheck="false" />
      </div>
    </div>
    <p v-if="parts && form.role === 'server'" class="form-hint" style="margin-top: 12px">
      IP của máy này: <b>{{ machine.local_ip || 'không xác định (kiểm tra dây mạng)' }}</b> — nhập IP này ở các máy con.
    </p>
    <div class="form-actions"><button class="btn">Lưu</button></div>
  </form>
</template>
