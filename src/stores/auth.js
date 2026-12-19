import { defineStore } from 'pinia'
import { api } from '../api'

export const useAuthStore = defineStore('auth', {
  state: () => ({ user: null, needsSetup: false, ready: false, activation: null, serverError: '' }),
  getters: {
    isManager: (s) => s.user?.role === 'manager',
    activated: (s) => !!s.activation?.building_name,
  },
  actions: {
    async init() {
      this.activation = await api.activationStatus()
      try {
        this.needsSetup = await api.needsSetup()
        this.user = await api.currentUser()
        this.serverError = ''
      } catch (e) {
        // Máy con không tới được máy chủ: vẫn mở màn đăng nhập để báo lỗi, không treo trắng màn hình.
        this.serverError = e.message
      }
      this.ready = true
    },
    async activate(key) {
      this.activation = await api.activate(key)
    },
    async login(username, password) {
      this.user = await api.login(username, password)
    },
    async setup(input) {
      this.user = await api.setupFirstManager(input)
      this.needsSetup = false
    },
    async logout() {
      try {
        await api.logout()
      } finally {
        this.user = null
      }
    },
  },
})
