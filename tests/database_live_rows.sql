INSERT INTO users (id, username, online) VALUES (71001, 'active_player', 1), (71002, 'offline_player', 0);
INSERT INTO user_currencies (user_id, type, amount) VALUES (71001, 5, 25), (71002, 5, 25);
INSERT INTO rooms (id, owner, model_name, category, users_now) VALUES (71003, 71002, 'model_0', 0, 1);
INSERT INTO items (id, user_id, room_id, base_item, x, extra_data) VALUES (71004, 71002, 71003, 1, 3, '');
INSERT INTO bots (id, user_id, room_id, name, motto, look) VALUES (71005, 71002, 71003, 'Bot', 'Hello', '');
