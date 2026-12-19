<script setup>
// Nút cần bấm 2 lần (tránh bấm nhầm thao tác khóa/xóa). Mất focus thì quay về trạng thái ban đầu.
import { ref } from 'vue'

defineProps({ label: String, confirmLabel: String })
const emit = defineEmits(['confirm'])
const armed = ref(false)

function click() {
  if (!armed.value) {
    armed.value = true
    return
  }
  armed.value = false
  emit('confirm')
}
</script>

<template>
  <button type="button" class="btn btn-sm" :class="armed ? 'btn-danger' : 'btn-secondary'" @click="click" @blur="armed = false">
    {{ armed ? confirmLabel : label }}
  </button>
</template>
