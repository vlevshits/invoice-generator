ALTER TABLE `invoices` ADD COLUMN `template_id` TEXT;
--> statement-breakpoint
ALTER TABLE `invoices` ADD COLUMN `template_markup` TEXT;
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS `custom_templates` (
	`id` TEXT PRIMARY KEY NOT NULL,
	`name` TEXT NOT NULL,
	`description` TEXT NOT NULL,
	`badge` TEXT NOT NULL DEFAULT 'Custom',
	`accent_color` TEXT NOT NULL DEFAULT '#3b82f6',
	`typst_markup` TEXT NOT NULL,
	`created_at` TEXT
);
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS `app_settings` (
	`key` TEXT PRIMARY KEY NOT NULL,
	`value` TEXT NOT NULL
);
