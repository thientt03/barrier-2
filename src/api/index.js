import { invoke } from '@tauri-apps/api/core'
import { isClient } from '../utils/layout'

// Backend trả lỗi dạng chuỗi tiếng Việt. Khi hết phiên đăng nhập, báo cho app đưa về màn hình login.
const UNAUTH_MARKER = 'đăng nhập lại'
let onUnauthenticated = () => {}
export function setUnauthenticatedHandler(fn) {
  onUnauthenticated = fn
}

// Lệnh luôn chạy trên chính máy này, kể cả khi là máy con (phần cứng, kích hoạt, cấu hình máy).
const LOCAL = new Set([
  'activation_status', 'activate', 'reader_status', 'list_serial_ports', 'get_reader_config', 'set_reader_config',
  'get_machine_config', 'set_machine_config',
])

async function call(cmd, args) {
  try {
    if (isClient() && !LOCAL.has(cmd)) return await invoke('remote_call', { cmd, args: args ?? {} })
    return await invoke(cmd, args)
  } catch (e) {
    const msg = typeof e === 'string' ? e : (e?.message ?? String(e))
    if (msg.includes(UNAUTH_MARKER)) onUnauthenticated()
    throw new Error(msg)
  }
}

export const api = {
  // Kích hoạt
  activationStatus: () => call('activation_status'),
  activate: (key) => call('activate', { key }),

  // Tài khoản
  needsSetup: () => call('needs_setup'),
  setupFirstManager: (input) => call('setup_first_manager', { input }),
  login: (username, password) => call('login', { username, password }),
  logout: () => call('logout'),
  currentUser: () => call('current_user'),

  // Nhân viên (manager)
  listOperators: () => call('list_operators'),
  createOperator: (input) => call('create_operator', { input }),
  setOperatorActive: (id, active) => call('set_operator_active', { id, active }),
  deleteOperator: (id) => call('delete_operator', { id }),
  resetOperatorPassword: (id, password) => call('reset_operator_password', { id, password }),

  // Khách hợp đồng (manager)
  listCustomers: () => call('list_customers'),
  saveCustomer: (id, input) => call('save_customer', { id, input }),
  assignCard: (customerId, cardCode, plate, vehicleType) =>
    call('assign_card', { customerId, cardCode, plate, vehicleType }),
  unassignCard: (cardId) => call('unassign_card', { cardId }),

  // Thẻ (manager)
  listCards: () => call('list_cards'),
  setCardBlocked: (cardId, blocked) => call('set_card_blocked', { cardId, blocked }),
  createCard: (input) => call('create_card', { input }),

  // Bảng giá (manager)
  getPricing: () => call('get_pricing'),
  savePricing: (pricing) => call('save_pricing', { pricing }),

  // Đầu đọc thẻ cổng serial (manager)
  listSerialPorts: () => call('list_serial_ports'),
  getReaderConfig: () => call('get_reader_config'),
  setReaderConfig: (input) => call('set_reader_config', { input }),

  // Camera Dahua (manager, lưu ở máy chủ)
  getCameraConfig: () => call('get_camera_config'),
  setCameraConfig: (cameras) => call('set_camera_config', { cameras }),
  testCamera: (cam) => call('test_camera', { cam }), // -> ảnh data URL

  // Cấu hình máy này
  setMachineConfig: (config) => call('set_machine_config', { config }),

  // Xe vào
  prepareEntry: (cardCode, lane) => call('prepare_entry', { cardCode, lane }),
  confirmEntry: (lane, plate, vehicleType) => call('confirm_entry', { lane, plate, vehicleType }),

  // Xe ra
  prepareExit: (cardCode, lane) => call('prepare_exit', { cardCode, lane }),
  confirmExit: (lane, plate) => call('confirm_exit', { lane, plate }),
  refuseExit: (lane) => call('refuse_exit', { lane }),

  // Dùng chung cho cả vào và ra
  recapture: (lane) => call('recapture', { lane }), // -> [ảnh biển số, ảnh người lái]
  readerStatus: () => call('reader_status'),
  cancelPending: (lane) => call('cancel_pending', { lane }),
}
