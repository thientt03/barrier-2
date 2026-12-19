<script setup>
import { useRouter, useRoute } from 'vue-router'
import { useAuthStore } from './stores/auth'

const auth = useAuthStore()
const router = useRouter()
const route = useRoute()

async function logout() {
  await auth.logout()
  router.push({ name: 'login' })
}
</script>

<template>
  <nav v-if="auth.user" class="topbar">
    <strong class="brand">{{ auth.activation?.building_name }}</strong>
    <router-link to="/booth">Bốt</router-link>
    <router-link v-if="auth.isManager" to="/customers">Khách HĐ</router-link>
    <router-link v-if="auth.isManager" to="/cards">Thẻ</router-link>
    <router-link v-if="auth.isManager" to="/operators">Nhân viên</router-link>
    <router-link v-if="auth.isManager" to="/pricing">Bảng giá</router-link>
    <router-link v-if="auth.isManager" to="/settings">Cài đặt</router-link>
    <span class="spacer" />
    <span class="who">{{ auth.user.full_name }} ({{ auth.user.role === 'manager' ? 'Quản lý' : 'Bảo vệ' }})</span>
    <button class="btn btn-secondary" @click="logout">Đăng xuất</button>
  </nav>
  <main :class="{ wide: route.meta.wide }">
    <router-view />
  </main>
</template>
