<script setup>
import { ref, onMounted } from 'vue'
import { api } from '../../api'

const VEHICLES = { motorbike: 'Xe máy', car: 'Ô tô', truck: 'Xe tải' }

// Hiển thị mốc theo giờ, backend lưu theo phút.
const p = ref(null)
const error = ref('')
const ok = ref('')

onMounted(async () => {
  try {
    const data = await api.getPricing()
    for (const v of Object.values(data.vehicles)) {
      v.tiers = v.tiers.map((t) => ({ hours: t.up_to_minutes / 60, price: t.price }))
    }
    p.value = data
  } catch (e) {
    error.value = e.message
  }
})

async function save() {
  error.value = ''
  ok.value = ''
  const vehicles = {}
  for (const [k, v] of Object.entries(p.value.vehicles)) {
    vehicles[k] = {
      night_price: v.night_price,
      tiers: v.tiers.map((t) => ({ up_to_minutes: Math.round(t.hours * 60), price: t.price })),
    }
  }
  try {
    await api.savePricing({ ...p.value, vehicles })
    ok.value = 'Đã lưu bảng giá. Áp dụng cho các lượt xe ra từ bây giờ.'
  } catch (e) {
    error.value = e.message
  }
}

const from = (tiers, i) => (i === 0 ? 0 : tiers[i - 1].hours)
</script>

<template>
  <h1>Bảng giá khách vãng lai</h1>
  <div v-if="error" class="alert alert-error">{{ error }}</div>
  <div v-if="ok" class="alert alert-success">{{ ok }}</div>

  <form v-if="p" @submit.prevent="save">
    <div class="panel" style="margin-bottom: 20px">
      <h2 class="panel-title">Quy tắc qua đêm</h2>
      <p class="form-hint">
        Xe còn trong bãi lúc 0h thì tính 1 lần giá qua đêm cho mỗi đêm. Giờ gửi nằm trong khung đêm đã gồm
        trong giá qua đêm; giờ ngoài khung tính theo mốc. Quá mốc cuối thì cộng lại từ đầu bảng. Thẻ hợp đồng còn hạn miễn phí.
      </p>
      <div class="form-grid">
        <div class="field">
          <label for="n-from">Khung đêm từ</label>
          <input id="n-from" v-model="p.night_from" type="time" required />
        </div>
        <div class="field">
          <label for="n-to">Đến (hôm sau)</label>
          <input id="n-to" v-model="p.night_to" type="time" required />
        </div>
      </div>
    </div>

    <div v-for="(label, k) in VEHICLES" :key="k" class="panel" style="margin-bottom: 20px">
      <h2 class="panel-title">{{ label }}</h2>
      <table>
        <thead>
          <tr><th>Thời gian gửi</th><th>Đến dưới (giờ)</th><th>Giá (đ)</th><th class="cell-actions"></th></tr>
        </thead>
        <tbody>
          <tr v-for="(t, i) in p.vehicles[k].tiers" :key="i">
            <td>{{ from(p.vehicles[k].tiers, i) }} – {{ t.hours }} giờ</td>
            <td><input v-model.number="t.hours" type="number" min="0.5" step="0.5" required :aria-label="`${label} mốc ${i + 1} giờ`" /></td>
            <td><input v-model.number="t.price" type="number" min="0" step="1000" required :aria-label="`${label} mốc ${i + 1} giá`" /></td>
            <td class="cell-actions">
              <button v-if="p.vehicles[k].tiers.length > 1" type="button" class="btn btn-sm btn-secondary"
                      @click="p.vehicles[k].tiers.splice(i, 1)">Xóa mốc</button>
            </td>
          </tr>
          <tr>
            <td><strong>Qua đêm</strong></td>
            <td></td>
            <td><input v-model.number="p.vehicles[k].night_price" type="number" min="0" step="1000" required :aria-label="`${label} giá qua đêm`" /></td>
            <td class="cell-actions"></td>
          </tr>
        </tbody>
      </table>
      <div class="form-actions">
        <button type="button" class="btn btn-sm btn-secondary"
                @click="p.vehicles[k].tiers.push({ hours: from(p.vehicles[k].tiers, p.vehicles[k].tiers.length) + 1, price: 0 })">
          + Thêm mốc
        </button>
      </div>
    </div>

    <div class="form-actions"><button class="btn">Lưu bảng giá</button></div>
  </form>
</template>
