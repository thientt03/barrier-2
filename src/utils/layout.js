import { reactive } from 'vue'
import { invoke } from '@tauri-apps/api/core'

// Cấu hình riêng của máy này (lưu ở backend máy này, không theo máy chủ).
export const KINDS = {
  one_shared: '1 làn vào – 1 làn ra, chung 1 máy tính',
  one_split: '1 làn vào – 1 làn ra, mỗi làn 1 máy tính',
  two_shared: '2 làn vào – 2 làn ra, chung 1 máy tính',
  two_split: '2 làn vào – 2 làn ra, chia nhiều máy tính',
}
export const PARTS = {
  one_split: { entry: 'Làn vào', exit: 'Làn ra' },
  two_split: { entries: '2 làn vào', exits: '2 làn ra', gate1: 'Làn vào 1 + làn ra 1', gate2: 'Làn vào 2 + làn ra 2' },
}
const LANES = {
  one_shared: ['entry1', 'exit1'],
  two_shared: ['entry1', 'entry2', 'exit1', 'exit2'],
  entry: ['entry1'],
  exit: ['exit1'],
  entries: ['entry1', 'entry2'],
  exits: ['exit1', 'exit2'],
  gate1: ['entry1', 'exit1'],
  gate2: ['entry2', 'exit2'],
}

export const machine = reactive({ kind: 'one_shared', part: '', role: 'standalone', server: '', local_ip: null })
// Vai trò lúc mở app: quyết định lệnh gửi sang máy chủ hay chạy tại chỗ. Đổi vai trò cần mở lại app.
let bootRole = 'standalone'
export const isClient = () => bootRole === 'client'
export const roleAtBoot = () => bootRole

export async function loadMachine() {
  Object.assign(machine, await invoke('get_machine_config'))
  bootRole = machine.role
}

/** Các làn máy này hiển thị ở màn bốt. */
export const lanesOf = (m) => LANES[m.part || m.kind] || LANES.one_shared
/** Tất cả làn của bãi (để cấu hình camera). */
export const allLanesOf = (kind) => (kind.startsWith('one') ? LANES.one_shared : LANES.two_shared)

/** "LÀN VÀO" khi bãi chỉ có 1 cặp làn, "LÀN VÀO 2" khi có 2. */
export function laneLabel(lane, kind = machine.kind) {
  const name = lane.startsWith('entry') ? 'Làn vào' : 'Làn ra'
  return kind.startsWith('one') ? name : `${name} ${lane.slice(-1)}`
}
