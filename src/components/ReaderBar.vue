<script setup>
// Thanh trạng thái đầu đọc ở chân mỗi làn. connected: null = USB HID (không theo dõi được), true/false = serial.
defineProps({ label: String, connected: { type: Boolean, default: null } })
</script>

<template>
  <footer class="reader-bar" :class="connected === null ? 'hid' : connected ? 'ok' : 'down'" role="status">
    <span>{{ label }} — {{ connected === null ? 'USB HID (bấm vào làn rồi quẹt)' : connected ? 'OK' : 'MẤT KẾT NỐI' }}</span>
    <span class="dot" aria-hidden="true" />
  </footer>
</template>
