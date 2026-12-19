BEGIN;
-- Khách hợp đồng: 1 khách - nhiều thẻ. Hạn hợp đồng nằm ở khách, áp cho mọi thẻ của khách.
CREATE TABLE customers (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    phone           TEXT,
    address         TEXT,
    contract_to     TIMESTAMP,
    notes           TEXT,
    created_at      TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);
ALTER TABLE cards ADD COLUMN customer_id TEXT REFERENCES customers(id);
CREATE INDEX idx_cards_customer ON cards(customer_id);
-- Loại xe của lượt gửi (khách vãng lai: bảo vệ chọn lúc vào) -> dùng để tính phí lúc ra.
ALTER TABLE sessions ADD COLUMN vehicle_type TEXT;
PRAGMA user_version = 3;
COMMIT;
