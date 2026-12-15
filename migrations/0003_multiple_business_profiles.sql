ALTER TABLE `profiles` ADD COLUMN `profile_label` TEXT;
--> statement-breakpoint
ALTER TABLE `profiles` ADD COLUMN `language` TEXT DEFAULT 'EN';
--> statement-breakpoint
ALTER TABLE `profiles` ADD COLUMN `is_default` INTEGER DEFAULT 0;
--> statement-breakpoint
UPDATE `profiles` SET `is_default` = 1 WHERE `id` = (SELECT `id` FROM `profiles` ORDER BY `id` ASC LIMIT 1) AND NOT EXISTS (SELECT 1 FROM `profiles` WHERE `is_default` = 1);
--> statement-breakpoint
ALTER TABLE `invoices` ADD COLUMN `profile_id` INTEGER;
