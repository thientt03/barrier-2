<script setup>
import { ref } from 'vue'
import { useRouter } from 'vue-router'
import { useAuthStore } from '../stores/auth'

const auth = useAuthStore()
const router = useRouter()

const key = ref('')
const error = ref('')
const busy = ref(false)
const copied = ref(false)

async function copy() {
  await navigator.clipboard.writeText(auth.activation.machine_code)
  copied.value = true
}

async function submit() {
  error.value = ''
  busy.value = true
  try {
    await auth.activate(key.value)
    router.push({ name: 'login' })
  } catch (e) {
    error.value = e.message
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <form class="panel login-box" @submit.prevent="submit">
    <h1>Kích hoạt phần mềm</h1>

    <div v-if="auth.activation?.error" class="alert alert-error">{{ auth.activation.error }}</div>
    <template v-else>
      <p class="hint">Gửi <strong>mã máy</strong> dưới đây cho nhà cung cấp để nhận key kích hoạt.</p>
      <div class="field">
        <label for="machine-code">Mã máy</label>
        <div style="display: flex; gap: 8px">
          <input id="machine-code" :value="auth.activation?.machine_code" readonly style="font-family: monospace" />
          <button type="button" class="btn btn-secondary" @click="copy">{{ copied ? 'Đã chép' : 'Chép' }}</button>
        </div>
      </div>

      <div v-if="error" class="alert alert-error">{{ error }}</div>

      <div class="field">
        <label for="activation-key">Key kích hoạt</label>
        <textarea id="activation-key" v-model="key" rows="5" required style="width: 100%; font-family: monospace" />
      </div>
      <button class="btn" :disabled="busy || !key.trim()" style="width: 100%">Kích hoạt</button>
    </template>
  </form>
</template>
