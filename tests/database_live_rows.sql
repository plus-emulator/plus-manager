INSERT INTO users (id, username, online) VALUES (71001, 'active_player', 1), (71002, 'offline_player', 0);
INSERT INTO user_currencies (user_id, type, amount) VALUES (71001, 5, 25), (71002, 5, 25);
INSERT INTO rooms (id, owner, model_name, category, users_now) VALUES (71003, 71002, 'model_0', 0, 1);
INSERT INTO items (id, user_id, room_id, base_item, x, extra_data) VALUES (71004, 71002, 71003, 1, 3, '');
INSERT INTO bots (id, user_id, room_id, name, motto, look) VALUES (71005, 71002, 71003, 'Bot', 'Hello', '');

INSERT INTO catalog_offers (id, localization_key, enabled) VALUES (71005, 'Product source', 0), (71006, 'Product destination', 0);
INSERT INTO catalog_offer_products (offer_id, position, product_type, furniture_id, amount)
VALUES (71005, 0, 'furni', 1, 1), (71005, 1, 'furni', 2, 1), (71006, 0, 'furni', 3, 1);
