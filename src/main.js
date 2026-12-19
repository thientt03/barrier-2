import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from './App.vue'
import router from './router'
import { loadMachine } from './utils/layout'
import './assets/main.css'

// Phải biết máy này là máy con hay không trước khi gọi lệnh nào.
loadMachine()
  .catch((e) => console.error('không đọc được cấu hình máy', e))
  .finally(() => createApp(App).use(createPinia()).use(router).mount('#app'))
