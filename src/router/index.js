import { createRouter, createWebHashHistory } from 'vue-router'
import { useAuthStore } from '../stores/auth'
import { setUnauthenticatedHandler } from '../api'

const routes = [
  { path: '/activate', name: 'activate', component: () => import('../views/Activate.vue') },
  { path: '/login', name: 'login', component: () => import('../views/Login.vue') },
  { path: '/', redirect: '/booth' },
  { path: '/booth', name: 'booth', component: () => import('../views/Booth.vue'), meta: { auth: true, wide: true } },
  { path: '/customers', name: 'customers', component: () => import('../views/manager/Customers.vue'), meta: { auth: true, manager: true } },
  { path: '/cards', name: 'cards', component: () => import('../views/manager/Cards.vue'), meta: { auth: true, manager: true } },
  { path: '/operators', name: 'operators', component: () => import('../views/manager/Operators.vue'), meta: { auth: true, manager: true } },
  { path: '/pricing', name: 'pricing', component: () => import('../views/manager/Pricing.vue'), meta: { auth: true, manager: true } },
  { path: '/settings', name: 'settings', component: () => import('../views/manager/Settings.vue'), meta: { auth: true, manager: true } },
  { path: '/forbidden', name: 'forbidden', component: () => import('../views/common/Forbidden.vue'), meta: { auth: true } },
  { path: '/:pathMatch(.*)*', name: 'not-found', component: () => import('../views/common/NotFound.vue') },
]

const router = createRouter({ history: createWebHashHistory(), routes })

router.beforeEach(async (to) => {
  const auth = useAuthStore()
  if (!auth.ready) await auth.init()
  if (!auth.activated) return to.name === 'activate' ? true : { name: 'activate' }
  if (to.name === 'activate') return { name: 'login' }
  if (to.meta.auth && !auth.user) return { name: 'login' }
  if (to.meta.manager && !auth.isManager) return { name: 'forbidden' }
  if (to.name === 'login' && auth.user) return { name: 'booth' }
})

setUnauthenticatedHandler(() => {
  useAuthStore().user = null
  router.push({ name: 'login' })
})

export default router
