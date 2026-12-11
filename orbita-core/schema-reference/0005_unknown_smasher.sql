ALTER TABLE `push_devices` ADD `lastAck` integer DEFAULT 0 NOT NULL;--> statement-breakpoint
ALTER TABLE `push_devices` ADD `lastTestAck` integer DEFAULT 0 NOT NULL;