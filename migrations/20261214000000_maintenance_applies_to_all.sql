-- Allow global maintenance windows without violating maintenance_monitors FK constraints
ALTER TABLE maintenance_windows ADD COLUMN applies_to_all INTEGER NOT NULL DEFAULT 0;
