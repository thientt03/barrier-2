<script setup>
import { ref, reactive, onMounted } from 'vue'
import { api } from '../../api'
import { useAuthStore } from '../../stores/auth'
import ConfirmButton from '../../components/ConfirmButton.vue'

const ROLE_LABEL = { staff: 'Bảo vệ', manager: 'Quản lý' }

const auth = useAuthStore()
const operators = ref([])
const error = ref('')
const ok = ref('')

const blank = () => ({ full_name: '', username: '', password: '', role: 'staff' })
const form = reactive(blank())

async function run(fn, message) {
  error.value = ''
  ok.value = ''
  try {
    await fn()
    ok.value = message
    operators.value = await api.listOperators()
  } catch (e) {
    error.value = e.message
  }
}

function create() {
  run(async () => {
    await api.createOperator({ ...form })
    Object.assign(form, blank())
  }, `Đã tạo tài khoản ${form.username.trim()}`)
}

function toggle(o) {
  run(() => api.setOperatorActive(o.id, !o.is_active), `Đã ${o.is_active ? 'khóa' : 'mở khóa'} ${o.full_name}`)
}

function remove(o) {
  run(() => api.deleteOperator(o.id), `Đã xóa tài khoản ${o.full_name}`)
}

const resetting = ref(null)
const newPassword = ref('')
function startReset(o) {
  resetting.value = o.id
  newPassword.value = ''
}
function saveReset(o) {
  run(async () => {
    await api.resetOperatorPassword(o.id, newPassword.value)
    resetting.value = null
  }, `Đã đặt lại mật khẩu cho ${o.full_name}`)
}

onMounted(() => run(() => {}, ''))
</script>

<template>
  <h1>Nhân viên</h1>

  <form class="panel" style="margin-bottom: 20px" @submit.prevent="create">
    <h2 class="panel-title">Tạo tài khoản</h2>
    <div v-if="error" class="alert alert-error">{{ error }}</div>
    <div v-if="ok" class="alert alert-success">{{ ok }}</div>

    <div class="form-grid">
      <div class="field">
        <label for="o-name">Họ tên</label>
        <input id="o-name" v-model="form.full_name" required />
      </div>
      <div class="field">
        <label for="o-user">Tên đăng nhập</label>
        <input id="o-user" v-model="form.username" autocomplete="off" required />
      </div>
      <div class="field">
        <label for="o-pass">Mật khẩu</label>
        <input id="o-pass" v-model="form.password" type="password" autocomplete="new-password" minlength="8" required placeholder="Tối thiểu 8 ký tự" />
      </div>
      <div class="field">
        <label for="o-role">Vai trò</label>
        <select id="o-role" v-model="form.role">
          <option v-for="(label, k) in ROLE_LABEL" :key="k" :value="k">{{ label }}</option>
        </select>
      </div>
    </div>
    <div class="form-actions"><button class="btn">Tạo tài khoản</button></div>
  </form>

  <table>
    <thead>
      <tr><th>Họ tên</th><th>Tên đăng nhập</th><th>Vai trò</th><th>Trạng thái</th><th class="cell-actions">Thao tác</th></tr>
    </thead>
    <tbody>
      <tr v-for="o in operators" :key="o.id" :style="o.is_active ? '' : 'opacity: 0.55'">
        <td>{{ o.full_name }}<span v-if="o.id === auth.user?.id"> (bạn)</span></td>
        <td>{{ o.username }}</td>
        <td>{{ ROLE_LABEL[o.role] }}</td>
        <td><span class="status" :class="o.is_active ? 'status-active' : 'status-blocked'">{{ o.is_active ? 'Đang dùng' : 'Đã khóa' }}</span></td>
        <td v-if="resetting === o.id" class="cell-actions">
          <form class="inline-form" @submit.prevent="saveReset(o)">
            <input v-model="newPassword" type="password" autocomplete="new-password" minlength="8" required
                   placeholder="Mật khẩu mới (≥ 8 ký tự)" :aria-label="`Mật khẩu mới cho ${o.full_name}`" autofocus />
            <button class="btn btn-sm">Lưu</button>
            <button type="button" class="btn btn-sm btn-secondary" @click="resetting = null">Hủy</button>
          </form>
        </td>
        <td v-else class="cell-actions">
          <button type="button" class="btn btn-sm btn-secondary" @click="startReset(o)">Đặt lại mật khẩu</button>
          <template v-if="o.id !== auth.user?.id">
            <ConfirmButton v-if="o.is_active" label="Khóa" confirm-label="Bấm lần nữa để khóa" @confirm="toggle(o)" />
            <button v-else type="button" class="btn btn-sm btn-secondary" @click="toggle(o)">Mở khóa</button>
            <ConfirmButton label="Xóa" confirm-label="Bấm lần nữa để xóa" @confirm="remove(o)" />
          </template>
        </td>
      </tr>
    </tbody>
  </table>
</template>
