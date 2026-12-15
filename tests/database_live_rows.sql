INSERT INTO users (id, username, online) VALUES (71001, 'active_player', 1), (71002, 'offline_player', 0);
INSERT INTO user_currencies (user_id, type, amount) VALUES (71001, 5, 25), (71002, 5, 25);
INSERT INTO rooms (id, owner, model_name, category, users_now) VALUES (71003, 71002, 'model_0', 0, 1);
INSERT INTO items (id, user_id, room_id, base_item, x, extra_data) VALUES (71004, 71002, 71003, 1, 3, '');
INSERT INTO bots (id, user_id, room_id, name, motto, look) VALUES (71005, 71002, 71003, 'Bot', 'Hello', '');

INSERT INTO catalog_offers (id, localization_key, enabled) VALUES (71005, 'Product source', 0), (71006, 'Product destination', 0);
INSERT INTO catalog_offer_products (offer_id, position, product_type, furniture_id, amount)
VALUES (71005, 0, 'furni', 1, 1), (71005, 1, 'furni', 2, 1), (71006, 0, 'furni', 3, 1);

INSERT INTO rooms (id, owner, model_name, category, users_now) VALUES (71011, 71002, 'model_0', 0, 0);
INSERT INTO items (id, user_id, room_id, base_item, x, extra_data) VALUES (71012, 71002, 0, 1, 0, '');
INSERT INTO wired_chests (item_id, kind, coins, settings) VALUES (71004, 1, 5, '{}');
INSERT INTO room_bans (user_id, room_id) VALUES (71002, 71003);
INSERT INTO user_badges (id, user_id, badge_id, badge_slot) VALUES (71010, 71002, 'ADM', 0);
INSERT INTO collectible_wallets (address, user_id) VALUES ('0x0000000000000000000000000000000000071007', 71002);
INSERT INTO collectible_products (product_code, product_type, item_type_id) VALUES ('panel_71008', 1, 'chair');
INSERT INTO user_collectibles (id, wallet_address, product_code, serial_number, source)
VALUES (71009, '0x0000000000000000000000000000000000071007', 'panel_71008', 1, 'shop');
INSERT INTO catalog_page_texts (page_id, slot, text) VALUES (2123951, 248, REPEAT('long ', 120));
INSERT INTO items (id, user_id, room_id, base_item, x, extra_data) VALUES (71015, 71002, 0, 1, 0, '');
INSERT INTO room_items_moodlight (id, item_id, enabled, current_preset, preset_one, preset_two, preset_three) VALUES (71016, 71012, 0, 1, '', '', '');
INSERT INTO user_achievements (userid, `group`, level, progress) VALUES (71002, 'ACH_PanelMove', 1, 0);
CREATE TABLE panel_cascade_owners (code VARCHAR(20) PRIMARY KEY) ENGINE=InnoDB;
CREATE TABLE panel_cascade_items (
    id INT PRIMARY KEY,
    code VARCHAR(20) NOT NULL,
    user_id INT NOT NULL,
    CONSTRAINT panel_cascade_items_code FOREIGN KEY (code) REFERENCES panel_cascade_owners (code) ON UPDATE CASCADE
) ENGINE=InnoDB;
INSERT INTO panel_cascade_owners VALUES ('busy'), ('quiet');
INSERT INTO panel_cascade_items VALUES (71017, 'busy', 71001), (71018, 'quiet', 71002), (71019, 'quiet', 71002);
INSERT INTO catalog_offers (id, localization_key, enabled) VALUES (71020, 'Cascade source', 0);
INSERT INTO catalog_offer_products (offer_id, position, product_type, furniture_id, amount) VALUES (71020, 0, 'furni', 1, 1);
