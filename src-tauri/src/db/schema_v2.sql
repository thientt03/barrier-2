BEGIN;
-- Biển số bảo vệ nhập tay + ảnh camera thứ 2 (người lái).
ALTER TABLE sessions ADD COLUMN entry_plate TEXT;
ALTER TABLE sessions ADD COLUMN exit_plate TEXT;
ALTER TABLE sessions ADD COLUMN entry_driver_photo_path TEXT;
ALTER TABLE sessions ADD COLUMN exit_driver_photo_path TEXT;
PRAGMA user_version = 2;
COMMIT;
